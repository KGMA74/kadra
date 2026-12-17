//! Scènes animées : calées sur la voix, dessinées, encodées puis posées sur la timeline.

use serde_json::json;

use super::*;
use crate::{
    model::TrackKind,
    scene::{self, Heard, Scene, Theme, Voice},
};

/// Piste des scènes, sous les textes et par-dessus la vidéo.
const TRACK: &str = "Scènes";

const THEMES_FILE: &str = "scene-themes.json";
const MAX_THEMES: usize = 100;
const MAX_NAME: usize = 60;

/// Images de contrôle : assez grandes pour lire les textes, sans plus.
const SHEET_SIDE: u32 = 405;
const SHEET_TIMES: usize = 6;

/// Aperçu animé de l'interface : petit, pour suivre la frappe.
const REEL_SIDE: u32 = 240;
const REEL_FPS: u32 = 15;
const REEL_FRAMES: f32 = 120.0;

/// Thème enregistré, par son nom, ou décrit.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ThemeChoice {
    Name(String),
    Theme(Value),
}

#[derive(Debug, Clone, Deserialize)]
pub struct SceneOrder {
    pub scene: Value,
    #[serde(default)]
    pub theme: Option<ThemeChoice>,

    /// Place de la scène sur la timeline.
    #[serde(default)]
    pub start: Option<f64>,

    /// Voir `SceneRecipe::form`.
    #[serde(default)]
    pub form: Option<Value>,
}

/// Ce qui change dans une scène déjà posée ; ce qui est absent reste.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SceneChange {
    pub scene: Option<Value>,
    pub theme: Option<ThemeChoice>,
    pub form: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SceneMade {
    pub media: MediaItem,

    /// Clip posé, si la scène a une place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip_id: Option<Uuid>,

    /// Mots de la voix trouvés, et leur instant dans la scène.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Heard>,
}

impl Engine {
    /// Dessine une scène à la taille et à la cadence du projet, et l'ajoute aux médias.
    /// Avec `start`, elle est aussi posée sur la timeline.
    pub async fn create_scene(
        self: &Arc<Self>,
        name: &str,
        order: SceneOrder,
        origin: Origin,
    ) -> Result<SceneMade> {
        let (scene, words) = self.prepare_scene(&order).await?;
        let recipe = SceneRecipe {
            name: name.trim().into(),
            scene: order.scene,
            theme: order.theme.map(serde_json::to_value).transpose()?,
            form: order.form,
        };

        let media = self.draw_scene(recipe, scene).await?;
        let clip_id = match order.start {
            Some(start) => self.place_scene(&media, start, origin)?,
            None => None,
        };

        Ok(SceneMade {
            media,
            clip_id,
            words,
        })
    }

    /// Description de la scène que montre un clip.
    pub fn scene_recipe(&self, clip_id: Uuid) -> Result<SceneRecipe> {
        let project = self.state().project;
        let (_, clip) = project.clip(clip_id)?;

        clip.media_id
            .and_then(|id| project.media(id).ok())
            .and_then(|media| media.scene.clone())
            .ok_or_else(|| {
                Error::invalid("ce clip n'est pas une scène dont Kadra a gardé la description")
            })
    }

    /// Redessine une scène posée, là où elle est : son clip garde sa place et ses réglages.
    pub async fn update_scene(
        self: &Arc<Self>,
        clip_id: Uuid,
        change: SceneChange,
        origin: Origin,
    ) -> Result<SceneMade> {
        let old = self.scene_recipe(clip_id)?;
        // Le début de la scène, même si le clip a été rogné.
        let start = {
            let project = self.state().project;
            let (track, clip) = project.clip(clip_id)?;
            if track.locked {
                return Err(Error::TrackLocked(track.name.clone()));
            }

            (clip.start - clip.in_point / clip.speed).max(0.0)
        };

        // Un formulaire ne décrit plus une scène changée sans lui.
        let recipe = SceneRecipe {
            name: old.name,
            scene: change.scene.unwrap_or(old.scene),
            theme: match change.theme {
                Some(theme) => Some(serde_json::to_value(theme)?),
                None => old.theme,
            },
            form: change.form,
        };

        let order = SceneOrder {
            scene: recipe.scene.clone(),
            theme: recipe
                .theme
                .clone()
                .map(serde_json::from_value)
                .transpose()?,
            start: Some(start),
            form: None,
        };

        let (scene, words) = self.prepare_scene(&order).await?;
        let media = self.draw_scene(recipe, scene).await?;
        self.swap_scene(clip_id, &media, origin)?;

        Ok(SceneMade {
            media,
            clip_id: Some(clip_id),
            words,
        })
    }

