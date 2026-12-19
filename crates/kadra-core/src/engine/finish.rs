//! Whooshs de la finition : une piste « SFX » refaite d'après les coupes du montage.

use serde_json::{json, Value};

use super::*;
use crate::{
    intent::EditIntent,
    model::{
        finish::{whoosh_times, SFX_TRACK, WHOOSH_DB, WHOOSH_FADE, WHOOSH_LEAD},
        Clip, MediaItem, Track, TrackKind,
    },
    synth::{Effect, Sound},
};

impl Engine {
    /// Refait la piste « SFX » : un whoosh à chaque transition et à chaque entrée de scène,
    /// ou plus rien si la finition n'en veut pas. Retourne le nombre de whooshs posés.
    pub async fn sync_whooshes(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        let (_, project) = self.snapshot();
        let wanted = project.finish.as_ref().is_some_and(|f| f.whoosh);
        let times = if wanted {
            whoosh_times(&project)
        } else {
            Vec::new()
        };

        let track = sfx_track(&project);
        // Seuls les whooshs de la finition sont refaits : un bruitage posé à la main sur la
        // même piste reste.
        let generated = |media: Option<Uuid>| {
            media.is_some_and(|id| project.media.iter().any(|m| m.id == id && is_whoosh(m)))
        };
        let old: Vec<Uuid> = track
            .map(|t| {
                let clips = t.clips.iter().filter(|c| generated(c.media_id));
                clips.map(|c| c.id).collect()
            })
            .unwrap_or_default();
        if times.is_empty() && old.is_empty() {
            return Ok(0);
        }

        let mut actions: Vec<Value> = old
            .iter()
            .map(|id| json!({ "type": "remove_clip", "clip_id": id }))
            .collect();

        if !times.is_empty() {
            let media = match project.media.iter().find(|m| is_whoosh(m)) {
                Some(media) => media.clone(),
                None => {
                    self.add_sound(Sound::Effect {
                        effect: Effect::Whoosh,
                    })
                    .await?
                }
            };

            let track_id = match track {
                Some(track) => track.id,
                None => {
                    let add = EditIntent::AddTrack {
                        kind: TrackKind::Audio,
                        role: None,
                        name: Some(SFX_TRACK.into()),
                        index: None,
                    };
                    self.edit(add, origin)?;
                    let (_, project) = self.snapshot();
                    sfx_track(&project)
                        .map(|t| t.id)
                        .ok_or_else(|| Error::invalid("la piste SFX n'a pas pu être créée"))?
                }
            };

            // Les bruitages gardés occupent leur place : pas de whoosh par-dessus.
            let kept: Vec<(f64, f64)> = track
                .map(|t| {
                    let clips = t.clips.iter().filter(|c| !generated(c.media_id));
                    clips.map(|c| (c.start, c.end())).collect()
                })
                .unwrap_or_default();

            for time in &times {
                // Le whoosh culmine sur la coupe ; au tout début, il est rogné.
                let start = (time - WHOOSH_LEAD).max(0.0);
                let skipped = start - (time - WHOOSH_LEAD);
                let end = start + media.duration - skipped;
                if kept.iter().any(|(a, b)| *a < end && *b > start) {
                    continue;
                }

                let mut clip = Clip::of_media(media.id, start, skipped, media.duration);
                clip.volume_db = WHOOSH_DB;
                // Rogné, il démarre au milieu du son : un fondu évite le clic.
                if skipped > 0.0 {
                    clip.fade_in = WHOOSH_FADE;
                }

                actions.push(json!({ "type": "insert_clip", "clip": clip,
                                     "track_id": track_id, "start": start }));
            }
        }

        let placed = actions.len() - old.len();
        if actions.is_empty() {
            return Ok(0);
        }
        self.edit_batch(actions, Some("Whooshs de la finition".into()), origin)?;
        Ok(placed)
    }
}

fn sfx_track(project: &Project) -> Option<&Track> {
    project
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Audio && t.name == SFX_TRACK)
}

/// Le whoosh déjà fabriqué pour ce projet, s'il y en a un.
fn is_whoosh(media: &MediaItem) -> bool {
    let name = Sound::Effect {
        effect: Effect::Whoosh,
    }
    .name();
    media
        .path
        .file_stem()
        .is_some_and(|stem| stem.to_string_lossy().starts_with(&name))
}
