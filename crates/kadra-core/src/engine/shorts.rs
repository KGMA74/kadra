//! D'une vidéo longue à plusieurs shorts : chaque moment choisi devient un projet,
//! rangé dans `shorts/` du projet d'origine, avec son seul extrait.

use super::*;
use crate::model::{Clip, TrackKind};

pub const SHORTS_DIR: &str = "shorts";
const MAX_SHORTS: usize = 10;
const LENGTH: std::ops::RangeInclusive<f64> = 3.0..=180.0;

/// Un moment de la vidéo longue, en secondes dans le fichier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortSpec {
    pub name: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShortProject {
    pub name: String,
    /// Nom du dossier, dans `shorts/`.
    pub folder: String,
    pub duration: f64,
}

impl Engine {
    /// Découpe chaque moment et en fait un projet vertical prêt à monter.
    pub async fn make_shorts(
        self: &Arc<Self>,
        media_id: Uuid,
        specs: &[ShortSpec],
    ) -> Result<Vec<ShortProject>> {
        let (dir, project) = self.snapshot();
        let media = project
            .media
            .iter()
            .find(|m| m.id == media_id)
            .ok_or(Error::MediaNotFound(media_id))?
            .clone();

        check(&media, specs)?;

        let source = dir.join(&media.path);
        let shorts = dir.join(SHORTS_DIR);
        let mut made = Vec::new();

        for spec in specs {
            let folder = free_folder(&shorts, &paths::sanitize_file_stem(&spec.name));
            let short_dir = shorts.join(&folder);
            let result = self.make_short(&source, &short_dir, &project, spec).await;

            if let Err(error) = result {
                let _ = tokio::fs::remove_dir_all(&short_dir).await;
                return Err(error);
            }

            made.push(ShortProject {
                name: spec.name.trim().to_owned(),
                folder,
                duration: spec.end - spec.start,
            });
        }

        Ok(made)
    }

    async fn make_short(
        &self,
        source: &Path,
        dir: &Path,
        parent: &Project,
        spec: &ShortSpec,
    ) -> Result<()> {
        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(&media_dir).await?;

        let file = media_dir.join("extrait.mp4");
        self.ffmpeg
            .excerpt(source, &file, spec.start, spec.end)
            .await?;
        let info = self.ffmpeg.probe(&file).await?;

        let media = MediaItem {
            id: Uuid::new_v4(),
            path: Path::new(MEDIA_DIR).join("extrait.mp4"),
            duration: info.duration,
            width: info.width,
            height: info.height,
            fps: info.fps,
            has_audio: info.has_audio,
            still: false,
            transparent: false,
            cleaned_from: None,
            scene: None,
            proxy_path: None,
            thumbnail_path: None,
        };

        let mut project = Project::new(spec.name.trim());
        (project.fps, project.width, project.height) = (parent.fps, parent.width, parent.height);
        project.finish = Some(parent.finish.clone().unwrap_or_default());

        let video = project
            .tracks
            .iter_mut()
            .find(|t| t.kind == TrackKind::Video && t.role == TrackRole::Main)
            .ok_or_else(|| Error::invalid("piste vidéo introuvable"))?;
        video
            .clips
            .push(Clip::of_media(media.id, 0.0, 0.0, media.duration));

        project.media.push(media);
        project.validate()?;
        storage::save(dir, &project)
    }

    /// Les shorts déjà tirés de ce projet.
    pub fn shorts(&self) -> Vec<ShortProject> {
        let shorts = self.dir().join(SHORTS_DIR);
        let Ok(entries) = std::fs::read_dir(&shorts) else {
            return Vec::new();
        };

        let mut found: Vec<ShortProject> = entries
            .flatten()
            .filter_map(|entry| {
                let project = storage::load(&entry.path()).ok()?;
                Some(ShortProject {
                    name: project.name.clone(),
                    folder: entry.file_name().to_string_lossy().into_owned(),
                    duration: project.duration(),
                })
            })
            .collect();

        found.sort_by(|a, b| a.folder.cmp(&b.folder));
        found
    }

    /// Dossier d'un short de ce projet, d'après son nom de dossier.
    pub fn short_dir(&self, folder: &str) -> Result<PathBuf> {
        let short = self
            .shorts()
            .into_iter()
            .find(|s| s.folder == folder)
            .ok_or_else(|| Error::invalid(format!("short introuvable : {folder}")))?;

        Ok(self.dir().join(SHORTS_DIR).join(short.folder))
    }

    /// Le projet d'où vient ce short, s'il en est un.
    pub fn parent_project(&self) -> Option<PathBuf> {
        let dir = self.dir();
        let shorts = dir.parent()?;
        let parent = shorts.parent()?;

        let is_short = shorts.file_name()? == SHORTS_DIR;
        (is_short && storage::project_file(parent).exists()).then(|| parent.to_path_buf())
    }
}

fn check(media: &MediaItem, specs: &[ShortSpec]) -> Result<()> {
    if !media.has_video() || media.still {
        return Err(Error::invalid("les shorts se tirent d'une vidéo"));
    }

    if specs.is_empty() || specs.len() > MAX_SHORTS {
        return Err(Error::invalid("de 1 à 10 shorts à la fois"));
    }

    for spec in specs {
        let length = spec.end - spec.start;
        if spec.name.trim().is_empty() {
            return Err(Error::invalid("chaque short a besoin d'un nom"));
        }

        if !spec.start.is_finite() || !LENGTH.contains(&length) {
            return Err(Error::invalid(format!(
                "« {} » : un short dure de 3 à 180 secondes",
                spec.name
            )));
        }

        if spec.start < 0.0 || spec.end > media.duration + 0.05 {
            return Err(Error::invalid(format!(
                "« {} » sort de la vidéo, qui dure {:.1} s",
                spec.name, media.duration
            )));
        }
    }

    Ok(())
}

/// `nom`, ou `nom-2`, `nom-3`… s'il est pris.
pub(super) fn free_folder(parent: &Path, stem: &str) -> String {
    let stem = if stem.is_empty() { "short" } else { stem };
    (1..)
        .map(|n| match n {
            1 => stem.to_owned(),
            n => format!("{stem}-{n}"),
        })
        .find(|name| !parent.join(name).exists())
        .unwrap_or_else(|| stem.to_owned())
}
