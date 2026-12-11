//! Intentions d'édition, communes à l'UI et au serveur MCP, traduites en commandes.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    command::{
        AddClip, AddText, AddTrack, Batch, CutRanges, EditCommand, MoveClip, MoveTrack,
        ProjectSettings, RemoveClip, RemoveMedia, RemoveTrack, SetAudio, SetFraming, SetProject,
        SetSpeed, SetTrack, SetTransition, SplitClip, TrackSettings, TrimClip, UpdateText,
    },
    model::{
        Animation, Clip, Fit, Framing, Project, TextStyle, Track, TrackKind, TrackRole, Transition,
        TransitionKind,
    },
    styles, Error, Result,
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

    /// Pose une copie d'un clip, tel qu'il était au moment de la copie.
    InsertClip {
        clip: Box<Clip>,
        track_id: Uuid,
        start: f64,
    },

    /// Par défaut : sur la même piste, à la première place libre après l'original.
    DuplicateClip {
        clip_id: Uuid,
        track_id: Option<Uuid>,
        start: Option<f64>,
    },

    RemoveClip {
        clip_id: Uuid,
        #[serde(default)]
        ripple: bool,
    },

    /// Refusé si le média sert encore, sauf avec `remove_clips`.
    RemoveMedia {
        media_id: Uuid,
        #[serde(default)]
        remove_clips: bool,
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

    SetFraming {
        clip_id: Uuid,
        fit: Option<Fit>,
        /// Seul, il fixe aussi `zoom_end` : zoom constant.
        zoom: Option<f64>,
        zoom_end: Option<f64>,
        x: Option<f64>,
        y: Option<f64>,
    },

    /// Sans `kind`, retire la transition.
    SetTransition {
        clip_id: Uuid,
        kind: Option<TransitionKind>,
        duration: Option<f64>,
    },

    SetSpeed {
        clip_id: Uuid,
        speed: f64,
        /// Décale la suite de la piste (par défaut).
        ripple: Option<bool>,
    },

    SetTrack {
        track_id: Uuid,
        muted: Option<bool>,
        locked: Option<bool>,
        name: Option<String>,
        role: Option<TrackRole>,
    },

    AddTrack {
        kind: TrackKind,
        role: Option<TrackRole>,
        name: Option<String>,
        /// 0 : tout en haut, au premier plan.
        index: Option<usize>,
    },

    RemoveTrack {
        track_id: Uuid,
    },

    MoveTrack {
        track_id: Uuid,
        index: usize,
    },

    SetProject {
        name: Option<String>,
        fps: Option<u32>,
        width: Option<u32>,
        height: Option<u32>,
    },

    /// Retire des passages sur toutes les pistes (sauf la musique) et resserre.
    CutRanges {
        ranges: Vec<TimeRange>,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: f64,
    pub end: f64,
}

/// Champs de chaque intention. serde ignore en silence un champ mal orthographié
/// (`flatten` l'impose) : c'est ici qu'on le refuse.
const FIELDS: &[(&str, &[&[&str]])] = &[
    (
        "add_clip",
        &[&["media_id", "track_id", "start", "in_point", "out_point"]],
    ),
    ("insert_clip", &[&["clip", "track_id", "start"]]),
    ("duplicate_clip", &[&["clip_id", "track_id", "start"]]),
    ("remove_clip", &[&["clip_id", "ripple"]]),
    ("remove_media", &[&["media_id", "remove_clips"]]),
    ("move_clip", &[&["clip_id", "track_id", "start"]]),
    (
        "trim_clip",
        &[&["clip_id", "start", "in_point", "out_point"]],
    ),
    ("split_clip", &[&["clip_id", "at"]]),
    (
        "add_text",
        &[&["track_id", "start", "duration"], TEXT_FIELDS],
    ),
    ("update_text", &[&["clip_id"], TEXT_FIELDS]),
    (
        "set_audio",
        &[&["clip_id", "volume_db", "fade_in", "fade_out"]],
    ),
    (
        "set_framing",
        &[&["clip_id", "fit", "zoom", "zoom_end", "x", "y"]],
    ),
    ("set_transition", &[&["clip_id", "kind", "duration"]]),
    ("set_speed", &[&["clip_id", "speed", "ripple"]]),
    (
        "set_track",
        &[&["track_id", "muted", "locked", "name", "role"]],
    ),
    ("add_track", &[&["kind", "role", "name", "index"]]),
    ("remove_track", &[&["track_id"]]),
    ("move_track", &[&["track_id", "index"]]),
    ("set_project", &[&["name", "fps", "width", "height"]]),
    ("cut_ranges", &[&["ranges"]]),
];

const TEXT_FIELDS: &[&str] = &[
    "content",
    "size",
    "color",
    "background",
    "outline",
    "outline_color",
    "x",
    "y",
    "preset",
    "animation",
    "highlight_color",
    "font",
    "shadow",
];

const MAX_BATCH: usize = 200;
/// Durée d'une transition quand on ne la précise pas.
const TRANSITION: f64 = 0.4;

/// Modification partielle d'un style de texte.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TextPatch {
    /// Modèle de style, appliqué avant les autres champs.
    pub preset: Option<String>,
    pub content: Option<String>,
    pub size: Option<f64>,
    pub color: Option<String>,

    /// Chaîne vide pour retirer le fond.
    pub background: Option<String>,
    pub outline: Option<f64>,
    pub outline_color: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub animation: Option<Animation>,
    pub highlight_color: Option<String>,
    pub font: Option<String>,
    pub shadow: Option<f64>,
}

