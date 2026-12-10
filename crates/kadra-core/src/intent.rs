//! Intentions d'édition, communes à l'UI et au serveur MCP, traduites en commandes.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    command::{
        AddClip, AddText, EditCommand, MoveClip, RemoveClip, SetAudio, SetTrack, SplitClip,
        TrimClip, UpdateText,
    },
    model::{Clip, Project, TextStyle, Track, TrackKind, TrackRole},
    Error, Result,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditIntent {
    AddClip {
        media_id: Uuid,
        /// Par défaut : piste vidéo, ou piste voix pour un média audio.
        track_id: Option<Uuid>,
        /// Par défaut : à la fin de la piste.
        start: Option<f64>,
        in_point: Option<f64>,
        out_point: Option<f64>,
    },
    RemoveClip {
        clip_id: Uuid,
        #[serde(default)]
        ripple: bool,
    },
    MoveClip {
        clip_id: Uuid,
        track_id: Option<Uuid>,
        start: f64,
    },
    TrimClip {
        clip_id: Uuid,
        start: Option<f64>,
        in_point: Option<f64>,
        out_point: Option<f64>,
    },
    SplitClip {
        clip_id: Uuid,
        at: f64,
    },
    AddText {
        track_id: Option<Uuid>,
        start: f64,
        duration: f64,
        #[serde(flatten)]
        style: TextPatch,
    },
    UpdateText {
        clip_id: Uuid,
        #[serde(flatten)]
        style: TextPatch,
    },
    SetAudio {
        clip_id: Uuid,
        volume_db: Option<f64>,
        fade_in: Option<f64>,
        fade_out: Option<f64>,
    },
    SetTrack {
        track_id: Uuid,
        muted: Option<bool>,
        locked: Option<bool>,
    },
}

/// Modification partielle d'un style de texte.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TextPatch {
    pub content: Option<String>,
    pub size: Option<f64>,
    pub color: Option<String>,
    /// Chaîne vide pour retirer le fond.
    pub background: Option<String>,
    pub outline: Option<f64>,
    pub outline_color: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

impl TextPatch {
    fn apply(self, mut style: TextStyle) -> TextStyle {
        if let Some(v) = self.content {
            style.content = v.replace("\r\n", "\n");
        }
        if let Some(v) = self.size {
            style.size = v;
        }
        if let Some(v) = self.color {
            style.color = v;
        }
        if let Some(v) = self.background {
            style.background = (!v.is_empty()).then_some(v);
        }
        if let Some(v) = self.outline {
            style.outline = v;
        }
        if let Some(v) = self.outline_color {
            style.outline_color = v;
        }
        if let Some(v) = self.x {
            style.x = v;
        }
        if let Some(v) = self.y {
            style.y = v;
        }
        style
    }
}

/// Résultat d'une modification.
#[derive(Debug, Clone, Serialize)]
pub struct EditOutcome {
    pub label: String,
    /// Clip créé ou modifié.
    pub clip_id: Option<Uuid>,
    pub revision: u64,
}

