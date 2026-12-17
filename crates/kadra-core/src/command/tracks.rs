//! Commandes sur les pistes.

use super::*;

/// Ce qu'on règle sur une piste.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSettings {
    pub name: String,
    pub role: TrackRole,
    pub muted: bool,
    pub locked: bool,
    pub hidden: bool,
    pub duck_db: Option<f64>,
}

impl TrackSettings {
    pub fn of(track: &Track) -> Self {
        Self {
            name: track.name.clone(),
            role: track.role,
            muted: track.muted,
            locked: track.locked,
            hidden: track.hidden,
            duck_db: track.duck_db,
        }
    }

    fn set(&self, track: &mut Track) {
        track.name.clone_from(&self.name);
        track.role = self.role;
        track.muted = self.muted;
        track.locked = self.locked;
        track.hidden = self.hidden;
        track.duck_db = self.duck_db;
    }
}

pub struct SetTrack {
    track_id: Uuid,
    settings: TrackSettings,
    before: Option<TrackSettings>,
}

impl SetTrack {
    pub fn new(track_id: Uuid, settings: TrackSettings) -> Self {
        Self {
            track_id,
            settings,
            before: None,
        }
    }
}

impl EditCommand for SetTrack {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        let track = project.track_mut(self.track_id)?;
        self.before = Some(TrackSettings::of(track));
        self.settings.set(track);

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        let track = project.track_mut(self.track_id)?;
        if let Some(before) = &self.before {
            before.set(track);
        }

        Ok(())
    }

    fn label(&self) -> String {
        "Régler une piste".into()
    }
}

pub struct AddTrack {
    track: Track,
    index: usize,
}

impl AddTrack {
    /// `index` : place de la piste, 0 étant au premier plan.
    pub fn new(track: Track, index: usize) -> Self {
        Self { track, index }
    }
}

impl EditCommand for AddTrack {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        if project.tracks.len() >= MAX_TRACKS {
            return Err(Error::invalid(format!(
                "un projet a au plus {MAX_TRACKS} pistes"
            )));
        }

        let index = self.index.min(project.tracks.len());
        project.tracks.insert(index, self.track.clone());

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        project.tracks.retain(|t| t.id != self.track.id);
        Ok(())
    }

    fn label(&self) -> String {
        "Ajouter une piste".into()
    }
}

/// Supprime une piste et ses clips.
pub struct RemoveTrack {
    track_id: Uuid,
    removed: Option<(usize, Track)>,
}

impl RemoveTrack {
    pub fn new(track_id: Uuid) -> Self {
        Self {
            track_id,
            removed: None,
        }
    }
}

impl EditCommand for RemoveTrack {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        project.editable_track(self.track_id)?;
        let index = project.track_index(self.track_id)?;
        self.removed = Some((index, project.tracks.remove(index)));

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        if let Some((index, track)) = self.removed.take() {
            project
                .tracks
                .insert(index.min(project.tracks.len()), track);
        }

        Ok(())
    }

    fn label(&self) -> String {
        "Supprimer une piste".into()
    }
}

/// Change une piste de place : celles du haut passent devant les autres.
pub struct MoveTrack {
    track_id: Uuid,
    index: usize,
    before: usize,
}

impl MoveTrack {
    pub fn new(track_id: Uuid, index: usize) -> Self {
        Self {
            track_id,
            index,
            before: 0,
        }
    }

    fn place(&self, project: &mut Project, index: usize) -> Result<()> {
        let from = project.track_index(self.track_id)?;
        let track = project.tracks.remove(from);
        project
            .tracks
            .insert(index.min(project.tracks.len()), track);

        Ok(())
    }
}

impl EditCommand for MoveTrack {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        self.before = project.track_index(self.track_id)?;
        self.place(project, self.index)
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        self.place(project, self.before)
    }

    fn label(&self) -> String {
        "Déplacer une piste".into()
    }
}
