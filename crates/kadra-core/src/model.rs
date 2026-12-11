//! Modèle de données. Tous les temps sont en secondes (`f64`) ; la conversion en
//! frames n'a lieu qu'au rendu.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{paths, Error, Result};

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
    pub width: u32,
    pub height: u32,

    /// Ordonnées de haut en bas : la première piste est au premier plan.
    pub tracks: Vec<Track>,
    pub media: Vec<MediaItem>,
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

    /// Toujours triés par `start`, sans chevauchement.
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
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

    /// 2 : deux fois plus vite.
    #[serde(default = "normal_speed")]
    pub speed: f64,
    #[serde(default)]
    pub framing: Framing,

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
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: f64,
}

/// Animation d'un texte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Animation {
    #[default]
    None,

    /// Grossit en rebondissant.
    Pop,

    /// Monte en apparaissant.
    Slide,

    /// Le mot prononcé change de couleur.
    Highlight,

    /// Un mot à la fois.
    Word,

    /// Les mots s'ajoutent un à un.
    Reveal,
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
pub struct TextStyle {
    pub content: String,

    /// Taille en pixels du canevas du projet.
    pub size: f64,

    /// `#RRGGBB`.
    pub color: String,

    /// `#RRGGBB` ou `#RRGGBBAA`.
    pub background: Option<String>,

    /// Épaisseur du contour en pixels.
    pub outline: f64,
    pub outline_color: String,

    /// Centre du texte, en fraction (0..1) du canevas.
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub animation: Animation,

    /// Couleur du mot prononcé.
    #[serde(default = "highlight")]
    pub highlight_color: String,

    /// Début de chaque mot depuis le début du clip ; ignoré s'il n'y en a pas autant que
    /// de mots.
    #[serde(default)]
    pub word_times: Vec<f64>,
}

fn highlight() -> String {
    "#FFD400".into()
}

/// Mot d'un texte et ce qui le sépare du précédent.
pub struct TextWord<'a> {
    pub text: &'a str,
    space: Option<char>,
}

impl TextWord<'_> {
    /// Séparateur au format ASS.
    pub fn separator(&self) -> String {
        match self.space {
            Some('\n') => "\\N".into(),
            Some(_) => " ".into(),
            None => String::new(),
        }
    }
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            content: String::new(),
            size: 84.0,
            color: "#FFFFFF".into(),
            background: None,
            outline: 6.0,
            outline_color: "#000000".into(),
            x: 0.5,
            y: 0.6,
            animation: Animation::None,
            highlight_color: highlight(),
            word_times: Vec::new(),
        }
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
    pub proxy_path: Option<PathBuf>,
    #[serde(default)]
    pub thumbnail_path: Option<PathBuf>,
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