impl TextPatch {
    pub fn apply(mut self, style: TextStyle) -> Result<TextStyle> {
        Ok(match self.preset.take() {
            Some(name) => self.set(styles::preset(&name)?.set(style)),
            None => self.set(style),
        })
    }

    fn set(self, mut style: TextStyle) -> TextStyle {
        if let Some(v) = self.animation {
            style.animation = v;
        }

        if let Some(v) = self.highlight_color {
            style.highlight_color = v;
        }

        if let Some(v) = self.font {
            style.font = v;
        }

        if let Some(v) = self.shadow {
            style.shadow = v;
        }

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

/// Résultat d'un groupe de modifications.
#[derive(Debug, Clone, Serialize)]
pub struct BatchOutcome {
    pub label: String,

    /// Clip créé ou modifié par chaque action.
    pub clip_ids: Vec<Option<Uuid>>,
    pub revision: u64,
}

/// Prépare un groupe d'actions. `"$0"` dans `clip_id` désigne le clip créé par
/// l'action 0.
pub fn build_batch(
    project: &Project,
    actions: Vec<Value>,
    label: Option<String>,
) -> Result<(Batch, Vec<Option<Uuid>>)> {
    if actions.is_empty() || actions.len() > MAX_BATCH {
        return Err(Error::invalid(format!(
            "un groupe contient de 1 à {MAX_BATCH} actions"
        )));
    }

    let label = label
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim().chars().take(60).collect())
        .unwrap_or_else(|| format!("{} modifications", actions.len()));

    let mut scratch = project.clone();
    let mut commands = Vec::new();
    let mut ids: Vec<Option<Uuid>> = Vec::new();

    for (index, mut action) in actions.into_iter().enumerate() {
        let step = resolve_reference(&mut action, &ids).and_then(|()| {
            let (mut command, id) = EditIntent::from_json(action)?.into_command(&scratch)?;
            command.apply(&mut scratch)?;

            Ok((command, id))
        });

        let (command, id) =
            step.map_err(|error| Error::invalid(format!("action {index} : {error}")))?;
        commands.push(command);
        ids.push(id);
    }

    Ok((Batch::new(label, commands), ids))
}

fn resolve_reference(action: &mut Value, ids: &[Option<Uuid>]) -> Result<()> {
    let Some(target) = action.get_mut("clip_id") else {
        return Ok(());
    };

    let Some(index) = target.as_str().and_then(|s| s.strip_prefix('$')) else {
        return Ok(());
    };

    let id = index
        .parse::<usize>()
        .ok()
        .and_then(|i| ids.get(i).copied().flatten())
        .ok_or_else(|| Error::invalid(format!("${index} ne désigne aucun clip")))?;

    *target = Value::String(id.to_string());
    Ok(())
}

impl EditIntent {
    /// Comme `Deserialize`, mais refuse les champs inconnus.
    pub fn from_json(value: Value) -> Result<Self> {
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let Some((_, fields)) = FIELDS.iter().find(|(name, _)| *name == kind) else {
            let known: Vec<&str> = FIELDS.iter().map(|(name, _)| *name).collect();
            return Err(Error::invalid(format!(
                "type d'action inconnu : « {kind} » (possibles : {})",
                known.join(", ")
            )));
        };

        let unknown = value.as_object().and_then(|object| {
            object
                .keys()
                .find(|key| *key != "type" && !fields.iter().any(|f| f.contains(&key.as_str())))
        });

        if let Some(key) = unknown {
            return Err(Error::invalid(format!("champ inconnu pour {kind} : {key}")));
        }

        serde_json::from_value(value).map_err(|error| Error::invalid(format!("{error}")))
    }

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

                let mut clip = Clip::of_media(
                    media_id,
                    start.unwrap_or_else(|| track.end()),
                    in_point.unwrap_or(0.0),
                    out_point.unwrap_or(media.duration),
                );

