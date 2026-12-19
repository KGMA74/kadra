//! Modèle de données. Tous les temps sont en secondes (`f64`) ; la conversion en
//! frames n'a lieu qu'au rendu.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{paths, Error, Result};

pub mod finish;
mod motion;
mod text;

pub use finish::Finish;
pub use motion::{Easing, Effects, Keyframe, Property, Transform};
pub use text::{hex_color, Animation, TextStyle, TextWord};

/// Tolérance de comparaison entre deux instants.
pub const EPSILON: f64 = 1e-6;
pub const MIN_CLIP_DURATION: f64 = 0.05;
pub const MAX_PROJECT_DURATION: f64 = 3600.0;
pub const MAX_TRACKS: usize = 24;
pub const VOLUME_RANGE: std::ops::RangeInclusive<f64> = -60.0..=12.0;
pub const SPEED_RANGE: std::ops::RangeInclusive<f64> = 0.25..=4.0;
pub const ZOOM_RANGE: std::ops::RangeInclusive<f64> = 1.0..=5.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub fps: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duck_release_ms: Option<u32>,
    pub width: u32,
    pub height: u32,

    /// Ordonnées de haut en bas : la première piste est au premier plan.
    pub tracks: Vec<Track>,
    pub media: Vec<MediaItem>,

    /// Texte à lire au prompteur.
    #[serde(default)]
    pub script: String,

    /// Titre, description et hashtags pour publier la vidéo.
    #[serde(default)]
    pub publish: Publish,

    /// Repères de la timeline, par ordre de temps.
    #[serde(default)]
    pub markers: Vec<Marker>,

    /// Finition : push-in, punch-in, grain, vignettage, whooshs. Absente : le montage tel quel.
    #[serde(default)]
    pub finish: Option<Finish>,
}

/// Début d'une scène, nommé pour s'y retrouver sans connaître les secondes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub id: Uuid,
    pub time: f64,
    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepts: Vec<crate::review::IssueCode>,
}

impl Marker {
    pub(crate) fn remap(&mut self, map: impl Fn(f64) -> f64) -> bool {
        self.time = map(self.time);
        self.end = self.end.map(map);
        self.end.is_none_or(|end| end > self.time)
    }
}

pub const MAX_MARKERS: usize = 200;

pub const MAX_TITLE: usize = 100;
pub const MAX_DESCRIPTION: usize = 4000;
pub const MAX_HASHTAGS: usize = 30;

/// Ce qu'on colle sur YouTube et TikTok en publiant. Les hashtags sont gardés sans `#`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Publish {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub hashtags: Vec<String>,

    /// Adresse à mettre en avant : dans la description, ou dans la bio sur TikTok.
    #[serde(default)]
    pub link: String,
}

impl Publish {
    /// Texte nettoyé : hashtags sans `#` ni espace, sans doublon.
    pub fn normalized(mut self) -> Self {
        self.destination = self
            .destination
            .map(|d| d.trim().to_ascii_lowercase())
            .filter(|d| !d.is_empty());
        self.title = self.title.trim().into();
        self.description = self.description.trim().into();
        self.link = self.link.trim().into();

        let mut seen = Vec::<String>::new();
        for tag in self.hashtags.iter().flat_map(|t| t.split_whitespace()) {
            let tag = tag.trim_start_matches('#').trim_matches(',');
            if !tag.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(tag)) {
                seen.push(tag.into());
            }
        }
        self.hashtags = seen;