impl Clip {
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
            media_id: Some(media_id),
            start,
            in_point,
            out_point,
            volume_db: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            speed: 1.0,
            framing: Framing::default(),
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
        part.fade_out = 0.0;
        part.fit_fades();
        part
    }

    /// Partie du clip qui commence à `time`.
    pub fn after(&self, time: f64) -> Self {
        let mut part = self.clone();
        part.start = time;
        part.in_point = self.source_at(time);
        part.framing.zoom = self.zoom_at(time);
        part.fade_in = 0.0;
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
            width: 1080,
            height: 1920,
            tracks: vec![
                Track::new(TrackKind::Text, TrackRole::Main, "Texte"),
                Track::new(TrackKind::Video, TrackRole::Main, "Vidéo"),
                Track::new(TrackKind::Audio, TrackRole::Voice, "Voix"),
                Track::new(TrackKind::Audio, TrackRole::Music, "Musique"),
            ],
            media: Vec::new(),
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

        Ok(())
    }

    fn validate_track(&self, track: &Track) -> Result<()> {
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

impl TextStyle {
    pub fn words(&self) -> Vec<TextWord<'_>> {
        let mut words = Vec::new();
        for (row, line) in self.content.split('\n').enumerate() {
            for (column, text) in line.split(' ').enumerate() {
                if text.is_empty() {
                    continue;
                }

                let space = match (words.is_empty(), row, column) {
                    (true, _, _) => None,
                    (_, _, 0) => Some('\n'),
                    _ => Some(' '),
                };

                words.push(TextWord { text, space });
            }
        }

        words
    }

    /// Début de chaque mot, depuis le début du clip. Sans mesure, les mots se partagent la
    /// durée selon leur longueur.
    pub fn word_starts(&self, duration: f64) -> Vec<f64> {
        let words = self.words();
        if self.word_times.len() == words.len() {
            return self.word_times.clone();
        }

        let weight = |word: &TextWord| word.text.chars().count() as f64 + 1.0;
        let total: f64 = words.iter().map(weight).sum();
        let mut before = 0.0;
        words
            .iter()
            .map(|word| {
                let start = duration * before / total;
                before += weight(word);
                start
            })
            .collect()
    }

    pub fn validate(&self) -> Result<()> {
        if self.content.trim().is_empty() {
            return Err(Error::invalid("le texte est vide"));
        }

        if self.content.chars().count() > 500 {
            return Err(Error::invalid("le texte dépasse 500 caractères"));
        }

        if !(8.0..=400.0).contains(&self.size) {
            return Err(Error::invalid(
                "la taille du texte doit être entre 8 et 400",
            ));
        }

        if !(0.0..=40.0).contains(&self.outline) {
            return Err(Error::invalid("le contour doit être entre 0 et 40"));
        }

        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err(Error::invalid("la position du texte va de 0 à 1"));
        }

        if self.word_times.iter().any(|t| !t.is_finite() || *t < 0.0) {
            return Err(Error::invalid("le minutage des mots est invalide"));
        }

        for color in [
            Some(&self.color),
            Some(&self.outline_color),
            Some(&self.highlight_color),
            self.background.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if !is_hex_color(color) {
                return Err(Error::invalid(format!(
                    "couleur invalide : {color} (attendu : #RRGGBB)"
                )));
            }
        }

        Ok(())
    }
}

