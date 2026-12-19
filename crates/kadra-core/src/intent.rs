//! Intentions d'édition, communes à l'UI et au serveur MCP, traduites en commandes.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    command::{
        AddClip, AddText, AddTrack, Batch, CutRanges, EditCommand, MoveClip, MoveTrack,
        ProjectSettings, RemoveClip, RemoveMedia, RemoveTrack, ReplaceRange, SetAudio, SetEffects,
        SetFraming, SetKeyframes, SetMarkers, SetProject, SetPublish, SetScript, SetSpeed,
        SetTrack, SetTransform, SetTransition, SplitClip, SwapMedia, TrackSettings, TrimClip,
        UpdateText,
    },
    model::{
        hex_color, Animation, AudioFade, Clip, Easing, Finish, Fit, Framing, Keyframe, Marker,
        MediaItem, Project, Property, Publish, TextStyle, Track, TrackKind, TrackRole, Transition,
        TransitionKind, MIN_CLIP_DURATION, SPEED_RANGE,
    },
    styles,
    touched::Touched,
    Error, Result,
};

/// Finition demandée : `false` l'enlève, `true` met celle d'office, un objet donne ses réglages.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum FinishSetting {
    On(bool),
    Look(Finish),
}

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

    /// Change la source d'un clip, qui garde sa place et ses réglages.
    ReplaceMedia {
        clip_id: Uuid,
        media_id: Uuid,
        /// Par défaut : le début du fichier.
        in_point: Option<f64>,
    },

    /// Remplace un passage d'une piste vidéo par un autre média.
    ReplaceRange {
        start: f64,
        end: f64,
        media_id: Uuid,
        in_point: Option<f64>,
        #[serde(default)]
        fit: RangeFit,
        /// Par défaut : la piste vidéo principale.
        track_id: Option<Uuid>,
        /// Finir la musique avec le montage. Par défaut : si elle finissait avec lui.
        trim_music: Option<bool>,
    },

    /// Sans nom : « Scène 3 ».
    AddMarker {
        time: f64,
        name: Option<String>,
        end: Option<f64>,
        reason: Option<String>,
        accepts: Option<Vec<crate::review::IssueCode>>,
    },

    UpdateMarker {
        marker_id: Uuid,
        time: Option<f64>,
        name: Option<String>,
        end: Option<f64>,
        reason: Option<String>,
        accepts: Option<Vec<crate::review::IssueCode>>,
    },

    RemoveMarker {
        marker_id: Uuid,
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
        audio_fade_in: Option<AudioFade>,
        audio_fade_out: Option<AudioFade>,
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

    SetTransform {
        clip_id: Uuid,
        x: Option<f64>,
        y: Option<f64>,
        scale: Option<f64>,
        rotation: Option<f64>,
        opacity: Option<f64>,
    },

    /// Remplace les images clés d'un réglage ; aucune pour les retirer.
    SetKeyframes {
        clip_id: Uuid,
        property: Property,
        keyframes: Vec<KeyframeSpec>,
    },

    SetEffects {
        clip_id: Uuid,
        brightness: Option<f64>,
        contrast: Option<f64>,
        saturation: Option<f64>,
        warmth: Option<f64>,
        blur: Option<f64>,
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
        hidden: Option<bool>,
        name: Option<String>,
        role: Option<TrackRole>,
        duck_db: Option<f64>,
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
        duck_release_ms: Option<u32>,
        width: Option<u32>,
        height: Option<u32>,
        #[serde(default)]
        finish: Option<FinishSetting>,
    },

    SetScript {
        script: String,
    },

    /// Les champs absents ne changent pas.
    SetPublish {
        #[serde(skip_serializing_if = "Option::is_none")]
        destination: Option<String>,
        title: Option<String>,
        description: Option<String>,
        hashtags: Option<Vec<String>>,
        link: Option<String>,
    },

    /// Retire des passages sur toutes les pistes (sauf la musique) et resserre.
    CutRanges {
        ranges: Vec<TimeRange>,
    },
}

