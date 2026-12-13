//! Ce que Claude demande sur les fichiers de l'utilisateur, avec son accord.

use super::*;
use crate::engine::media::check_extension;

/// Fichiers importables avec un seul accord : la liste doit rester lisible.
const MAX_IMPORTS: usize = 30;

impl Engine {
    /// Importe un fichier pour Claude, avec l'accord de l'utilisateur.
    pub async fn request_import(self: &Arc<Self>, path: &Path) -> Result<MediaItem> {
        let mut done = self.request_imports(&[path.to_path_buf()]).await?;

        done.pop()
            .map_or_else(|| Err(Error::invalid("aucun fichier à importer")), |d| d.1)
    }

    /// Importe plusieurs fichiers avec un seul accord. S'il y en a un hors du projet,
    /// l'accord est toujours demandé : « toujours accepter » ne vaut que pour le dossier du
    /// projet. Un fichier impossible à lire n'empêche pas les autres.
    pub async fn request_imports(
        self: &Arc<Self>,
        files: &[PathBuf],
    ) -> Result<Vec<(PathBuf, Result<MediaItem>)>> {
        if files.is_empty() || files.len() > MAX_IMPORTS {
            return Err(Error::invalid(format!(
                "donne de 1 à {MAX_IMPORTS} fichiers"
            )));
        }

        let session = lock(&self.editor).session;
        let mut outside = false;

        // Un fichier inutilisable est refusé avant de déranger l'utilisateur.
        for file in files {
            outside |= self.is_outside(file).await.map_err(|error| match error {
                Error::PathForbidden(_) => error,
                _ if files.len() == 1 => error,
                _ => Error::invalid(format!("{} : {error}", file.display())),
            })?;
        }

        let shown: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        let shown = shown.join("\n");
        let title = match (files.len(), outside) {
            (1, false) => "Importer ce fichier ?",
            (1, true) => "Importer ce fichier, hors du dossier du projet ?",
            (_, false) => "Importer ces fichiers ?",
            (_, true) => "Importer ces fichiers, dont certains hors du dossier du projet ?",
        };

        if outside {
            self.ask(title.into(), shown, false).await?;
        } else {
            self.confirm(title.into(), shown).await?;
        }

        let mut done = Vec::with_capacity(files.len());
        for file in files {
            // L'accord valait pour le projet ouvert à ce moment-là.
            if lock(&self.editor).session != session {
                return Err(Error::Cancelled);
            }

            done.push((file.clone(), self.import_accepted(file, outside).await));
        }

        Ok(done)
    }

    /// Dit si un fichier est hors du projet, après avoir vérifié qu'il est importable.
    async fn is_outside(&self, path: &Path) -> Result<bool> {
        let shown = path.display().to_string();

        // Un retour à la ligne dans un nom ferait croire à un autre fichier.
        if shown.contains(char::is_control) {
            return Err(Error::PathForbidden(shown.escape_debug().to_string()));
        }

        if paths::resolve_inside(&self.dir(), path).is_ok() {
            self.probe(path).await?;
            return Ok(false);
        }

        if !paths::is_local_absolute(path) {
            return Err(Error::PathForbidden(shown));
        }

        check_extension(path)?;
        if !path.is_file() {
            return Err(Error::invalid("ce chemin n'est pas un fichier"));
        }

        Ok(true)
    }

    async fn import_accepted(self: &Arc<Self>, path: &Path, outside: bool) -> Result<MediaItem> {
        if let Ok(source) = paths::resolve_inside(&self.dir(), path) {
            return self.bring(&source, Origin::Mcp).await;
        }

        // Un lien peut mener ailleurs qu'annoncé.
        let source = dunce::canonicalize(path)?;
        if !outside || !paths::is_local_absolute(&source) || check_extension(&source).is_err() {
            return Err(Error::PathForbidden(path.display().to_string()));
        }

        self.bring(&source, Origin::Mcp).await
    }

    /// Retire un média et met son fichier à la corbeille. Toujours demandé : annuler dans
    /// Kadra ne fait pas revenir le fichier.
    pub async fn request_delete(&self, media_id: Uuid, remove_clips: bool) -> Result<EditOutcome> {
        let session = lock(&self.editor).session;
        let (intent, file) = self.deletion(media_id, remove_clips)?;

        self.ask(
            "Retirer ce média et mettre son fichier à la corbeille ?".into(),
            file.display().to_string(),
            false,
        )
        .await?;

        if lock(&self.editor).session != session {
            return Err(Error::Cancelled);
        }

        self.delete(intent, file, Origin::Mcp).await
    }

    /// La même chose demandée dans l'interface, qui a déjà posé la question.
    pub async fn delete_media(&self, media_id: Uuid) -> Result<EditOutcome> {
        let (intent, file) = self.deletion(media_id, true)?;
        self.delete(intent, file, Origin::Ui).await
    }

    /// Vérifie qu'un média peut partir avec son fichier.
    fn deletion(&self, media_id: Uuid, remove_clips: bool) -> Result<(EditIntent, PathBuf)> {
        let (dir, project) = self.snapshot();
        let media = project.media(media_id)?;

        let intent = EditIntent::RemoveMedia {
            media_id,
            remove_clips,
        };

        // Refusé tout de suite si le média sert encore.
        intent.clone().into_command(&project)?;

        if !dir.join(&media.path).is_file() {
            return Err(Error::invalid(
                "le fichier de ce média n'existe plus : retire-le sans delete_file",
            ));
        }

        Ok((intent, paths::resolve_inside(&dir, &media.path)?))
    }

    async fn delete(
        &self,
        intent: EditIntent,
        file: PathBuf,
        origin: Origin,
    ) -> Result<EditOutcome> {
        let outcome = self.edit(intent, origin)?;
        let trashed = tokio::task::spawn_blocking(move || trash_file(&file)).await;

        match trashed {
            Ok(Ok(())) => Ok(outcome),
            Ok(Err(error)) => Err(Error::invalid(format!(
                "le média est retiré, mais son fichier est resté en place : {error}"
            ))),
            Err(_) => Err(Error::invalid(
                "le média est retiré, mais son fichier est resté en place",
            )),
        }
    }
}

fn trash_file(file: &Path) -> std::result::Result<(), trash::Error> {
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};

        // Par défaut, le Finder est piloté : macOS demanderait une permission de plus.
        let mut context = trash::TrashContext::default();
        context.set_delete_method(DeleteMethod::NsFileManager);
        context.delete(file)
    }

    #[cfg(not(target_os = "macos"))]
    trash::delete(file)
}
