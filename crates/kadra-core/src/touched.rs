//! Ce qu'une modification a changé autour d'elle, pour que rien ne bouge en silence.

use serde::Serialize;
use uuid::Uuid;

use crate::model::{Clip, Project, Track, TrackKind, TrackRole};

const EPSILON: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipChange {
    Removed,

    /// Raccourci, ou coupé en deux.
    Cut,

    /// Seconde moitié d'un clip coupé en deux.
    Added,

    /// Bruitage resté en place sous une image qui a changé.
    Kept,
}

/// Clip touché. Les instants sont ceux d'après, ou d'avant s'il a disparu.
#[derive(Debug, Clone, Serialize)]
pub struct TouchedClip {
    pub clip_id: Uuid,
    pub track: String,
    pub name: String,
    pub change: ClipChange,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Touched {
    pub clips: Vec<TouchedClip>,

    /// Nombre de clips seulement déplacés.
    pub moved: usize,
}

/// Compare le projet avant et après le remplacement du passage `range` par `inserted`.
pub fn compare(
    before: &Project,
    after: &Project,
    (start, end): (f64, f64),
    inserted: Option<Uuid>,
) -> Touched {
    let mut touched = Touched {
        clips: Vec::new(),
        moved: 0,
    };

    for track in &before.tracks {
        for clip in &track.clips {
            let Ok((_, now)) = after.clip(clip.id) else {
                touched
                    .clips
                    .push(describe(before, track, clip, ClipChange::Removed));
                continue;
            };

            let moved = (now.start - clip.start).abs() > EPSILON;
            let sound = track.kind == TrackKind::Audio
                && !matches!(track.role, TrackRole::Voice | TrackRole::Music);

            if (now.duration() - clip.duration()).abs() > EPSILON {
                touched
                    .clips
                    .push(describe(after, track, now, ClipChange::Cut));
            } else if moved {
                touched.moved += 1;
            } else if sound && clip.start >= start - EPSILON && clip.start < end - EPSILON {
                touched
                    .clips
                    .push(describe(after, track, now, ClipChange::Kept));
            }
        }
    }

    for track in &after.tracks {
        for clip in &track.clips {
            if Some(clip.id) != inserted && before.clip(clip.id).is_err() {
                touched
                    .clips
                    .push(describe(after, track, clip, ClipChange::Added));
            }
        }
    }

    touched
        .clips
        .sort_by(|a, b| a.start.total_cmp(&b.start).then(a.track.cmp(&b.track)));
    touched
}

fn describe(project: &Project, track: &Track, clip: &Clip, change: ClipChange) -> TouchedClip {
    let name = match (&clip.text, clip.media_id) {
        (Some(text), _) => text.content.clone(),
        (None, Some(id)) => project.media(id).map(|m| m.file_name()).unwrap_or_default(),
        (None, None) => String::new(),
    };

    TouchedClip {
        clip_id: clip.id,
        track: track.name.clone(),
        name,
        change,
        start: clip.start,
        end: clip.end(),
    }
}
