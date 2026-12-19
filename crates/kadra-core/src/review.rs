//! Vérification d'un montage avant l'export : ce que les skills demandent et que du code
//! peut contrôler.
//!
//! Les contrôles sont purs : ils lisent le projet, ses scènes, les mots de la voix et des
//! mesures faites à part (`Measures`). Le moteur rassemble le tout (`Engine::review_edit`).
//! Les messages sont lus par Claude : en anglais, avec la correction à faire.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    analysis::Loudness, model::Project, render::mix::MixReport, scene::Scene, transcribe::Word,
};

mod finish;
mod pace;
mod scenes;
pub(crate) mod sound;
mod text;

/// Une erreur bloque l'export proposé par Claude ; un avertissement se corrige ou se
/// justifie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueCode {
    /// Plus d'une animation d'entrée sur un élément de scène.
    TooManyEntrances,
    /// Plus d'une emphase (shake, float, stamp, pulse) dans une scène.
    TooManyEmphasis,
    /// Plus de deux familles de polices, sous-titres compris.
    TooManyFonts,
    /// Plus de deux couleurs saturées hors thème.
    TooManyAccents,
    /// Texte de moins de 42 px en 1080×1920, à l'échelle sinon.
    TextTooSmall,
    /// Texte sous l'interface des applications (bas et droite de l'image).
    OutsideSafeZone,
    TextOutsideFrame,
    /// Contraste du texte sous 4,5:1.
    LowContrast,
    /// Deux textes au même endroit en même temps.
    TextOverlap,
    /// Plus de 3 s sans coupe, scène, image clé ni zoom.
    StaticShot,
    /// Rien qui accroche avant 1,5 s.
    SlowHook,
    /// Silence de la voix de plus de 0,6 s sans rien qui bouge.
    DeadTime,
    /// Son de l'export hors de −14 ± 1 LUFS, ou crêtes au-dessus de −1 dBTP.
    LoudnessOff,
    /// La musique couvre la voix.
    VoiceMasked,
    /// Son coupé net, sans fondu : un clic.
    AbruptCut,
    SceneTextOverflow,
    SceneTextOccluded,
    /// Une transition ou une entrée de scène sans le whoosh de la finition.
    WhooshOff,
}

impl IssueCode {
    pub(crate) fn acceptable(self) -> bool {
        matches!(
            self,
            Self::StaticShot
                | Self::SlowHook
                | Self::DeadTime
                | Self::TooManyEntrances
                | Self::TooManyEmphasis
                | Self::TooManyFonts
                | Self::TooManyAccents
                | Self::WhooshOff
        )
    }
    pub fn severity(self) -> Severity {
        match self {
            Self::TextOutsideFrame
            | Self::SceneTextOverflow
            | Self::LowContrast
            | Self::LoudnessOff => Severity::Error,
            _ => Severity::Warning,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    #[serde(skip)]
    pub severity: Severity,
    pub code: IssueCode,

    /// Plage concernée sur la timeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<(f64, f64)>,

    /// Clip, scène ou élément concerné.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,

    pub message: String,
}

impl Issue {
    fn new(code: IssueCode, message: impl Into<String>) -> Self {
        Self {
            severity: code.severity(),
            code,
            at: None,
            target: None,
            message: message.into(),
        }
    }

    fn during(mut self, start: f64, end: f64) -> Self {
        let round = |t: f64| (t * 100.0).round() / 100.0;
        self.at = Some((round(start), round(end)));
        self
    }

    fn on(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub checked: Vec<&'static str>,
    pub unverified: Vec<&'static str>,
    /// 100 sans rien à redire.
    pub score: u32,
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub intentional: Vec<Issue>,
}

impl Report {
    fn apply_intentions(&mut self, markers: &[crate::model::Marker]) {
        for m in markers.iter().filter(|m| !m.accepts.is_empty()) {
            let (Some(end), Some(reason)) = (m.end, m.reason.as_deref()) else {
                continue;
            };
            let mut remaining = Vec::new();
            for mut issue in std::mem::take(&mut self.warnings) {
                let Some((a, b)) = issue.at else {
                    remaining.push(issue);
                    continue;
                };
                if !issue.code.acceptable()
                    || !m.accepts.contains(&issue.code)
                    || a >= end
                    || b <= m.time
                {
                    remaining.push(issue);
                    continue;
                }
                if a < m.time {
                    let mut left = issue.clone();
                    left.at = Some((a, m.time));
                    remaining.push(left);
                }
                if b > end {
                    let mut right = issue.clone();
                    right.at = Some((end, b));
                    remaining.push(right);
                }
                issue.at = Some((a.max(m.time), b.min(end)));
                issue.message = format!("{} (intentional: {reason})", issue.message);
                self.intentional.push(issue);
            }
            self.warnings = remaining;
        }
        self.score = score(&self.errors, &self.warnings);
    }

    pub fn new(issues: Vec<Issue>) -> Self {
        let (errors, warnings): (Vec<Issue>, Vec<Issue>) = issues
            .into_iter()
            .partition(|issue| issue.severity == Severity::Error);

        Self {
            checked: vec![],
            unverified: vec![],
            score: score(&errors, &warnings),
            errors,
            warnings,
            intentional: Vec::new(),
        }
    }
}

/// Une scène posée sur la timeline, relue depuis sa description.
pub struct PlacedScene {
    pub clip_id: Uuid,
    pub start: f64,
    pub end: f64,
    pub name: String,

    /// Calée sur la voix.
    pub scene: Scene,

    /// Description telle que Claude l'a écrite.
    pub value: Value,
}

/// Seuils des contrôles qu'un skill peut affiner : chacun vient d'une règle et de sa source.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub min_contrast: f64,
    pub large_contrast: f64,
    pub large_text_px: f64,
    pub voice_margin_db: f64,
    pub max_peak_dbtp: f64,
    /// Plus petit texte, en pixels pour 1080 sur le petit côté (typo-color).
    pub min_text_px: f64,
    /// Bas de la zone sûre, en fraction de la hauteur (typo-color).
    pub safe_bottom: f64,
    /// Droite de la zone sûre, en fraction de la largeur (typo-color).
    pub safe_right: f64,
    /// Familles de polices dans la vidéo (typo-color).
    pub max_families: usize,
    /// Couleurs saturées hors thème (typo-color).
    pub max_accents: usize,
    /// Plan figé au-delà, en secondes (direction).
    pub static_shot_s: f64,
    /// L'accroche arrive avant, en secondes (direction).
    pub hook_s: f64,
    /// Silence de la voix sans action au-delà, en secondes (direction).
    pub dead_time_s: f64,
}

mod defaults;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, serde::Deserialize)]
pub enum Motion {
    Still,
    Moving,
    Unknown,
}

