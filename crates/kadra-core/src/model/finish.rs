//! Finition d'un projet : ce qui donne au montage l'allure d'une vidéo faite par un pro, sans
//! toucher aux clips. Appliquée au rendu, sauf les whooshs, qui sont des clips d'une piste
//! « SFX » qu'on peut couper ou déplacer.

use serde::{Deserialize, Serialize};

use super::{Clip, Project, Property, TrackKind};
use crate::{Error, Result};

/// Grossissement d'un plan long au fil du plan.
pub const PUSH_IN: f64 = 0.04;

/// Un plan plus court reste fixe : le push-in n'aurait pas le temps de se sentir.
pub const PUSH_MIN: f64 = 2.0;

/// Coup de zoom sur un mot : monte de 10 % en 120 ms, revient en 300 ms.
pub const PUNCH: f64 = 0.10;
pub const PUNCH_UP: f64 = 0.12;
pub const PUNCH_DOWN: f64 = 0.30;

/// Au-delà, les coups de zoom lassent, et le graphe de ffmpeg s'allonge.
pub const MAX_PUNCHES: usize = 30;

/// Volume des whooshs : bien sous la voix.
pub const WHOOSH_DB: f64 = -20.0;

/// Le whoosh de `synth` dure 1 s et culmine à mi-course : il part 0,5 s avant la coupe.
pub const WHOOSH_LEAD: f64 = 0.5;

/// Fondu d'un whoosh rogné au début de la vidéo.
pub const WHOOSH_FADE: f64 = 0.05;

/// Nom de la piste des whooshs, refaite à chaque fois.
pub const SFX_TRACK: &str = "SFX";

/// Deux whooshs trop proches se mangent : un seul suffit.
const WHOOSH_GAP: f64 = 0.6;

const MAX_WHOOSHES: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Finish {
    /// Les plans de plus de 2 s sans images clés grossissent de 1,00 à 1,04.
    pub push_in: bool,

    /// Mots de la voix qui donnent un coup de zoom.
    pub punch_words: Vec<String>,

    /// Grain de pellicule, de 0 à 0,2.
    pub grain: f64,

    /// Assombrissement des coins, de 0 à 0,5.
    pub vignette: f64,

    /// Un whoosh à chaque transition et à chaque entrée de scène.
    pub whoosh: bool,

    /// Instants des coups de zoom sur la timeline, trouvés dans la transcription juste avant
    /// le rendu.
    #[serde(skip)]
    pub punches: Vec<f64>,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            push_in: true,
            punch_words: Vec::new(),
            grain: 0.03,
            vignette: 0.15,
            whoosh: true,
            punches: Vec::new(),
        }
    }
}

impl Finish {
    pub fn validate(&self) -> Result<()> {
        if !(0.0..=0.2).contains(&self.grain) {
            return Err(Error::invalid("grain va de 0 à 0,2"));
        }
        if !(0.0..=0.5).contains(&self.vignette) {
            return Err(Error::invalid("vignette va de 0 à 0,5"));
        }
        if self.punch_words.len() > MAX_PUNCHES {
            return Err(Error::invalid("30 mots au plus dans punch_words"));
        }

        Ok(())
    }

    /// Le clip grossit au fil du plan : un plan long d'une piste principale (`main`), sans
    /// images clés de cadre, qui n'est ni une scène ni posé par-dessus.
    pub fn pushes(&self, project: &Project, main: bool, clip: &Clip) -> bool {
        let Some(media) = clip.media_id.and_then(|id| project.media(id).ok()) else {
            return false;
        };
        let moved = clip
            .keyframes
            .iter()
            .any(|k| k.property != Property::Volume);

        self.push_in
            && main
            && media.scene.is_none()
            && !clip.is_floating()
            && !moved
            && clip.end() - clip.start > PUSH_MIN
    }

    /// Grossissement dû aux coups de zoom, `time` secondes après le début de la timeline.
    pub fn punch_at(&self, time: f64) -> f64 {
        self.punches
            .iter()
            .map(|&at| punch(time - at))
            .fold(0.0, f64::max)
    }
}

/// Coup de zoom `since` secondes après le mot.
fn punch(since: f64) -> f64 {
    if since < 0.0 {
        0.0
    } else if since < PUNCH_UP {
        PUNCH * since / PUNCH_UP
    } else if since < PUNCH_UP + PUNCH_DOWN {
        PUNCH * (1.0 - (since - PUNCH_UP) / PUNCH_DOWN)
    } else {
        0.0
    }
}

/// Instants des coupes qui méritent un whoosh : les transitions et les entrées de scène.
pub fn whoosh_times(project: &Project) -> Vec<f64> {
    let mut times: Vec<f64> = project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.hidden)
        .flat_map(|t| &t.clips)
        .filter(|clip| {
            let scene = clip
                .media_id
                .and_then(|id| project.media(id).ok())
                .is_some_and(|m| m.scene.is_some());
            clip.transition.is_some() || scene
        })
        .map(|clip| clip.start)
        .collect();
    times.sort_by(f64::total_cmp);

    let mut kept: Vec<f64> = Vec::new();
    for time in times {
        if kept.last().is_none_or(|last| time - last >= WHOOSH_GAP) {
            kept.push(time);
        }
    }
    kept.truncate(MAX_WHOOSHES);
    kept
}

#[cfg(test)]
mod tests;