    /// Met la nouvelle version d'une scène à la place de l'ancienne.
    fn swap_scene(&self, clip_id: Uuid, media: &MediaItem, origin: Origin) -> Result<()> {
        let project = self.state().project;
        let (track, clip) = project.clip(clip_id)?;
        let Some(old) = clip.media_id.and_then(|id| project.media(id).ok()) else {
            return Err(Error::ClipNotFound(clip_id));
        };

        // Montrée en entier, elle le reste ; rognée, elle garde sa fin si elle existe encore.
        let in_point = if clip.in_point < media.duration - 0.1 {
            clip.in_point
        } else {
            0.0
        };
        let whole = clip.out_point >= old.duration - 0.05;
        let wanted = if whole {
            media.duration
        } else {
            clip.out_point.min(media.duration)
        };

        let next = track
            .clips
            .iter()
            .filter(|other| other.start >= clip.end() - 1e-6)
            .map(|other| other.start)
            .fold(f64::INFINITY, f64::min);
        let out_point = wanted.min(in_point + (next - clip.start) * clip.speed);

        let mut actions = vec![
            json!({
                "type": "replace_media", "clip_id": clip_id, "media_id": media.id,
                "in_point": in_point
            }),
            json!({
                "type": "trim_clip", "clip_id": clip_id, "in_point": in_point,
                "out_point": out_point
            }),
        ];

        if old.transparent != media.transparent {
            let fit = if media.transparent {
                "overlay"
            } else {
                "cover"
            };
            actions.push(json!({ "type": "set_framing", "clip_id": clip_id, "fit": fit }));
        }

        // L'ancienne version ne sert plus ; annuler la fait revenir.
        if project.uses_of(old.id) == 1 {
            actions.push(json!({ "type": "remove_media", "media_id": old.id }));
        }

        let label = format!("Modifier la scène « {} »", media.file_name());
        self.edit_batch(actions, Some(label), origin)?;

        Ok(())
    }

    /// Images d'une scène côte à côte (PNG), sans rien ajouter au projet. Sans `times`, des
    /// moments répartis sur toute la scène. Retourne aussi ces moments.
    pub async fn preview_scene(
        &self,
        order: &SceneOrder,
        times: Vec<f32>,
    ) -> Result<(Vec<u8>, Vec<f32>)> {
        let (scene, _) = self.prepare_scene(order).await?;
        if times.len() > SHEET_TIMES || times.iter().any(|t| !t.is_finite()) {
            return Err(Error::invalid(format!(
                "{SHEET_TIMES} images au plus par aperçu"
            )));
        }

        let times = if times.is_empty() {
            (1..=4).map(|i| scene.length() * i as f32 / 4.6).collect()
        } else {
            times
        };

        let size = self.reduced(SHEET_SIDE);
        let shown = times.clone();
        let sheet = tokio::task::spawn_blocking(move || {
            scene::contact_sheet(&scene, size.0, size.1, &shown)
        })
        .await
        .map_err(|_| Error::invalid("le dessin de la scène a échoué"))??;

        Ok((sheet, times))
    }