                if track.role == TrackRole::Music {
                    // Une musique à plein volume couvre la voix.
                    clip.volume_db = -12.0;
                }

                let id = clip.id;
                (Box::new(AddClip::new(track.id, clip)), Some(id))
            }

            Self::InsertClip {
                clip,
                track_id,
                start,
            } => place_copy(*clip, project.track(track_id)?.id, start),

            Self::DuplicateClip {
                clip_id,
                track_id,
                start,
            } => {
                let (origin, clip) = project.clip(clip_id)?;
                let track = match track_id {
                    Some(id) => project.track(id)?,
                    None => origin,
                };

                let start = start.unwrap_or_else(|| track.free_after(clip.end(), clip.duration()));
                place_copy(clip.clone(), track.id, start)
            }

            Self::RemoveMedia {
                media_id,
                remove_clips,
            } => {
                let media = project.media(media_id)?;
                let uses = project.uses_of(media_id);
                if uses > 0 && !remove_clips {
                    return Err(Error::invalid(format!(
                        "« {} » sert encore dans {uses} clip(s)",
                        media.file_name()
                    )));
                }

                (Box::new(RemoveMedia::new(media_id)), None)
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

                let clip = Clip::text(start, duration, style.apply(TextStyle::default())?);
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
                    Box::new(UpdateText::new(clip_id, style.apply(current)?)),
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

            Self::SetFraming {
                clip_id,
                fit,
                zoom,
                zoom_end,
                x,
                y,
            } => {
                let old = project.clip(clip_id)?.1.framing;
                let framing = Framing {
                    fit: fit.unwrap_or(old.fit),
                    zoom: zoom.unwrap_or(old.zoom),
                    zoom_end: zoom_end.or(zoom).unwrap_or(old.zoom_end),
                    x: x.unwrap_or(old.x),
                    y: y.unwrap_or(old.y),
                };

                (Box::new(SetFraming::new(clip_id, framing)), Some(clip_id))
            }

            Self::SetTransition {
                clip_id,
                kind,
                duration,
            } => {
                let (clip, old) = {
                    let clip = project.clip(clip_id)?.1;
                    (clip, clip.transition.map(|t| t.duration))
                };

                let transition = kind.map(|kind| Transition {
                    kind,
                    duration: duration
                        .or(old)
                        .unwrap_or_else(|| TRANSITION.min(clip.duration())),
                });

                (
                    Box::new(SetTransition::new(clip_id, transition)),
                    Some(clip_id),
                )
            }

            Self::SetSpeed {
                clip_id,
                speed,
                ripple,
            } => {
                let command = SetSpeed::new(clip_id, speed, ripple.unwrap_or(true));
                (Box::new(command), Some(clip_id))
            }

            Self::SetTrack {
                track_id,
                muted,
                locked,
                name,
                role,
            } => {
                let mut settings = TrackSettings::of(project.track(track_id)?);
                settings.muted = muted.unwrap_or(settings.muted);
                settings.locked = locked.unwrap_or(settings.locked);
                settings.role = role.unwrap_or(settings.role);
                if let Some(name) = name {
                    settings.name = name.trim().into();
                }

                (Box::new(SetTrack::new(track_id, settings)), None)
            }

            Self::AddTrack {
                kind,
                role,
                name,
                index,
            } => {
                let role = role.unwrap_or_default();
                let name = name.unwrap_or_else(|| track_name(project, kind, role));
                let index = index.unwrap_or_else(|| default_index(project, kind));
                let track = Track::new(kind, role, name.trim());

                (Box::new(AddTrack::new(track, index)), None)
            }

            Self::RemoveTrack { track_id } => {
                project.track(track_id)?;
                (Box::new(RemoveTrack::new(track_id)), None)
            }

            Self::MoveTrack { track_id, index } => {
                project.track(track_id)?;
                (Box::new(MoveTrack::new(track_id, index)), None)
            }

            Self::SetProject {
                name,
                fps,
                width,
                height,
            } => {
                let mut settings = ProjectSettings::of(project);
                settings.fps = fps.unwrap_or(settings.fps);
                settings.width = width.unwrap_or(settings.width);
                settings.height = height.unwrap_or(settings.height);
                if let Some(name) = name {
                    settings.name = name.trim().into();
                }

                (Box::new(SetProject::new(settings)), None)
            }

            Self::CutRanges { ranges } => {
                let ranges = ranges.iter().map(|r| (r.start, r.end)).collect();
                (Box::new(CutRanges::new(ranges)), None)
            }
        })
    }
}

fn place_copy(mut clip: Clip, track_id: Uuid, start: f64) -> (Box<dyn EditCommand>, Option<Uuid>) {
    clip.id = Uuid::new_v4();
    clip.start = start;
    let id = clip.id;

    (Box::new(AddClip::new(track_id, clip)), Some(id))
}

