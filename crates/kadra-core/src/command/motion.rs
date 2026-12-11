//! Place, images clés et retouche d'un clip.

use uuid::Uuid;

use super::{clip_in, EditCommand, Saved};
use crate::{
    model::{Effects, Keyframe, Project, Property, TrackKind, Transform},
    Error, Result,
};

clip_command!(
    SetTransform {
        clip_id: Uuid,
        transform: Transform
    },
    "Placer un clip",
    |this, saved, project| {
        let track = project.clip(this.clip_id)?.0;
        if track.kind == TrackKind::Audio {
            return Err(Error::invalid("ce clip n'a pas d'image à placer"));
        }

        let track_id = track.id;
        saved.edit(project, &[track_id], |p| {
            clip_in(p, track_id, this.clip_id)?.transform = this.transform;
            Ok(())
        })
    }
);

clip_command!(
    /// Remplace toutes les images clés d'un réglage.
    SetKeyframes { clip_id: Uuid, property: Property, keys: Vec<Keyframe> },
    "Régler les images clés",
    |this, saved, project| {
        let track = project.clip(this.clip_id)?.0;
        let fits = match (track.kind, this.property) {
            (TrackKind::Text, Property::Volume) => false,
            (TrackKind::Audio, property) => property == Property::Volume,
            _ => true,
        };

        if !fits {
            return Err(Error::invalid("ce réglage n'existe pas sur ce clip"));
        }

        let track_id = track.id;
        saved.edit(project, &[track_id], |p| {
            clip_in(p, track_id, this.clip_id)?.set_keys(this.property, this.keys.clone());
            Ok(())
        })
    }
);

clip_command!(
    SetEffects {
        clip_id: Uuid,
        effects: Effects
    },
    "Retoucher l'image",
    |this, saved, project| {
        let track = project.clip(this.clip_id)?.0;
        if track.kind != TrackKind::Video {
            return Err(Error::invalid("ce clip n'a pas d'image à retoucher"));
        }

        let track_id = track.id;
        saved.edit(project, &[track_id], |p| {
            clip_in(p, track_id, this.clip_id)?.effects = this.effects;
            Ok(())
        })
    }
);