    /// La scène en mouvement, en petit, sans rien ajouter au projet : largeur, hauteur,
    /// images par seconde et nombre d'images (u32 petit-boutistes), puis les images RGBA.
    pub async fn scene_reel(&self, order: &SceneOrder) -> Result<Vec<u8>> {
        let (scene, _) = self.prepare_scene(order).await?;
        let (width, height) = self.reduced(REEL_SIDE);

        // Une longue scène perd en fluidité plutôt que de peser trop lourd.
        let fps = ((REEL_FRAMES / scene.length()) as u32).clamp(1, REEL_FPS);

        let drawing = tokio::task::spawn_blocking(move || {
            let mut frames = Vec::new();
            let mut count = 0_u32;
            scene::render_frames(&scene, width, height, fps, |frame| {
                frames.extend_from_slice(frame);
                count += 1;
                true
            })?;

            let mut reel: Vec<u8> = [width, height, fps, count]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect();
            reel.append(&mut frames);
            Ok(reel)
        });

        drawing
            .await
            .map_err(|_| Error::invalid("le dessin de la scène a échoué"))?
    }

    /// Taille du projet ramenée à ce petit côté.
    fn reduced(&self, short: u32) -> (u32, u32) {
        let (width, height) = {
            let editor = lock(&self.editor);
            (editor.project.width, editor.project.height)
        };
        let scale = f64::from(short) / f64::from(width.min(height).max(1));
        let side = |pixels: u32| (f64::from(pixels) * scale).round().clamp(1.0, 2000.0) as u32;

        (side(width), side(height))
    }

    /// Lit la scène, ses images et son thème, et cale ses instants sur la voix.
    async fn prepare_scene(&self, order: &SceneOrder) -> Result<(Scene, Vec<Heard>)> {
        if order.start.is_some_and(|s| !s.is_finite() || s < 0.0) {
            return Err(Error::invalid("le timecode doit être positif"));
        }

        // Le nom d'un thème peut aussi être écrit dans la scène.
        let mut value = order.scene.clone();
        let inside = value
            .as_object_mut()
            .and_then(|scene| scene.remove("theme"))
            .map(serde_json::from_value)
            .transpose()?;
        let theme = order.theme.clone().or(inside);
        let theme = theme.map(|theme| self.scene_theme(theme)).transpose()?;

        let mut scene = Scene::with_theme(value, theme)?;
        let words = self.timeline_words();
        let heard = scene.settle(Voice {
            words: &words,
            start: order.start,
        })?;
        scene.validate()?;
        scene.files = self.scene_files(scene.wanted()).await?;

        Ok((scene, heard))
    }

    async fn draw_scene(self: &Arc<Self>, recipe: SceneRecipe, scene: Scene) -> Result<MediaItem> {
        let (session, dir, format) = {
            let editor = lock(&self.editor);
            let p = &editor.project;
            (
                editor.session,
                editor.dir.clone(),
                (p.width, p.height, p.fps),
            )
        };

        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(&media_dir).await?;
        let stem = format!("scene-{}", paths::sanitize_file_stem(&recipe.name));
        let transparent = scene.is_transparent();
        let extension = if transparent { "mov" } else { "mp4" };
        let target = paths::unique_path(&media_dir, &stem, extension);

        // Le dessin occupe plusieurs cœurs, ffmpeg encode en même temps.
        let (sender, frames) = tokio::sync::mpsc::channel(4);
        let (width, height, fps) = format;
        let drawing = tokio::task::spawn_blocking(move || {
            scene::render_frames(&scene, width, height, fps, |frame| {
                sender.blocking_send(frame.to_vec()).is_ok()
            })
        });

        let encoded = self
            .ffmpeg
            .encode_frames(&target, format, transparent, frames)
            .await;
        let drawn = drawing
            .await
            .map_err(|_| Error::invalid("le dessin de la scène a échoué"))?;

        let result = match drawn.and(encoded) {
            Ok(()) => {
                let relative = Path::new(MEDIA_DIR).join(file_name(&target));
                self.register(session, &dir, &relative, Some(recipe), Origin::Ui)
                    .await
            }
            Err(error) => Err(error),
        };

        if result.is_err() {
            let _ = tokio::fs::remove_file(&target).await;
        }

        result
    }