/// Que faire quand le nouveau média n'a pas la durée du passage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RangeFit {
    /// Changer sa vitesse pour qu'il remplisse le passage.
    Stretch,

    /// N'en garder que le début.
    #[default]
    Trim,

    /// Le garder entier et décaler la suite de toutes les pistes.
    Ripple,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyframeSpec {
    /// Depuis le début du clip.
    pub time: f64,
    pub value: f64,
    #[serde(default)]
    pub easing: Easing,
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
    ("replace_media", &[&["clip_id", "media_id", "in_point"]]),
    (
        "replace_range",
        &[&[
            "start",
            "end",
            "media_id",
            "in_point",
            "fit",
            "track_id",
            "trim_music",
        ]],
    ),
    (
        "add_marker",
        &[&["time", "name", "end", "reason", "accepts"]],
    ),
    (
        "update_marker",
        &[&["marker_id", "time", "name", "end", "reason", "accepts"]],
    ),
    ("remove_marker", &[&["marker_id"]]),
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
        &[&[
            "clip_id",
            "volume_db",
            "fade_in",
            "fade_out",
            "audio_fade_in",
            "audio_fade_out",
        ]],
    ),
    (
        "set_framing",
        &[&["clip_id", "fit", "zoom", "zoom_end", "x", "y"]],
    ),
    (
        "set_transform",
        &[&["clip_id", "x", "y", "scale", "rotation", "opacity"]],
    ),
    ("set_keyframes", &[&["clip_id", "property", "keyframes"]]),
    (
        "set_effects",
        &[&[
            "clip_id",
            "brightness",
            "contrast",
            "saturation",
            "warmth",
            "blur",
        ]],
    ),
    ("set_transition", &[&["clip_id", "kind", "duration"]]),
    ("set_speed", &[&["clip_id", "speed", "ripple"]]),
    (
        "set_track",
        &[&[
            "track_id", "muted", "locked", "hidden", "name", "role", "duck_db",
        ]],
    ),
    ("add_track", &[&["kind", "role", "name", "index"]]),
    ("remove_track", &[&["track_id"]]),
    ("move_track", &[&["track_id", "index"]]),
    (
        "set_project",
        &[&[
            "name",
            "fps",
            "duck_release_ms",
            "width",
            "height",
            "finish",
        ]],
    ),
    ("set_script", &[&["script"]]),
    (
        "set_publish",
        &[&["title", "description", "hashtags", "link", "destination"]],
    ),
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
    /// Toute l'allure d'un style, position comprise, sans son texte.
    pub fn look(style: TextStyle) -> Self {
        Self {
            preset: None,
            content: None,
            size: Some(style.size),
            color: Some(style.color),
            background: Some(style.background.unwrap_or_default()),
            outline: Some(style.outline),
            outline_color: Some(style.outline_color),
            x: Some(style.x),
            y: Some(style.y),
            animation: Some(style.animation),
            highlight_color: Some(style.highlight_color),
            font: Some(style.font),
            shadow: Some(style.shadow),
        }
    }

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
            style.highlight_color = hex_color(v);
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
            style.color = hex_color(v);
        }

        if let Some(v) = self.background {
            style.background = (!v.is_empty()).then(|| hex_color(v));
        }

        if let Some(v) = self.outline {
            style.outline = v;
        }

        if let Some(v) = self.outline_color {
            style.outline_color = hex_color(v);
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

    /// Piste créée.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_id: Option<Uuid>,

    /// Repère créé.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_id: Option<Uuid>,

    /// Ce qu'un passage remplacé a changé autour de lui.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub touched: Option<Touched>,
    pub revision: u64,
}

/// Résultat d'un groupe de modifications.
#[derive(Debug, Clone, Serialize)]
pub struct BatchOutcome {
    pub label: String,

    /// Clip créé ou modifié par chaque action.
    pub clip_ids: Vec<Option<Uuid>>,