fn is_hex_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn media(name: &str, duration: f64, video: bool) -> MediaItem {
        MediaItem {
            id: Uuid::new_v4(),
            path: PathBuf::from("media").join(name),
            duration,
            width: if video { 1080 } else { 0 },
            height: if video { 1920 } else { 0 },
            fps: if video { 30.0 } else { 0.0 },
            has_audio: true,
            still: false,
            proxy_path: None,
            thumbnail_path: None,
        }
    }

    pub fn clip(media_id: Uuid, start: f64, in_point: f64, out_point: f64) -> Clip {
        Clip::of_media(media_id, start, in_point, out_point)
    }

    /// Ajoute une image fixe au projet.
    pub fn still(p: &mut Project) -> Uuid {
        let item = MediaItem {
            still: true,
            has_audio: false,
            ..media("photo.jpg", 4.0, true)
        };

        let id = item.id;
        p.media.push(item);
        id
    }

    #[test]
    fn old_files_get_default_speed_and_framing() {
        let mut json = serde_json::to_value(sample()).unwrap();
        let clip = json["tracks"][1]["clips"][0].as_object_mut().unwrap();
        clip.remove("speed").unwrap();
        clip.remove("framing").unwrap();
        let p: Project = serde_json::from_value(json).unwrap();
        assert_eq!(p.tracks[1].clips[0].speed, 1.0);
        assert_eq!(p.tracks[1].clips[0].framing, Framing::default());
    }

    #[test]
    fn speed_changes_duration_and_source_time() {
        let mut c = clip(Uuid::nil(), 1.0, 2.0, 6.0);
        c.speed = 2.0;
        c.framing.zoom_end = 2.0;
        assert_eq!((c.duration(), c.end()), (2.0, 3.0));
        assert_eq!((c.source_at(2.0), c.time_of(4.0)), (4.0, 2.0));
        let (left, right) = (c.before(2.0), c.after(2.0));
        assert_eq!((left.end(), left.out_point), (2.0, 4.0));
        assert_eq!((right.in_point, right.end()), (4.0, 3.0));
        assert_eq!((left.framing.zoom_end, right.framing.zoom), (1.5, 1.5));
    }

    #[test]
    fn rejects_bad_speed_and_framing_but_stretches_stills() {
        for change in [
            (|c: &mut Clip| c.speed = 0.0) as fn(&mut Clip),
            |c| c.speed = f64::NAN,
            |c| c.framing.zoom = 0.5,
            |c| c.framing.x = 1.5,
        ] {
            let mut p = sample();
            change(&mut p.tracks[1].clips[0]);
            assert!(p.validate().is_err());
        }

        let mut p = sample();
        let id = still(&mut p);
        p.tracks[1].clips.push(clip(id, 8.0, 0.0, 30.0));
        p.validate().unwrap();
    }

    pub fn text_clip(content: &str, start: f64, duration: f64) -> Clip {
        let style = TextStyle {
            content: content.into(),
            ..TextStyle::default()
        };

        Clip::text(start, duration, style)
    }

    /// Texte / Vidéo (2 clips) / Voix / Musique.
    pub fn sample() -> Project {
        let mut p = Project::new("Test");
        let video = media("scene.mp4", 20.0, true);
        let voice = media("voix.wav", 8.0, false);
        let music = media("musique.mp3", 60.0, false);
        p.tracks[0].clips = vec![text_clip("Bonjour", 1.0, 2.0)];
        p.tracks[1].clips = vec![
            clip(video.id, 0.0, 2.0, 6.0),
            clip(video.id, 4.0, 10.0, 14.0),
        ];

        p.tracks[2].clips = vec![clip(voice.id, 0.5, 0.0, 6.0)];
        p.tracks[3].clips = vec![clip(music.id, 0.0, 0.0, 8.0)];
        p.media = vec![video, voice, music];
        p
    }

    #[test]
    fn sample_is_valid() {
        sample().validate().unwrap();
        assert_eq!(sample().duration(), 8.0);
    }

    #[test]
    fn words_keep_their_lines_and_times() {
        let mut style = TextStyle {
            content: "Un  deux\ntrois".into(),
            ..TextStyle::default()
        };

        let words = style.words();
        let joined: String = words.iter().map(|w| w.separator() + w.text).collect();
        assert_eq!(joined, "Un deux\\Ntrois");
        assert_eq!(style.word_starts(14.0), [0.0, 3.0, 8.0]);
        style.word_times = vec![0.0, 1.0, 2.0];
        assert_eq!(style.word_starts(14.0), [0.0, 1.0, 2.0]);
        let mut c = Clip::text(5.0, 3.0, style);
        c = c.after(6.5);
        let text = c.text.unwrap();
        assert_eq!(text.word_times, [0.0, 0.0, 0.5]);
    }

    #[test]
    fn rejects_bad_transitions() {
        let transition = |duration| {
            Some(Transition {
                kind: TransitionKind::Crossfade,
                duration,
            })
        };

        let mut p = sample();
        p.tracks[1].clips[1].transition = transition(0.5);
        p.validate().unwrap();

        for duration in [0.0, 3.0, f64::NAN] {
            p.tracks[1].clips[1].transition = transition(duration);
            assert!(p.validate().is_err());
        }

        let mut p = sample();
        p.tracks[2].clips[0].transition = transition(0.5);
        assert!(p.validate().is_err());
    }

    #[test]
    fn rejects_overlap() {
        let mut p = sample();
        p.tracks[1].clips[1].start = 3.5;
        assert!(p.validate().is_err());
    }

    #[test]
    fn rejects_out_of_media_and_nan() {
        let mut p = sample();
        p.tracks[2].clips[0].out_point = 8.5;
        assert!(p.validate().is_err());
        let mut p = sample();
        p.tracks[2].clips[0].start = f64::NAN;
        assert!(p.validate().is_err());
    }

    #[test]
    fn rejects_audio_on_video_track_and_bad_color() {
        let mut p = sample();
        let voice = p.media[1].id;
        p.tracks[1].clips = vec![clip(voice, 0.0, 0.0, 1.0)];
        assert!(p.validate().is_err());

        let mut p = sample();
        if let Some(t) = p.tracks[0].clips[0].text.as_mut() {
            t.color = "red:textfile=/etc/passwd".into();
        }

        assert!(p.validate().is_err());
    }

    #[test]
    fn rejects_media_path_outside_project() {
        let mut p = sample();
        p.media[0].path = PathBuf::from("../secret.mp4");
        assert!(p.validate().is_err());
    }
}
