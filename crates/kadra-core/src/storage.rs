//! Sauvegarde et chargement de `.kadra.json`.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{model::Project, Error, Result};

pub const PROJECT_FILE: &str = ".kadra.json";
/// Fichiers dérivés (proxies, vignettes, temporaires), régénérables.
pub const CACHE_DIR: &str = ".kadra";
/// Dans le cache : paroles des médias.
pub const TRANSCRIPTS_DIR: &str = "transcripts";
pub const MEDIA_DIR: &str = "media";
pub const EXPORT_DIR: &str = "exports";
const FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct ProjectFile {
    version: u32,
    project: Project,
}

pub fn project_file(dir: &Path) -> PathBuf {
    dir.join(PROJECT_FILE)
}

/// Écrit dans un fichier temporaire puis renomme, pour ne jamais laisser un
/// projet à moitié écrit.
pub fn save(dir: &Path, project: &Project) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = ProjectFile {
        version: FORMAT_VERSION,
        project: project.clone(),
    };

    let target = project_file(dir);
    let temp = dir.join(format!("{PROJECT_FILE}.tmp"));
    std::fs::write(&temp, serde_json::to_vec_pretty(&file)?)?;
    std::fs::rename(&temp, &target)?;

    Ok(())
}

/// Réserve le projet, tant que le fichier retourné reste ouvert.
pub fn lock(dir: &Path) -> Result<File> {
    let cache = dir.join(CACHE_DIR);
    std::fs::create_dir_all(&cache)?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("lock"))?;

    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::AlreadyOpen),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

pub fn load(dir: &Path) -> Result<Project> {
    let file: ProjectFile = serde_json::from_slice(&std::fs::read(project_file(dir))?)?;
    if file.version != FORMAT_VERSION {
        return Err(Error::invalid(format!(
            "version de projet non prise en charge : {}",
            file.version
        )));
    }

    let mut project = file.project;
    project.tracks.iter_mut().for_each(|t| t.sort());
    project.validate()?;

    Ok(project)
}

/// Charge le projet du dossier, ou en crée un nouveau au nom du dossier.
pub fn load_or_create(dir: &Path) -> Result<Project> {
    if project_file(dir).exists() {
        return load(dir);
    }

    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Mon short".into());

    let mut project = Project::new(&name);
    project.finish = Some(crate::model::Finish::default());
    save(dir, &project)?;

    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let project = sample();
        save(dir.path(), &project).unwrap();
        save(dir.path(), &project).unwrap();
        assert_eq!(load(dir.path()).unwrap(), project);
    }

    #[test]
    fn only_one_window_per_project() {
        let dir = tempfile::tempdir().unwrap();
        let first = lock(dir.path()).unwrap();
        assert!(matches!(lock(dir.path()), Err(Error::AlreadyOpen)));
        drop(first);
        lock(dir.path()).unwrap();
    }

    #[test]
    fn creates_then_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let created = load_or_create(dir.path()).unwrap();
        assert_eq!(load_or_create(dir.path()).unwrap(), created);
    }

    #[test]
    fn refuses_corrupt_file_without_touching_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(project_file(dir.path()), "{oops").unwrap();
        assert!(load_or_create(dir.path()).is_err());

        assert_eq!(
            std::fs::read_to_string(project_file(dir.path())).unwrap(),
            "{oops"
        );
    }
}