    /// Pistes créées, dans l'ordre de la timeline.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub track_ids: Vec<Uuid>,
    pub revision: u64,
}

/// Prépare un groupe d'actions. `"$0"` désigne ce qu'a créé l'action 0 : son clip dans
/// `clip_id`, sa piste dans `track_id`.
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
    let mut tracks: Vec<Option<Uuid>> = Vec::new();

    // Première action depuis laquelle le montage n'est plus valide.
    let mut broken: Option<usize> = None;

    for (index, mut action) in actions.into_iter().enumerate() {
        let known: Vec<Uuid> = scratch.tracks.iter().map(|t| t.id).collect();

        let step = resolve_reference(&mut action, "clip_id", &ids)
            .and_then(|()| resolve_reference(&mut action, "track_id", &tracks))
            .and_then(|()| {
                let (mut command, id) = EditIntent::from_json(action)?.into_command(&scratch)?;
                command.apply(&mut scratch)?;

                Ok((command, id))
            });

        let (command, id) = step.map_err(|error| at_action(index, &error))?;
        commands.push(command);
        ids.push(id);

        let mut created = scratch.tracks.iter().map(|t| t.id);
        tracks.push(created.find(|id| !known.contains(id)));

        // Un état intermédiaire peut être invalide, pas le dernier.
        if scratch.validate().is_err() {
            broken.get_or_insert(index);
        } else {
            broken = None;
        }
    }

    if let Some(index) = broken {
        scratch
            .validate()
            .map_err(|error| at_action(index, &error))?;
    }

    // Une commande garde l'état qu'elle a vu au moment d'agir, et certaines échangent
    // leur valeur avec le projet. Les défaire sur le brouillon les remet dans leur état
    // de départ : le vrai projet reçoit alors les nouvelles valeurs, pas les anciennes.
    for (index, command) in commands.iter_mut().enumerate().rev() {
        command
            .undo(&mut scratch)
            .map_err(|error| at_action(index, &error))?;
    }

    Ok((Batch::new(label, commands), ids))
}

fn at_action(index: usize, error: &Error) -> Error {
    Error::invalid(format!("action {index} : {error}"))
}