/// Ce qui se mesure en rendant le montage.
#[derive(Default)]
pub struct Measures {
    pub(crate) edges: HashMap<(Uuid, u64), [sound::Level; 2]>,
    pub motion: HashMap<Uuid, Vec<Motion>>,
    pub mix: Option<MixReport>,

    /// Son du montage avant la mise au volume de l'export.
    pub loudness: Option<Loudness>,

    /// Luminance relative (0 à 1) de l'image sous chaque texte, par clip.
    pub behind: HashMap<Uuid, f64>,
}

pub struct Inputs<'a> {
    pub project: &'a Project,
    pub limits: &'a Limits,
    pub scenes: &'a [PlacedScene],

    /// Mots de la voix, en temps de la timeline.
    pub words: &'a [Word],
    pub measures: &'a Measures,
}

/// Tous les contrôles, dans l'ordre où Claude les corrige le mieux.
pub fn check(inputs: &Inputs) -> Report {
    let mut issues = Vec::new();
    issues.extend(scenes::check(inputs));
    issues.extend(text::check(inputs));
    let (pace, status) = pace::check(inputs);
    issues.extend(pace);
    let mut missing = false;
    issues.extend(sound::check(inputs, &mut missing));
    issues.extend(finish::check(inputs));

    let mut report = Report::new(issues);
    report.apply_intentions(&inputs.project.markers);
    report.checked.extend(["timeline", "pace"]);
    if missing {
        report.unverified.push("audio_edges");
    } else {
        report.checked.push("audio_edges");
    }
    report.checked.push("finish");
    match status {
        Some(true) => report.checked.push("source_motion"),
        Some(false) => {
            report.unverified.push("source_motion");
            if inputs
                .measures
                .motion
                .values()
                .any(|samples| samples.contains(&Motion::Unknown))
            {
                report.unverified.push("source_motion_unknown");
            }
        }
        None => {}
    }
    if !inputs.scenes.is_empty() {
        report.checked.push("scene_rules");
    }
    let measures = inputs.measures;
    for (name, done) in [
        ("mix", measures.mix.is_some()),
        ("loudness", measures.loudness.is_some()),
    ] {
        if done {
            report.checked.push(name);
        } else {
            report.unverified.push(name);
        }
    }
    if !measures.behind.is_empty() {
        report.checked.push("sampled_backdrops");
    }
    if measures.behind.is_empty() || text::missing_backdrop(inputs) {
        report.unverified.push("rendered_backdrops");
    }
    report
}

/// Boîte approchée d'un texte, en fractions de l'image : gauche, haut, droite, bas.
pub fn text_box(project: &Project, style: &crate::model::TextStyle) -> [f64; 4] {
    let place = text::Place::of(project, style);
    [place.left, place.top, place.right, place.bottom]
}

/// Le contraste d'un texte sans contour ni fond se mesure sur l'image.
pub fn needs_backdrop(project: &Project, style: &crate::model::TextStyle) -> bool {
    let unit = f64::from(project.width.min(project.height)) / 1080.0;
    style.outline < 2.0 * unit && !style.content.trim().is_empty()
}

/// Luminance relative WCAG d'un pixel.
pub fn luminance_of(r: u8, g: u8, b: u8) -> f64 {
    text::channels_luminance(r, g, b)
}

/// Une erreur coûte 12 points, un avertissement 4. Un même problème répété ne compte que
/// trois fois : un seul réglage le corrige souvent partout.
fn score(errors: &[Issue], warnings: &[Issue]) -> u32 {
    let weighed = |issues: &[Issue], weight: u32| -> u32 {
        let mut counts: HashMap<IssueCode, u32> = HashMap::new();
        for issue in issues {
            *counts.entry(issue.code).or_default() += 1;
        }

        counts.values().map(|n| n.min(&3) * weight).sum()
    };

    100u32.saturating_sub(weighed(errors, 12) + weighed(warnings, 4))
}

#[cfg(test)]
mod tests;
