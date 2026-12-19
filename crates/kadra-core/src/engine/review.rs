//! Vérification du montage avant l'export : rassemble les scènes, la voix et les mesures
//! dont `review::check` a besoin.

use super::*;
use crate::{
    model::{Clip, TrackKind},
    review::{self, Measures, PlacedScene, Report},
    scene::{Scene, Voice},
};

/// Projets de référence, dans le dossier de données : on y mesure une règle avant de la
/// changer.
pub const BENCH_DIR: &str = "bench";

/// Seuils affinés par l'utilisateur, à côté des skills qu'il a surchargés.
pub const LIMITS_FILE: &str = "skills/limits.json";

/// Note d'un projet du banc d'essai.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BenchScore {
    pub name: String,
    pub checked: Vec<&'static str>,
    pub unverified: Vec<&'static str>,
    pub score: u32,
    pub errors: usize,
    pub warnings: usize,
}

/// Images rendues pour mesurer le fond des textes : au-delà, la vérification traîne.
const MAX_BACKDROPS: usize = 8;

impl Engine {
    /// Vérifie le montage : ce que les skills demandent et que du code peut contrôler.
    pub async fn review_edit(&self) -> Result<Report> {
        let (dir, project) = self.snapshot();
        let words = self.timeline_words();
        let scenes = self.placed_scenes(&project, &words);

        // Un montage muet n'a ni mixage ni volume à juger.
        let limits = self.review_limits();
        let mix = render::mix::analyze(&self.ffmpeg, &project, &dir, limits.voice_margin_db)
            .await
            .ok()
            .flatten();
        let loudness = render::measure_loudness(&self.ffmpeg, &project, &dir)
            .await
            .ok()
            .flatten();
        let behind = self.backdrops(&project, &dir).await;

        let measures = Measures {
            edges: self.ffmpeg.edge_levels(&dir, &project).await,
            motion: self.ffmpeg.motion_profiles(&dir, &project).await,
            mix,
            loudness,
            behind,
        };

        Ok(review::check(&review::Inputs {
            project: &project,
            limits: &limits,
            scenes: &scenes,
            words: &words,
            measures: &measures,
        }))
    }

    /// Seuils en vigueur : ceux de l'utilisateur, sinon ceux des skills livrés.
    pub fn review_limits(&self) -> review::Limits {
        let file = self.data_dir().map(|dir| dir.join(LIMITS_FILE));
        let json = file.and_then(|file| std::fs::read(file).ok());

        json.and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default()
    }

    /// Note chaque projet du banc d'essai avec ces seuils, sans rien rendre : scènes, textes et
    /// rythme seulement. Un dossier illisible est passé.
    pub fn bench(&self, limits: &review::Limits) -> Result<Vec<BenchScore>> {
        let Some(dir) = self.data_dir().map(|dir| dir.join(BENCH_DIR)) else {
            return Ok(Vec::new());
        };

        let mut folders: Vec<PathBuf> = match std::fs::read_dir(&dir) {
            Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        folders.sort();

        let scores = folders.iter().filter_map(|folder| {
            let project = storage::load(folder).ok()?;
            let words = speech::timeline_words(&project, |id| {
                super::words::transcript_of(folder, &project, id)
            });
            let scenes = self.placed_scenes(&project, &words);
            let report = review::check(&review::Inputs {
                project: &project,
                limits,
                scenes: &scenes,
                words: &words,
                measures: &Measures::default(),
            });

            Some(BenchScore {
                name: file_name(folder),
                score: report.score,
                checked: report.checked,
                unverified: report.unverified,
                errors: report.errors.len(),
                warnings: report.warnings.len(),
            })
        });

        Ok(scores.collect())
    }

    /// Scènes posées dont Kadra a gardé la description, calées sur la voix comme au dessin.
    fn placed_scenes(&self, project: &Project, words: &[Word]) -> Vec<PlacedScene> {
        let visible = project
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Video && !t.hidden);

        visible
            .flat_map(|t| &t.clips)
            .filter_map(|clip| {
                let recipe = clip
                    .media_id
                    .and_then(|id| project.media(id).ok()?.scene.clone())?;
                let scene = self.reread_scene(&recipe, clip, words).ok()?;

                Some(PlacedScene {
                    clip_id: clip.id,
                    start: clip.start,
                    end: clip.end(),
                    name: recipe.name,
                    scene,
                    value: crate::scene::unfolded(&recipe.scene),
                })
            })
            .collect()
    }

    fn reread_scene(&self, recipe: &SceneRecipe, clip: &Clip, words: &[Word]) -> Result<Scene> {
        let mut value = recipe.scene.clone();
        let inside = value
            .as_object_mut()
            .and_then(|scene| scene.remove("theme"));
        let theme = recipe.theme.clone().or(inside);
        let theme = theme
            .map(serde_json::from_value::<ThemeChoice>)
            .transpose()?
            .map(|choice| self.scene_theme(choice))
            .transpose()?;

        let mut scene = Scene::with_theme(value, theme)?;
        scene.settle(Voice {
            words,
            start: Some(clip.start - clip.in_point / clip.speed),
        })?;

        Ok(scene)
    }

    /// Luminance de l'image sous chaque texte sans contour, textes cachés.
    async fn backdrops(&self, project: &Project, dir: &Path) -> HashMap<Uuid, f64> {
        let mut bare = project.clone();
        for track in &mut bare.tracks {
            if track.kind == TrackKind::Text {
                track.muted = true;
            }
        }

        let texts = project
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Text && !t.muted)
            .flat_map(|t| &t.clips)
            .filter_map(|c| Some((c, c.text.as_ref()?)))
            .filter(|(_, style)| review::needs_backdrop(project, style))
            .take(MAX_BACKDROPS);

        let mut behind = HashMap::new();
        for (clip, style) in texts {
            let middle = (clip.start + clip.end()) / 2.0;
            let Ok(png) = render::frame_png(&self.ffmpeg, &bare, dir, middle).await else {
                continue;
            };

            if let Some(luminance) = mean_luminance(&png, review::text_box(project, style)) {
                behind.insert(clip.id, luminance);
            }
        }

        behind
    }
}

/// Luminance moyenne d'une zone d'une image PNG, en fractions de l'image.
fn mean_luminance(png: &[u8], [left, top, right, bottom]: [f64; 4]) -> Option<f64> {
    let image = tiny_skia::Pixmap::decode_png(png).ok()?;
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    let span = |a: f64, b: f64, size: f64| {
        let from = (a.clamp(0.0, 1.0) * size) as u32;
        let to = (b.clamp(0.0, 1.0) * size).ceil() as u32;
        (from, to.max(from + 1))
    };

    let (x0, x1) = span(left, right, w);
    let (y0, y1) = span(top, bottom, h);
    let mut sum = 0.0;
    let mut count = 0u32;

    for y in y0..y1.min(image.height()) {
        for x in x0..x1.min(image.width()) {
            let pixel = image.pixel(x, y)?.demultiply();
            sum += review::luminance_of(pixel.red(), pixel.green(), pixel.blue());
            count += 1;
        }
    }

    (count > 0).then(|| sum / f64::from(count))
}