fn resolve_reference(action: &mut Value, field: &str, ids: &[Option<Uuid>]) -> Result<()> {
    let Some(target) = action.get_mut(field) else {
        return Ok(());
    };

    let Some(index) = target.as_str().and_then(|s| s.strip_prefix('$')) else {
        return Ok(());
    };

    let id = index
        .parse::<usize>()
        .ok()
        .and_then(|i| ids.get(i).copied().flatten())
        .ok_or_else(|| {
            let kind = if field == "track_id" { "piste" } else { "clip" };
            Error::invalid(format!("${index} ne crée pas de {kind}"))
        })?;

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
            let known: Vec<&str> = fields.iter().flat_map(|f| f.iter().copied()).collect();
            return Err(Error::invalid(format!(
                "champ inconnu pour {kind} : {key} (possibles : {})",
                known.join(", ")
            )));
        }

        serde_json::from_value(value).map_err(|error| Error::invalid(format!("{error}")))
    }

    /// Construit la commande et indique le clip créé ou modifié.
    pub fn into_command(self, project: &Project) -> Result<(Box<dyn EditCommand>, Option<Uuid>)> {
        let target = match &self {
            Self::ReplaceMedia { clip_id, .. }
            | Self::MoveClip { clip_id, .. }
            | Self::TrimClip { clip_id, .. }
            | Self::SplitClip { clip_id, .. }
            | Self::UpdateText { clip_id, .. }
            | Self::SetAudio { clip_id, .. }
            | Self::SetFraming { clip_id, .. }
            | Self::SetTransform { clip_id, .. }
            | Self::SetKeyframes { clip_id, .. }
            | Self::SetEffects { clip_id, .. }
            | Self::SetTransition { clip_id, .. }
            | Self::SetSpeed { clip_id, .. } => Some(*clip_id),
            _ => None,
        };
        let (command, id) = self.build_command(project)?;
        if let Some(target) = target {
            if let Some(generator) = project.clip(target)?.1.generated_by {
                // Détacher avant la coupe pour protéger aussi la moitié droite.
                let label = command.label();
                let commands: Vec<Box<dyn EditCommand>> =
                    vec![Box::new(Detach(target, generator)), command];
                return Ok((Box::new(Batch::new(label, commands)), id));
            }
        }
        Ok((command, id))
    }

    fn build_command(self, project: &Project) -> Result<(Box<dyn EditCommand>, Option<Uuid>)> {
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

                if media.transparent {
                    clip.framing.fit = Fit::Overlay;
                }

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

            Self::ReplaceMedia {
                clip_id,
                media_id,
                in_point,
            } => {
                let clip = project.clip(clip_id)?.1;
                if clip.text.is_some() {
                    return Err(Error::invalid("un texte n'a pas de média à remplacer"));
                }

                let media = project.media(media_id)?;
                let (from, available) = source_part(media, in_point)?;
                let length = match media.still {
                    true => clip.source_duration(),
                    false => clip.source_duration().min(available),
                };

                let command = SwapMedia::new(clip_id, media_id, from, from + length);
                (Box::new(command), Some(clip_id))
            }

            Self::ReplaceRange {
                start,
                end,
                media_id,
                in_point,
                fit,
                track_id,
                trim_music,
            } => {
                let track = match track_id {
                    Some(id) => project.track(id)?,
                    None => default_track(project, TrackKind::Video)?,
                };

                let media = project.media(media_id)?;
                let clip = fitted(media, in_point, (start, end), fit)?;
                let id = clip.id;

                (
                    Box::new(ReplaceRange::new(track.id, (start, end), clip, trim_music)),
                    Some(id),
                )
            }

            Self::AddMarker {
                time,
                name,
                end,
                reason,
                accepts,
            } => {
                let mut markers = project.markers.clone();
                let name = name.unwrap_or_else(|| format!("Scène {}", markers.len() + 1));
                markers.push(Marker {
                    end,
                    reason,
                    accepts: accepts.unwrap_or_default(),
                    id: Uuid::new_v4(),
                    time,
                    name: name.trim().into(),
                });

                (
                    Box::new(SetMarkers::new(markers, "Ajouter un repère")),
                    None,
                )
            }

            Self::UpdateMarker {
                end,
                reason,
                accepts,
                marker_id,
                time,
                name,
            } => {
                let mut markers = project.markers.clone();
                let marker = markers
                    .iter_mut()
                    .find(|m| m.id == marker_id)
                    .ok_or(Error::MarkerNotFound(marker_id))?;

                marker.time = time.unwrap_or(marker.time);
                marker.end = end.or(marker.end);
                marker.reason = reason.or_else(|| marker.reason.take());
                if let Some(codes) = accepts {
                    marker.accepts = codes;
                }
                if let Some(name) = name {
                    marker.name = name.trim().into();
                }

                (
                    Box::new(SetMarkers::new(markers, "Changer un repère")),
                    None,
                )
            }

            Self::RemoveMarker { marker_id } => {
                let mut markers = project.markers.clone();
                let before = markers.len();
                markers.retain(|m| m.id != marker_id);
                if markers.len() == before {
                    return Err(Error::MarkerNotFound(marker_id));
                }

                (
                    Box::new(SetMarkers::new(markers, "Supprimer un repère")),
                    None,
                )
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

            Self::UpdateText { clip_id, mut style } => {
                let clip = project.clip(clip_id)?.1;
                let mut text = clip
                    .text
                    .clone()
                    .ok_or_else(|| Error::invalid("ce clip n'est pas un texte"))?;

                if let Some(content) = style.content.take() {
                    text.set_content(content.replace("\r\n", "\n"), clip.duration());
                }

                (
                    Box::new(UpdateText::new(clip_id, style.apply(text)?)),
                    Some(clip_id),
                )
            }

            Self::SetAudio {
                clip_id,
                volume_db,
                fade_in,
                fade_out,
                audio_fade_in,
                audio_fade_out,
            } => {
                let clip = project.clip(clip_id)?.1;
                let command = SetAudio::new(
                    clip_id,
                    volume_db.unwrap_or(clip.volume_db),
                    fade_in.unwrap_or(clip.fade_in),
                    fade_out.unwrap_or(clip.fade_out),
                    [audio_fade_in, audio_fade_out],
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

            Self::SetTransform {
                clip_id,
                x,
                y,
                scale,
                rotation,
                opacity,
            } => {
                let mut transform = project.clip(clip_id)?.1.transform;
                transform.x = x.unwrap_or(transform.x);
                transform.y = y.unwrap_or(transform.y);
                transform.scale = scale.unwrap_or(transform.scale);
                transform.rotation = rotation.unwrap_or(transform.rotation);
                transform.opacity = opacity.unwrap_or(transform.opacity);

                (
                    Box::new(SetTransform::new(clip_id, transform)),
                    Some(clip_id),
                )
            }

            Self::SetKeyframes {
                clip_id,
                property,
                keyframes,
            } => {
                for key in &keyframes {
                    if let Easing::Bezier(points) = key.easing {
                        crate::easing::check_bezier(points)?;
                    }
                }

                let keys = keyframes
                    .iter()
                    .map(|k| Keyframe {
                        property,
                        time: k.time,
                        value: k.value,
                        easing: k.easing,
                    })
                    .collect();

                (
                    Box::new(SetKeyframes::new(clip_id, property, keys)),
                    Some(clip_id),
                )
            }

            Self::SetEffects {
                clip_id,
                brightness,
                contrast,
                saturation,
                warmth,
                blur,
            } => {
                let mut effects = project.clip(clip_id)?.1.effects;
                effects.brightness = brightness.unwrap_or(effects.brightness);
                effects.contrast = contrast.unwrap_or(effects.contrast);
                effects.saturation = saturation.unwrap_or(effects.saturation);
                effects.warmth = warmth.unwrap_or(effects.warmth);
                effects.blur = blur.unwrap_or(effects.blur);

                (Box::new(SetEffects::new(clip_id, effects)), Some(clip_id))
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
                hidden,
                name,
                role,
                duck_db,
            } => {
                let track = project.track(track_id)?;
                if hidden == Some(true) && track.kind != TrackKind::Video {
                    return Err(Error::invalid(
                        "seule une piste vidéo se masque avec hidden ; une piste de texte se masque avec muted",
                    ));
                }

                let mut settings = TrackSettings::of(track);
                settings.muted = muted.unwrap_or(settings.muted);
                settings.locked = locked.unwrap_or(settings.locked);
                settings.hidden = hidden.unwrap_or(settings.hidden);
                settings.role = role.unwrap_or(settings.role);
                settings.duck_db = duck_db.or(settings.duck_db);
                if duck_db.is_some() && settings.role != TrackRole::Music {
                    return Err(Error::invalid(
                        "seule une piste musique baisse sous la voix",
                    ));
                }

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
                duck_release_ms,
                width,
                height,
                finish,
            } => {
                let mut settings = ProjectSettings::of(project);
                settings.fps = fps.unwrap_or(settings.fps);
                settings.duck_release_ms = duck_release_ms.or(settings.duck_release_ms);
                settings.width = width.unwrap_or(settings.width);
                settings.height = height.unwrap_or(settings.height);
                if let Some(name) = name {
                    settings.name = name.trim().into();
                }
                match finish {
                    Some(FinishSetting::On(false)) => settings.finish = None,
                    Some(FinishSetting::On(true)) => {
                        settings.finish.get_or_insert_with(Finish::default);
                    }
                    Some(FinishSetting::Look(look)) => settings.finish = Some(look),
                    None => {}
                }

                (Box::new(SetProject::new(settings)), None)
            }

            Self::SetScript { script } => (Box::new(SetScript::new(script)), None),

            Self::SetPublish {
                destination,
                title,
                description,
                hashtags,
                link,
            } => {
                let current = project.publish.clone();
                let publish = Publish {
                    destination: destination.or(current.destination),
                    title: title.unwrap_or(current.title),
                    description: description.unwrap_or(current.description),
                    hashtags: hashtags.unwrap_or(current.hashtags),
                    link: link.unwrap_or(current.link),
                };

                (Box::new(SetPublish::new(publish.normalized())), None)
            }

            Self::CutRanges { ranges } => {
                let ranges = ranges.iter().map(|r| (r.start, r.end)).collect();
                (Box::new(CutRanges::new(ranges)), None)
            }
        })
    }
}

