//! Commandes sur le projet et ses médias.

use super::*;
use crate::model::{Finish, Publish};

pub struct ImportMedia {
    item: MediaItem,
}

impl ImportMedia {
    pub fn new(item: MediaItem) -> Self {
        Self { item }
    }
}

impl EditCommand for ImportMedia {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        if project.media.iter().any(|m| m.path == self.item.path) {
            return Err(Error::invalid(format!(
                "« {} » est déjà importé",
                self.item.file_name()
            )));
        }

        project.media.push(self.item.clone());
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        let index = project.media_index(self.item.id)?;
        // Garde le proxy calculé entre-temps pour un éventuel rétablissement.
        self.item = project.media.remove(index);

        Ok(())
    }

    fn label(&self) -> String {
        format!("Importer {}", self.item.file_name())
    }
}

/// Retire un média du projet, avec les clips qui l'utilisent. Le fichier reste sur le disque.
pub struct RemoveMedia {
    media_id: Uuid,
    removed: Option<(usize, MediaItem)>,
    saved: Saved,
}

impl RemoveMedia {
    pub fn new(media_id: Uuid) -> Self {
        Self {
            media_id,
            removed: None,
            saved: Saved::default(),
        }
    }
}

impl EditCommand for RemoveMedia {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        let index = project.media_index(self.media_id)?;
        let tracks = project.tracks_using(self.media_id);

        self.saved.edit(project, &tracks, |p| {
            for track in &mut p.tracks {
                track.clips.retain(|c| c.media_id != Some(self.media_id));
            }

            Ok(())
        })?;

        self.removed = Some((index, project.media.remove(index)));

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        if let Some((index, item)) = self.removed.take() {
            project.media.insert(index.min(project.media.len()), item);
        }

        self.saved.restore(project)
    }

    fn label(&self) -> String {
        "Retirer un média".into()
    }
}

pub const MAX_SCRIPT: usize = 20_000;

/// Texte du prompteur.
pub struct SetScript {
    script: String,
}

impl SetScript {
    pub fn new(script: String) -> Self {
        Self { script }
    }
}

impl EditCommand for SetScript {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        if self.script.chars().count() > MAX_SCRIPT {
            return Err(Error::invalid(format!(
                "le texte du prompteur dépasse {MAX_SCRIPT} caractères"
            )));
        }

        // Annuler, c'est remettre l'ancien.
        std::mem::swap(&mut project.script, &mut self.script);

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        std::mem::swap(&mut project.script, &mut self.script);
        Ok(())
    }

    fn label(&self) -> String {
        "Écrire le texte du prompteur".into()
    }
}

/// Titre, description et hashtags de publication.
pub struct SetPublish {
    publish: Publish,
}

impl SetPublish {
    pub fn new(publish: Publish) -> Self {
        Self { publish }
    }
}

impl EditCommand for SetPublish {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        self.publish.validate()?;
        std::mem::swap(&mut project.publish, &mut self.publish);
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        std::mem::swap(&mut project.publish, &mut self.publish);
        Ok(())
    }

    fn label(&self) -> String {
        "Préparer la publication".into()
    }
}

/// Nom, cadence, taille de l'image et finition.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectSettings {
    pub name: String,
    pub fps: u32,
    pub duck_release_ms: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub finish: Option<Finish>,
}

impl ProjectSettings {
    pub fn of(project: &Project) -> Self {
        Self {
            name: project.name.clone(),
            fps: project.fps,
            duck_release_ms: project.duck_release_ms,
            width: project.width,
            height: project.height,
            finish: project.finish.clone(),
        }
    }

    fn set(&self, project: &mut Project) {
        project.name.clone_from(&self.name);
        project.fps = self.fps;
        project.duck_release_ms = self.duck_release_ms;
        project.width = self.width;
        project.height = self.height;
        project.finish.clone_from(&self.finish);
    }
}

pub struct SetProject {
    settings: ProjectSettings,
    before: Option<ProjectSettings>,
}

impl SetProject {
    pub fn new(settings: ProjectSettings) -> Self {
        Self {
            settings,
            before: None,
        }
    }
}

impl EditCommand for SetProject {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        self.before = Some(ProjectSettings::of(project));
        self.settings.set(project);

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        if let Some(before) = &self.before {
            before.set(project);
        }

        Ok(())
    }

    fn label(&self) -> String {
        "Régler le projet".into()
    }
}