        self
    }

    pub fn validate(&self) -> Result<()> {
        if self.destination.as_ref().is_some_and(|d| {
            d.len() > 32 || !d.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        }) {
            return Err(Error::invalid(
                "destination attend un nom court de plateforme",
            ));
        }
        if self.title.chars().count() > MAX_TITLE {
            return Err(Error::invalid(format!(
                "le titre fait {MAX_TITLE} caractères au plus"
            )));
        }
        if self.description.chars().count() > MAX_DESCRIPTION {
            return Err(Error::invalid(format!(
                "la description fait {MAX_DESCRIPTION} caractères au plus"
            )));
        }
        if self.link.chars().count() > 300 || self.link.contains(char::is_whitespace) {
            return Err(Error::invalid(
                "le lien fait 300 caractères au plus, sans espace",
            ));
        }
        if self.hashtags.len() > MAX_HASHTAGS || self.hashtags.iter().any(|t| t.len() > 100) {
            return Err(Error::invalid(format!(
                "{MAX_HASHTAGS} hashtags au plus, de 100 caractères chacun"
            )));
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Audio,
    Text,
}

/// Rôle d'une piste : la musique est atténuée sous la voix, les sous-titres sont
/// remplacés d'un bloc.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackRole {
    #[default]
    Main,
    Voice,
    Music,
    Captions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: Uuid,
    pub kind: TrackKind,
    #[serde(default)]
    pub role: TrackRole,
    pub name: String,
    pub muted: bool,
    pub locked: bool,

    /// Piste vidéo : ses images ne s'affichent pas ; son son reste, régi par `muted`.
    #[serde(default)]
    pub hidden: bool,

    /// Piste musique : de combien de décibels elle baisse quand quelqu'un parle. 0 pour
    /// ne pas baisser ; absent, c'est automatique.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duck_db: Option<f64>,

    /// Toujours triés par `start`, sans chevauchement.
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Seule la finition peut remplacer ces clips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_by: Option<Generator>,
    pub id: Uuid,
    pub media_id: Option<Uuid>,

    /// Position sur la timeline.
    pub start: f64,

    /// Bornes dans le média source (0..durée pour un texte).
    pub in_point: f64,
    pub out_point: f64,
    pub volume_db: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_fade_in: Option<AudioFade>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_fade_out: Option<AudioFade>,

    /// 2 : deux fois plus vite.
    #[serde(default = "normal_speed")]
    pub speed: f64,
    #[serde(default)]
    pub framing: Framing,

    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub keyframes: Vec<Keyframe>,
    #[serde(default)]
    pub effects: Effects,

    /// Entrée en scène, par-dessus la fin du clip précédent.
    #[serde(default)]
    pub transition: Option<Transition>,
    pub text: Option<TextStyle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    Crossfade,

    /// Le clip entre en allant vers la gauche.
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,

    /// Éclair blanc.
    Flash,

    /// Depuis le noir.
    Black,

    /// Grossi, il reprend sa taille en apparaissant.
    Zoom,

    /// Se découvre comme un rideau, en allant vers la gauche.
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,

    /// Se découvre par un cercle qui s'ouvre.
    Circle,
}

impl TransitionKind {
    /// Le clip précédent reste-t-il visible dessous ?
    pub fn shows_previous(self) -> bool {
        !matches!(self, Self::Flash | Self::Black)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: f64,
}

fn normal_speed() -> f64 {
    1.0
}

/// Façon de remplir le canevas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Remplit en rognant ce qui dépasse.
    #[default]
    Cover,

    /// Image entière, sur fond noir.
    Contain,

    /// Image entière, sur elle-même agrandie et floutée.
    Blur,

    /// Image entière, qui laisse voir les pistes du dessous autour d'elle.
    Overlay,
}

/// Cadrage d'une vidéo ou d'une image.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Framing {
    pub fit: Fit,

    /// Zoom au début et à la fin du clip : progressif s'ils diffèrent.
    pub zoom: f64,
    pub zoom_end: f64,

    /// Point de l'image vers lequel on cadre, de 0 à 1.
    pub x: f64,
    pub y: f64,
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            fit: Fit::Cover,
            zoom: 1.0,
            zoom_end: 1.0,
            x: 0.5,
            y: 0.5,
        }
    }
}

impl Framing {
    pub fn is_animated(&self) -> bool {
        (self.zoom_end - self.zoom).abs() > 1e-3
    }

    /// Zoom à cet avancement (0..1) du clip.
    pub fn zoom_at(&self, progress: f64) -> f64 {
        self.zoom + (self.zoom_end - self.zoom) * progress.clamp(0.0, 1.0)
    }

    fn validate(&self) -> Result<()> {
        if !ZOOM_RANGE.contains(&self.zoom) || !ZOOM_RANGE.contains(&self.zoom_end) {
            return Err(Error::invalid("le zoom doit être entre 1 et 5"));
        }

        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err(Error::invalid("la position du cadrage va de 0 à 1"));
        }

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: Uuid,

    /// Relatif au dossier du projet.
    pub path: PathBuf,
    pub duration: f64,

    /// 0 pour un média sans image.
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub has_audio: bool,

    /// Image fixe : `duration` n'est qu'une proposition.
    #[serde(default)]
    pub still: bool,