impl EditIntent {
    /// Construit la commande et indique le clip créé ou modifié.
    pub fn into_command(self, project: &Project) -> Result<(Box<dyn EditCommand>, Option<Uuid>)> {
        Ok(match self {
            Self::AddClip {
                media_id,
                track_id,
                start,
                in_point,
                out_point,
            } => {
                let media = project.media(media_id)?;
                let track = match track_id {
                    Some(id) => project.track(id)?,
                    None if media.has_video() => default_track(project, TrackKind::Video)?,
                    None => default_track(project, TrackKind::Audio)?,
                };
                let clip = Clip {
                    id: Uuid::new_v4(),
                    media_id: Some(media_id),
                    start: start.unwrap_or_else(|| track.end()),
                    in_point: in_point.unwrap_or(0.0),
                    out_point: out_point.unwrap_or(media.duration),
                    // Une musique à plein volume couvre la voix.
                    volume_db: if track.role == TrackRole::Music {
                        -12.0
                    } else {
                        0.0
                    },
                    fade_in: 0.0,
                    fade_out: 0.0,
                    text: None,
                };
                let id = clip.id;
                (Box::new(AddClip::new(track.id, clip)), Some(id))
            }
            Self::RemoveClip { clip_id, ripple } => {
                (Box::new(RemoveClip::new(clip_id, ripple)), None)
            }
            Self::MoveClip {
                clip_id,
                track_id,
                start,
            } => (
                Box::new(MoveClip::new(clip_id, track_id, start)),
                Some(clip_id),
            ),
            Self::TrimClip {
                clip_id,
                start,
                in_point,
                out_point,
            } => {
                let clip = project.clip(clip_id)?.1;
                let command = TrimClip::new(
                    clip_id,
                    start.unwrap_or(clip.start),
                    in_point.unwrap_or(clip.in_point),
                    out_point.unwrap_or(clip.out_point),
                );
                (Box::new(command), Some(clip_id))
            }
            Self::SplitClip { clip_id, at } => {
                let right = Uuid::new_v4();
                (Box::new(SplitClip::new(clip_id, at, right)), Some(right))
            }
            Self::AddText {
                track_id,
                start,
                duration,
                style,
            } => {
                let track = match track_id {
                    Some(id) => project.track(id)?,
                    None => default_track(project, TrackKind::Text)?,
                };
                let clip = Clip {
                    id: Uuid::new_v4(),
                    media_id: None,
                    start,
                    in_point: 0.0,
                    out_point: duration,
                    volume_db: 0.0,
                    fade_in: 0.0,
                    fade_out: 0.0,
                    text: Some(style.apply(TextStyle::default())),
                };
                let id = clip.id;
                (Box::new(AddText::new(track.id, clip)), Some(id))
            }
            Self::UpdateText { clip_id, style } => {
                let current = project
                    .clip(clip_id)?
                    .1
                    .text
                    .clone()
                    .ok_or_else(|| Error::invalid("ce clip n'est pas un texte"))?;
                (
                    Box::new(UpdateText::new(clip_id, style.apply(current))),
                    Some(clip_id),
                )
            }
            Self::SetAudio {
                clip_id,
                volume_db,
                fade_in,
                fade_out,
            } => {
                let clip = project.clip(clip_id)?.1;
                let command = SetAudio::new(
                    clip_id,
                    volume_db.unwrap_or(clip.volume_db),
                    fade_in.unwrap_or(clip.fade_in),
                    fade_out.unwrap_or(clip.fade_out),
                );
                (Box::new(command), Some(clip_id))
            }
            Self::SetTrack {
                track_id,
                muted,
                locked,
            } => {
                let track = project.track(track_id)?;
                let command = SetTrack::new(
                    track_id,
                    muted.unwrap_or(track.muted),
                    locked.unwrap_or(track.locked),
                );
                (Box::new(command), None)
            }
        })
    }
}

fn default_track(project: &Project, kind: TrackKind) -> Result<&Track> {
    project
        .tracks
        .iter()
        .find(|t| t.kind == kind)
        .ok_or_else(|| Error::invalid("aucune piste ne convient à ce clip"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        command::{History, Origin},
        model::tests::sample,
    };

    fn run(project: &mut Project, json: serde_json::Value) -> Result<Option<Uuid>> {
        let intent: EditIntent = serde_json::from_value(json).unwrap();
        let (command, id) = intent.into_command(project)?;
        History::default().execute(project, command, Origin::Ui)?;
        Ok(id)
    }

    #[test]
    fn add_clip_defaults_to_end_of_matching_track() {
        let mut p = sample();
        let media = p.media[1].id;
        let id = run(
            &mut p,
            serde_json::json!({"type": "add_clip", "media_id": media}),
        )
        .unwrap()
        .unwrap();
        let (track, clip) = p.clip(id).unwrap();
        assert_eq!(track.name, "Voix");
        assert_eq!((clip.start, clip.duration()), (6.5, 8.0));
    }

    #[test]
    fn text_patch_keeps_other_fields() {
        let mut p = sample();
        let id = p.tracks[0].clips[0].id;
        run(
            &mut p,
            serde_json::json!({"type": "update_text", "clip_id": id, "y": 0.2}),
        )
        .unwrap();
        let style = p.clip(id).unwrap().1.text.clone().unwrap();
        assert_eq!((style.content.as_str(), style.y), ("Bonjour", 0.2));
    }

    #[test]
    fn trim_keeps_unspecified_points() {
        let mut p = sample();
        let id = p.tracks[1].clips[0].id;
        run(
            &mut p,
            serde_json::json!({"type": "trim_clip", "clip_id": id, "out_point": 5.0}),
        )
        .unwrap();
        let c = p.clip(id).unwrap().1;
        assert_eq!((c.start, c.in_point, c.out_point), (0.0, 2.0, 5.0));
    }

    #[test]
    fn update_text_on_video_is_refused() {
        let mut p = sample();
        let id = p.tracks[1].clips[0].id;
        assert!(run(
            &mut p,
            serde_json::json!({"type": "update_text", "clip_id": id})
        )
        .is_err());
    }
}