/// Début choisi dans un média, et ce qu'il en reste à partir de là.
fn source_part(media: &MediaItem, in_point: Option<f64>) -> Result<(f64, f64)> {
    let from = if media.still {
        0.0
    } else {
        in_point.unwrap_or(0.0)
    };

    let available = media.duration - from;
    if !from.is_finite() || from < 0.0 || available < MIN_CLIP_DURATION {
        return Err(Error::invalid(format!(
            "in_point sort de « {} », qui dure {:.2} s",
            media.file_name(),
            media.duration
        )));
    }

    Ok((from, available))
}

/// Clip de ce média pour le passage `start..end`.
fn fitted(
    media: &MediaItem,
    in_point: Option<f64>,
    (start, end): (f64, f64),
    fit: RangeFit,
) -> Result<Clip> {
    let wanted = end - start;
    if !start.is_finite() || !end.is_finite() || start < 0.0 || wanted < MIN_CLIP_DURATION {
        return Err(Error::invalid(format!(
            "passage invalide : de {start:.2} à {end:.2} s"
        )));
    }

    let (from, available) = source_part(media, in_point)?;
    let mut clip = Clip::of_media(media.id, start, from, from + available);

    if media.still {
        // Une image dure ce qu'on veut.
        clip.out_point = wanted;
        return Ok(clip);
    }

    match fit {
        RangeFit::Ripple => {}

        RangeFit::Stretch => {
            clip.speed = available / wanted;
            if !SPEED_RANGE.contains(&clip.speed) {
                return Err(Error::invalid(format!(
                    "étirer {available:.2} s sur {wanted:.2} s sort des vitesses possibles \
                     (0,25 à 4)"
                )));
            }
        }

        RangeFit::Trim => {
            if available < wanted - 0.1 {
                return Err(Error::invalid(format!(
                    "« {} » n'a que {available:.2} s pour un passage de {wanted:.2} s : \
                     choisis stretch ou ripple",
                    media.file_name()
                )));
            }

            // Un manque de quelques images se comble en ralentissant à peine.
            if available < wanted {
                clip.speed = available / wanted;
            } else {
                clip.out_point = from + wanted;
            }
        }
    }

    Ok(clip)
}

struct Detach(Uuid, crate::model::Generator);

impl Detach {
    fn clip<'a>(&self, project: &'a mut Project) -> Result<&'a mut Clip> {
        project
            .tracks
            .iter_mut()
            .flat_map(|t| &mut t.clips)
            .find(|c| c.id == self.0)
            .ok_or_else(|| Error::invalid("clip introuvable"))
    }
}

impl EditCommand for Detach {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        self.clip(project)?.generated_by = None;
        Ok(())
    }
    fn undo(&mut self, project: &mut Project) -> Result<()> {
        self.clip(project)?.generated_by = Some(self.1);
        Ok(())
    }
    fn label(&self) -> String {
        "Retouche manuelle".into()
    }
}

fn place_copy(mut clip: Clip, track_id: Uuid, start: f64) -> (Box<dyn EditCommand>, Option<Uuid>) {
    clip.generated_by = None;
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
mod tests;