    /// Vidéo en partie transparente : elle se pose sur les autres.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub transparent: bool,

    /// Média dont celui-ci est la copie au son nettoyé : les paroles sont les mêmes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleaned_from: Option<Uuid>,

    /// Description de la scène dont cette vidéo est le dessin, pour pouvoir la reprendre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<SceneRecipe>,
    pub proxy_path: Option<PathBuf>,
    #[serde(default)]
    pub thumbnail_path: Option<PathBuf>,
}

/// De quoi redessiner une scène.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneRecipe {
    pub name: String,
    pub scene: serde_json::Value,

    /// Nom d'un thème enregistré, ou thème décrit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<serde_json::Value>,

    /// Ce que l'utilisateur a rempli dans la fenêtre des scènes, s'il l'a faite là. Seule
    /// l'interface le lit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<serde_json::Value>,
}

impl MediaItem {
    pub fn has_video(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    pub fn file_name(&self) -> String {
        file_name(&self.path)
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Generator {
    FinishWhoosh,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioFade {
    Automatic,
    Disabled,
    Manual(f64),
}

impl Clip {
    /// Sans réglage explicite, le son suit les anciens fondus communs.
    pub(crate) fn audio_edges(&self, project: &Project) -> [(bool, f64); 2] {
        let Some((track, _)) = project.clip(self.id).ok() else {
            return [(false, 0.0); 2];
        };
        let Some(media) = self.media_id.and_then(|id| project.media(id).ok()) else {
            return [(false, 0.0); 2];
        };
        let i = track
            .clips
            .iter()
            .position(|c| c.id == self.id)
            .unwrap_or_default();
        let previous = i.checked_sub(1).and_then(|i| track.clips.get(i));
        let next = track.clips.get(i + 1);
        let follows = |a: &Clip, b: &Clip| {
            a.media_id == b.media_id
                && (a.end() - b.start).abs() < 0.02
                && (a.out_point - b.in_point).abs() < 0.02
        };
        let edge = |mode, common, cut| {
            let duration = match mode {
                Some(AudioFade::Disabled) => 0.0,
                Some(AudioFade::Manual(s)) => s,
                Some(AudioFade::Automatic) if cut && common == 0.0 => {
                    0.02_f64.min(self.duration() / 2.0)
                }
                _ => common,
            };
            (cut, duration)
        };
        [
            edge(
                self.audio_fade_in,
                self.fade_in,
                self.in_point > 0.0
                    && self.transition.is_none()
                    && !previous.is_some_and(|p| follows(p, self)),
            ),
            edge(
                self.audio_fade_out,
                self.fade_out,
                self.out_point < media.duration - EPSILON
                    && !next.is_some_and(|n| follows(self, n) || n.transition.is_some()),
            ),
        ]
    }

    /// Durée sur la timeline.
    pub fn duration(&self) -> f64 {
        self.source_duration() / self.speed
    }

    /// Durée lue dans la source.
    pub fn source_duration(&self) -> f64 {
        self.out_point - self.in_point
    }

    pub fn end(&self) -> f64 {
        self.start + self.duration()
    }

    pub fn of_media(media_id: Uuid, start: f64, in_point: f64, out_point: f64) -> Self {
        Self {
            id: Uuid::new_v4(),
            generated_by: None,
            media_id: Some(media_id),
            start,
            in_point,
            out_point,
            volume_db: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            audio_fade_in: Some(AudioFade::Automatic),
            audio_fade_out: Some(AudioFade::Automatic),
            speed: 1.0,
            framing: Framing::default(),
            transform: Transform::default(),
            keyframes: Vec::new(),
            effects: Effects::default(),
            transition: None,
            text: None,
        }
    }

    pub fn text(start: f64, duration: f64, style: TextStyle) -> Self {
        Self {
            media_id: None,
            text: Some(style),
            ..Self::of_media(Uuid::nil(), start, 0.0, duration)
        }
    }

    /// Instant de la timeline où est joué l'instant `source` du média.
    pub fn time_of(&self, source: f64) -> f64 {
        self.start + (source - self.in_point) / self.speed
    }

    /// Instant de la source joué à l'instant `time` de la timeline.
    pub fn source_at(&self, time: f64) -> f64 {
        self.in_point + (time - self.start) * self.speed
    }

    fn zoom_at(&self, time: f64) -> f64 {
        self.framing.zoom_at((time - self.start) / self.duration())
    }

    /// Partie du clip qui précède `time`.
    pub fn before(&self, time: f64) -> Self {
        let mut part = self.clone();
        part.out_point = self.source_at(time);
        part.framing.zoom_end = self.zoom_at(time);
        part.keys_before(time - self.start);
        part.fade_out = 0.0;
        part.audio_fade_out = part.audio_fade_out.map(|_| AudioFade::Automatic);
        part.fit_fades();
        part
    }

    /// Partie du clip qui commence à `time`.
    pub fn after(&self, time: f64) -> Self {
        let mut part = self.clone();
        part.start = time;
        part.in_point = self.source_at(time);
        part.framing.zoom = self.zoom_at(time);
        part.keys_after(time - self.start);
        part.fade_in = 0.0;
        part.audio_fade_in = part.audio_fade_in.map(|_| AudioFade::Automatic);
        part.transition = None;
        part.rebase_text();
        part.fit_fades();
        part
    }

    /// Un texte n'a pas de source : il repart toujours de zéro.
    pub fn rebase_text(&mut self) {
        let Some(text) = &mut self.text else { return };
        for time in &mut text.word_times {
            *time = (*time - self.in_point).max(0.0);
        }

        self.out_point -= self.in_point;
        self.in_point = 0.0;
    }

    /// Réduit fondus et transition pour qu'ils tiennent dans la durée du clip.
    pub fn fit_fades(&mut self) {
        let duration = self.duration();
        for edge in [&mut self.audio_fade_in, &mut self.audio_fade_out] {
            if let Some(AudioFade::Manual(s)) = edge {
                *s = s.min(duration);
            }
        }
        let total = self.fade_in + self.fade_out;
        let duration = self.duration().max(0.0);

        if let Some(transition) = &mut self.transition {
            transition.duration = transition.duration.min(duration);
        }

        if total > duration && total > 0.0 {
            let ratio = duration / total;
            self.fade_in *= ratio;
            self.fade_out *= ratio;
        }
    }
}

impl Track {
    pub fn new(kind: TrackKind, role: TrackRole, name: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            kind,
            role,
            name: name.into(),
            muted: false,
            locked: false,
            hidden: false,
            duck_db: None,
            clips: Vec::new(),
        }
    }

    pub fn end(&self) -> f64 {
        self.clips.iter().map(Clip::end).fold(0.0, f64::max)
    }

    /// Première place libre pour un clip de cette durée, à partir de `from`.
    pub fn free_after(&self, from: f64, duration: f64) -> f64 {
        let mut start = from.max(0.0);
        for clip in self.clips.iter().filter(|c| c.end() > from + EPSILON) {
            if clip.start >= start + duration - EPSILON {
                break;
            }

            start = start.max(clip.end());
        }

        start
    }

    pub fn sort(&mut self) {
        self.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
}

impl Project {
    pub fn new(name: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            fps: 30,
            duck_release_ms: Some(1200),
            width: 1080,
            height: 1920,
            tracks: vec![
                Track::new(TrackKind::Text, TrackRole::Main, "Texte"),
                Track::new(TrackKind::Video, TrackRole::Main, "Vidéo"),
                Track::new(TrackKind::Audio, TrackRole::Voice, "Voix"),
                Track::new(TrackKind::Audio, TrackRole::Music, "Musique"),
            ],
            media: Vec::new(),
            script: String::new(),
            publish: Publish::default(),
            markers: Vec::new(),
            finish: None,
        }
    }

    pub fn duration(&self) -> f64 {
        self.tracks.iter().map(Track::end).fold(0.0, f64::max)
    }

    pub fn track(&self, id: Uuid) -> Result<&Track> {
        self.tracks
            .iter()
            .find(|t| t.id == id)
            .ok_or(Error::TrackNotFound(id))
    }

    pub fn track_mut(&mut self, id: Uuid) -> Result<&mut Track> {
        self.tracks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(Error::TrackNotFound(id))
    }

    /// Piste à modifier : échoue si elle est verrouillée.
    pub fn editable_track(&mut self, id: Uuid) -> Result<&mut Track> {
        let track = self.track_mut(id)?;
        if track.locked {
            return Err(Error::TrackLocked(track.name.clone()));
        }

        Ok(track)
    }

    pub fn clip(&self, id: Uuid) -> Result<(&Track, &Clip)> {
        self.tracks
            .iter()
            .find_map(|t| t.clips.iter().find(|c| c.id == id).map(|c| (t, c)))
            .ok_or(Error::ClipNotFound(id))
    }

    pub fn media(&self, id: Uuid) -> Result<&MediaItem> {
        self.media
            .iter()
            .find(|m| m.id == id)
            .ok_or(Error::MediaNotFound(id))
    }

    pub fn media_index(&self, id: Uuid) -> Result<usize> {
        self.media
            .iter()
            .position(|m| m.id == id)
            .ok_or(Error::MediaNotFound(id))
    }

    pub fn track_index(&self, id: Uuid) -> Result<usize> {
        self.tracks
            .iter()
            .position(|t| t.id == id)
            .ok_or(Error::TrackNotFound(id))
    }

    /// Pistes où ce média est utilisé.
    pub fn tracks_using(&self, media_id: Uuid) -> Vec<Uuid> {
        let uses = |clip: &Clip| clip.media_id == Some(media_id);
        self.tracks
            .iter()
            .filter(|t| t.clips.iter().any(uses))
            .map(|t| t.id)
            .collect()
    }

    /// Nombre de clips tirés de ce média.
    pub fn uses_of(&self, media_id: Uuid) -> usize {
        self.tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| c.media_id == Some(media_id))
            .count()
    }

    /// Vérifie tous les invariants. Appelé au chargement et après chaque commande.
    pub fn validate(&self) -> Result<()> {
        if self
            .duck_release_ms
            .is_some_and(|r| !(1..=9000).contains(&r))
        {
            return Err(Error::invalid("relâchement hors limites"));
        }
        if !(1..=120).contains(&self.fps) {
            return Err(Error::invalid("la cadence doit être entre 1 et 120 i/s"));
        }

        for side in [self.width, self.height] {
            if !(16..=7680).contains(&side) || side % 2 != 0 {
                return Err(Error::invalid(
                    "les dimensions doivent être paires, entre 16 et 7680",
                ));
            }
        }

        if self.name.trim().is_empty() || self.name.chars().count() > 80 {
            return Err(Error::invalid("le nom du projet fait de 1 à 80 caractères"));
        }

        if let Some(finish) = &self.finish {
            finish.validate()?;
        }

        for item in &self.media {
            for path in [
                Some(&item.path),
                item.proxy_path.as_ref(),
                item.thumbnail_path.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                if !paths::is_safe_relative(path) {
                    return Err(Error::PathForbidden(path.display().to_string()));
                }
            }
        }

        for track in &self.tracks {
            self.validate_track(track)?;
        }

        self.validate_markers()
    }

    fn validate_markers(&self) -> Result<()> {
        if self.markers.len() > MAX_MARKERS {
            return Err(Error::invalid(format!(
                "un projet a au plus {MAX_MARKERS} repères"
            )));
        }

        for marker in &self.markers {
            if !(0.0..=MAX_PROJECT_DURATION).contains(&marker.time) {
                return Err(Error::invalid("un repère est hors de la timeline"));
            }

            if marker
                .end
                .is_some_and(|end| !(end > marker.time && end <= MAX_PROJECT_DURATION))
            {
                return Err(Error::invalid("fin de plage invalide"));
            }
            if !marker.accepts.is_empty()
                && (marker.end.is_none()
                    || marker.reason.as_deref().is_none_or(|s| s.trim().is_empty())
                    || marker.accepts.iter().any(|code| !code.acceptable()))
            {
                return Err(Error::invalid(
                    "une intention exige une plage, un motif et des suggestions autorisées",
                ));
            }
            if marker.name.trim().is_empty() || marker.name.chars().count() > 60 {
                return Err(Error::invalid(
                    "le nom d'un repère fait de 1 à 60 caractères",
                ));
            }
        }

        Ok(())
    }

    /// Pistes coupées ou masquées qui portent des clips : l'export les laisse de côté.
    pub fn muted_tracks(&self) -> Vec<&Track> {
        self.tracks
            .iter()
            .filter(|t| (t.muted || t.hidden) && !t.clips.is_empty())
            .collect()
    }

    fn validate_track(&self, track: &Track) -> Result<()> {
        if track
            .duck_db
            .is_some_and(|duck| !(0.0..=30.0).contains(&duck))
        {
            return Err(Error::invalid(
                "la musique baisse de 0 à 30 dB sous la voix",
            ));
        }

        if track.name.trim().is_empty() || track.name.chars().count() > 40 {
            return Err(Error::invalid(
                "le nom d'une piste fait de 1 à 40 caractères",
            ));
        }

        let role_fits = match track.role {
            TrackRole::Main => true,
            TrackRole::Voice | TrackRole::Music => track.kind == TrackKind::Audio,
            TrackRole::Captions => track.kind == TrackKind::Text,
        };

        if !role_fits {
            return Err(Error::invalid("ce rôle ne convient pas à cette piste"));
        }

        for clip in &track.clips {
            self.validate_clip(track, clip)?;
        }

        for pair in track.clips.windows(2) {
            if pair[1].start < pair[0].end() - EPSILON {
                return Err(Error::invalid(format!(
                    "deux clips se chevauchent sur la piste « {} » à {:.2} s",
                    track.name, pair[1].start
                )));
            }
        }

        Ok(())
    }

    fn validate_clip(&self, track: &Track, clip: &Clip) -> Result<()> {
        let numbers = [
            clip.start,
            clip.in_point,
            clip.out_point,
            clip.volume_db,
            clip.fade_in,
            clip.fade_out,
        ];

        if numbers.iter().any(|n| !n.is_finite()) {
            return Err(Error::invalid("un clip contient une valeur non numérique"));
        }

        if !SPEED_RANGE.contains(&clip.speed) {
            return Err(Error::invalid("la vitesse doit être entre 0,25 et 4"));
        }

        if clip.text.is_some() && clip.speed != 1.0 {
            return Err(Error::invalid("un texte n'a pas de vitesse"));
        }

        clip.framing.validate()?;
        clip.validate_motion()?;
        if let Some(transition) = &clip.transition {
            if track.kind != TrackKind::Video {
                return Err(Error::invalid(
                    "une transition va sur une vidéo ou une image",
                ));
            }

            if !(MIN_CLIP_DURATION..=2.0).contains(&transition.duration)
                || transition.duration > clip.duration() + EPSILON
            {
                return Err(Error::invalid(
                    "une transition dure de 0,05 à 2 s, sans dépasser le clip",
                ));
            }
        }

        if clip.start < -EPSILON || clip.in_point < -EPSILON {
            return Err(Error::invalid("un clip ne peut pas commencer avant 0 s"));
        }

        if clip.duration() < MIN_CLIP_DURATION - EPSILON {
            return Err(Error::invalid(format!(
                "un clip dure au moins {MIN_CLIP_DURATION} s"
            )));
        }

        if clip.end() > MAX_PROJECT_DURATION {
            return Err(Error::invalid(format!(
                "la timeline est limitée à {MAX_PROJECT_DURATION} s"
            )));
        }

        if !VOLUME_RANGE.contains(&clip.volume_db) {
            return Err(Error::invalid("le volume doit être entre -60 et +12 dB"));
        }

        if clip.fade_in < 0.0
            || clip.fade_out < 0.0
            || [clip.audio_fade_in, clip.audio_fade_out]
                .iter()
                .any(|edge| {
                    matches!(edge, Some(AudioFade::Manual(s))
if !s.is_finite() || *s <= 0.0 || *s > clip.duration())
                })
            || clip.fade_in + clip.fade_out > clip.duration() + EPSILON
        {
            return Err(Error::invalid("les fondus dépassent la durée du clip"));
        }

        match (track.kind, clip.media_id, &clip.text) {
            (TrackKind::Text, None, Some(style)) => style.validate(),
            (TrackKind::Video | TrackKind::Audio, Some(media_id), None) => {
                let media = self.media(media_id)?;
                let compatible = match track.kind {
                    TrackKind::Video => media.has_video(),
                    _ => media.has_audio,
                };

                if !compatible {
                    return Err(Error::invalid(format!(
                        "« {} » ne peut pas aller sur la piste « {} »",
                        media.file_name(),
                        track.name
                    )));
                }

                if !media.still && clip.out_point > media.duration + EPSILON {
                    return Err(Error::invalid(format!(
                        "le clip dépasse la fin de « {} » ({:.2} s)",
                        media.file_name(),
                        media.duration
                    )));
                }

                Ok(())
            }

            _ => Err(Error::invalid(format!(
                "ce clip ne peut pas aller sur la piste « {} »",
                track.name
            ))),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