/// La voix pour un son, la piste principale pour une vidéo ou un texte.
fn default_track(project: &Project, kind: TrackKind) -> Result<&Track> {
    let role = match kind {
        TrackKind::Audio => TrackRole::Voice,
        _ => TrackRole::Main,
    };

    let of_kind = || project.tracks.iter().filter(|t| t.kind == kind);

    // Parmi plusieurs pistes vidéo, la plus basse porte les images principales.
    let preferred = match kind {
        TrackKind::Video => of_kind().rfind(|t| t.role == role),
        _ => of_kind().find(|t| t.role == role),
    };

    preferred
        .or_else(|| of_kind().next())
        .ok_or_else(|| Error::invalid("aucune piste ne convient à ce clip"))
}

/// « Vidéo 2 », pour une deuxième piste vidéo.
fn track_name(project: &Project, kind: TrackKind, role: TrackRole) -> String {
    let base = match (kind, role) {
        (TrackKind::Text, _) => "Texte",
        (TrackKind::Video, _) => "Vidéo",
        (TrackKind::Audio, TrackRole::Voice) => "Voix",
        (TrackKind::Audio, TrackRole::Music) => "Musique",
        (TrackKind::Audio, _) => "Bruitages",
    };

    let taken = |name: &str| project.tracks.iter().any(|t| t.name == name);
    let mut names = std::iter::once(base.to_owned()).chain((2..).map(|n| format!("{base} {n}")));

    names.find(|name| !taken(name)).unwrap_or_default()
}

/// Une image passe devant celles qui existent, un son se range à la fin.
fn default_index(project: &Project, kind: TrackKind) -> usize {
    match kind {
        TrackKind::Text => 0,
        TrackKind::Audio => project.tracks.len(),
        TrackKind::Video => project
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Video)
            .unwrap_or(project.tracks.len()),
    }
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
    fn from_json_refuses_unknown_types_and_fields() {
        use serde_json::json;
        let id = Uuid::new_v4();
        let ok = json!({"type": "update_text", "clip_id": id, "color": "#FF0000"});
        assert!(EditIntent::from_json(ok).is_ok());
        for bad in [
            json!({"type": "update_text", "clip_id": id, "colour": "#FF0000"}),
            json!({"type": "explode"}),
            json!({"clip_id": id}),
            json!([1]),
        ] {
            assert!(EditIntent::from_json(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn batch_references_clips_created_by_earlier_actions() {
        use serde_json::json;
        let mut p = sample();
        let before = p.clone();
        let clip = p.tracks[1].clips[0].id;
        let actions = vec![
            json!({"type": "split_clip", "clip_id": clip, "at": 2.0}),
            json!({"type": "remove_clip", "clip_id": "$0", "ripple": true}),
            json!({"type": "set_track", "track_id": p.tracks[3].id, "muted": true}),
        ];

        let (batch, ids) = build_batch(&p, actions, None).unwrap();
        assert!(ids[0].is_some() && ids[1].is_none());
        let mut history = History::default();
        let label = history
            .execute(&mut p, Box::new(batch), Origin::Mcp)
            .unwrap();

        assert_eq!(label, "3 modifications");
        assert_eq!(p.tracks[1].clips.len(), 2);
        assert_eq!(p.tracks[1].clips[1].start, 2.0);
        assert!(p.tracks[3].muted);
        history.undo(&mut p).unwrap();
        assert_eq!(p, before);

        let bad = vec![json!({"type": "remove_clip", "clip_id": "$4"})];
        let error = build_batch(&p, bad, None).err().unwrap().to_string();
        assert!(error.starts_with("action 0"), "{error}");
        assert!(build_batch(&p, vec![], None).is_err());
    }

    #[test]
    fn zoom_alone_is_constant() {
        use serde_json::json;
        let mut p = sample();
        let id = p.tracks[1].clips[0].id;

        let mut zooms = |patch: serde_json::Value| {
            let mut intent = json!({"type": "set_framing", "clip_id": id});
            let object = intent.as_object_mut().unwrap();
            object.extend(patch.as_object().unwrap().clone());
            run(&mut p, intent).unwrap();
            let f = p.clip(id).unwrap().1.framing;

            (f.zoom, f.zoom_end)
        };

        assert_eq!(zooms(json!({"zoom": 2.0})), (2.0, 2.0));
        assert_eq!(zooms(json!({"zoom_end": 1.0})), (2.0, 1.0));
        assert_eq!(zooms(json!({"fit": "blur"})), (2.0, 1.0));
        assert_eq!(zooms(json!({"zoom": 1.5})), (1.5, 1.5));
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