    /// Pose la scène sur la piste des scènes, créée s'il le faut. Si la place est prise, une
    /// autre piste est ajoutée au-dessus.
    fn place_scene(&self, media: &MediaItem, start: f64, origin: Origin) -> Result<Option<Uuid>> {
        let project = self.state().project;
        let end = start + media.duration;
        let is_scenes = |track: &&crate::model::Track| {
            track.kind == TrackKind::Video && track.name == TRACK && !track.locked
        };
        let free = project.tracks.iter().filter(is_scenes).find(|track| {
            track
                .clips
                .iter()
                .all(|clip| clip.end() <= start + 1e-6 || clip.start >= end - 1e-6)
        });

        let mut actions = Vec::new();
        let track_id = match free {
            Some(track) => json!(track.id),
            None => {
                let index = project
                    .tracks
                    .iter()
                    .position(|track| track.kind == TrackKind::Video)
                    .unwrap_or(0);
                actions.push(json!({
                    "type": "add_track", "kind": "video", "name": TRACK, "index": index
                }));
                json!("$0")
            }
        };
        actions.push(json!({
            "type": "add_clip", "media_id": media.id, "track_id": track_id, "start": start
        }));

        let label = format!("Poser la scène « {} »", media.file_name());
        let outcome = self.edit_batch(actions, Some(label), origin)?;
        Ok(outcome.clip_ids.last().copied().flatten())
    }

    /// Thèmes gardés d'un projet à l'autre, à côté des styles de sous-titres.
    fn themes_file(&self) -> Option<PathBuf> {
        let styles = self.styles_file.get()?;
        Some(styles.with_file_name(THEMES_FILE))
    }

    pub fn scene_themes(&self) -> Result<Vec<Theme>> {
        let Some(file) = self.themes_file() else {
            return Ok(Vec::new());
        };

        match std::fs::read(file) {
            Ok(json) => Ok(serde_json::from_slice(&json)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }
    }

    /// Thème d'une scène. Décrit avec un nom, il est enregistré pour les suivantes.
    pub(super) fn scene_theme(&self, choice: ThemeChoice) -> Result<Theme> {
        let name = match choice {
            ThemeChoice::Theme(value) => {
                let theme = scene::read_theme(value)?;
                if !theme.name.trim().is_empty() {
                    self.save_theme(&theme)?;
                }
                return Ok(theme);
            }
            ThemeChoice::Name(name) => name,
        };

        let saved = self.scene_themes()?;
        if let Some(theme) = saved.iter().find(|t| same_name(&t.name, &name)) {
            return Ok(theme.clone());
        }

        let known: Vec<&str> = saved.iter().map(|t| t.name.as_str()).collect();
        Err(Error::invalid(if known.is_empty() {
            format!("thème inconnu : {name} (aucun n'est enregistré : décris-le en entier)")
        } else {
            format!("thème inconnu : {name} (possibles : {})", known.join(", "))
        }))
    }

    fn save_theme(&self, theme: &Theme) -> Result<()> {
        if theme.name.chars().count() > MAX_NAME {
            return Err(Error::invalid(format!(
                "le nom d'un thème fait {MAX_NAME} caractères au plus"
            )));
        }

        let Some(file) = self.themes_file() else {
            return Ok(());
        };

        let mut all = self.scene_themes()?;
        if all.contains(theme) {
            return Ok(());
        }

        all.retain(|t| !same_name(&t.name, &theme.name));
        if all.len() >= MAX_THEMES {
            return Err(Error::invalid(format!(
                "{MAX_THEMES} thèmes enregistrés au plus"
            )));
        }
        all.push(theme.clone());

        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = file.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(&all)?)?;
        std::fs::rename(&temp, file)?;

        Ok(())
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}
