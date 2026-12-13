//! Images et dessins d'une scène : des médias du projet, ou des fichiers de son dossier.

use std::hash::{DefaultHasher, Hash, Hasher};

use super::*;
use crate::{
    ffmpeg::is_image,
    scene::{Files, Photo, Wanted, MAX_DRAWING},
};

/// Une image plus grande ne gagnerait rien dans une vidéo.
const FILTER: &str = "scale='min(2160,iw)':'min(2160,ih)':force_original_aspect_ratio=decrease,\
                      format=rgba";

impl Engine {
    /// Lit ce que nomme une scène.
    pub(super) async fn scene_files(&self, wanted: Wanted) -> Result<Files> {
        let mut files = Files::default();
        if wanted == Wanted::default() {
            return Ok(files);
        }

        let (dir, project) = self.snapshot();
        for name in wanted.pictures {
            let path = picture_path(&dir, &project, &name)?;
            let photo = self.photo(&dir, &path).await?;
            files.pictures.insert(name, Arc::new(photo));
        }

        for name in wanted.drawings {
            let path = inside(&dir, &name)?;
            if !has_extension(&path, &["svg"]) {
                return Err(Error::invalid(format!("{name} n'est pas un dessin SVG")));
            }
            if tokio::fs::metadata(&path).await?.len() > MAX_DRAWING as u64 {
                return Err(Error::invalid("un dessin SVG fait 1 Mo au plus"));
            }

            let drawing = tokio::fs::read_to_string(&path)
                .await
                .map_err(|_| Error::invalid(format!("dessin SVG illisible : {name}")))?;
            files.drawings.insert(name, drawing.into());
        }

        Ok(files)
    }

    /// Image décodée par ffmpeg, gardée tant que son fichier ne change pas.
    async fn photo(&self, dir: &Path, source: &Path) -> Result<Photo> {
        let data = tokio::fs::metadata(source).await?;
        let mut key = DefaultHasher::new();
        (source, data.len(), data.modified().ok()).hash(&mut key);

        let folder = dir.join(CACHE_DIR).join("pictures");
        let target = folder.join(format!("{:016x}.png", key.finish()));
        if !target.is_file() {
            tokio::fs::create_dir_all(&folder).await?;
            let partial = target.with_extension(format!("{}.png", Uuid::new_v4()));
            if let Err(error) = self.ffmpeg.still_frame(source, &partial, &[], FILTER).await {
                let _ = tokio::fs::remove_file(&partial).await;
                return Err(error);
            }
            tokio::fs::rename(&partial, &target).await?;
        }

        let png = tokio::fs::read(&target).await?;
        tokio::task::spawn_blocking(move || Photo::read(&png))
            .await
            .map_err(|_| Error::invalid("la lecture d'une image a échoué"))?
    }
}

/// Média du projet, par son nom ou son identifiant, sinon fichier de son dossier.
fn picture_path(dir: &Path, project: &Project, name: &str) -> Result<PathBuf> {
    let id = Uuid::parse_str(name).ok();
    let media = project
        .media
        .iter()
        .find(|media| Some(media.id) == id || media.file_name() == name);

    let path = match media {
        Some(media) => dir.join(&media.path),
        None => inside(dir, name)?,
    };
    if is_image(&path) {
        Ok(path)
    } else {
        Err(Error::invalid(format!("{name} n'est pas une image")))
    }
}

/// Jamais un fichier d'ailleurs : les importer demande l'accord de l'utilisateur.
fn inside(dir: &Path, name: &str) -> Result<PathBuf> {
    paths::resolve_inside(dir, Path::new(name)).map_err(|_| {
        Error::invalid(format!(
            "fichier introuvable dans le projet : {name} (importe-le d'abord)"
        ))
    })
}
