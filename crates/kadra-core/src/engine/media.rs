//! Médias du projet : import, proxies et vignettes.

use super::*;
use crate::{
    scene::{self, Scene},
    synth::{self, Sound},
};

/// Fichiers importables.
pub const EXTENSIONS: [&str; 18] = [
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus",
    "wma", "png", "jpg", "jpeg", "webp",
];

impl Engine {
    /// Importe un média. Un fichier extérieur au projet y est copié (UI) ou refusé (MCP).
    pub async fn import_media(self: &Arc<Self>, path: &Path, origin: Origin) -> Result<MediaItem> {
        check_extension(path)?;
        let source = match origin {
            Origin::Mcp => paths::resolve_inside(&self.dir(), path)?,
            Origin::Ui => dunce::canonicalize(path)?,
        };

        self.bring(&source, origin).await
    }

    /// Importe un fichier pour Claude, avec l'accord de l'utilisateur. Hors du projet, il
    /// est toujours demandé : « toujours accepter » ne vaut que pour le dossier du projet.
    pub async fn request_import(self: &Arc<Self>, path: &Path) -> Result<MediaItem> {
        let shown = path.display().to_string();

        if let Ok(source) = paths::resolve_inside(&self.dir(), path) {
            // Un fichier inutilisable est refusé avant de déranger l'utilisateur.
            self.probe(path).await?;
            self.confirm("Importer ce fichier ?".into(), shown).await?;
            return self.bring(&source, Origin::Mcp).await;
        }

        if !paths::is_local_absolute(path) {
            return Err(Error::PathForbidden(shown));
        }

        check_extension(path)?;
        if !path.is_file() {
            return Err(Error::invalid("ce chemin n'est pas un fichier"));
        }

        let title = "Importer ce fichier, hors du dossier du projet ?";
        self.ask(title.into(), shown.clone(), false).await?;

        // Un lien peut mener ailleurs qu'annoncé.
        let source = dunce::canonicalize(path)?;
        if !paths::is_local_absolute(&source) || check_extension(&source).is_err() {
            return Err(Error::PathForbidden(shown));
        }

        self.bring(&source, Origin::Mcp).await
    }

    /// Ajoute un fichier au projet, après l'y avoir copié s'il est ailleurs.
    async fn bring(self: &Arc<Self>, source: &Path, origin: Origin) -> Result<MediaItem> {
        let (session, dir) = {
            let editor = lock(&self.editor);
            (editor.session, editor.dir.clone())
        };

        if !source.is_file() {
            return Err(Error::invalid("ce chemin n'est pas un fichier"));
        }

        let inside = source.strip_prefix(&dir).map(Path::to_path_buf).ok();
        let relative = match &inside {
            Some(relative) => relative.clone(),
            None => self.copy_into_project(source, &dir).await?,
        };

        let result = self.register_media(session, &dir, &relative, origin).await;

        if result.is_err() && inside.is_none() {
            // La copie n'a servi à rien.
            let _ = tokio::fs::remove_file(dir.join(&relative)).await;
        }

        result
    }

    /// Ajoute un fichier créé par l'interface : emoji, enregistrement…
    pub async fn add_media(self: &Arc<Self>, name: &str, bytes: &[u8]) -> Result<MediaItem> {
        let name = Path::new(name);
        check_extension(name)?;

        let part = |p: Option<&std::ffi::OsStr>| {
            p.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };

        let stem = paths::sanitize_file_stem(&part(name.file_stem()));
        self.save_media(&stem, &part(name.extension()), bytes).await
    }

    /// Fabrique un bruitage ou une musique et l'ajoute aux médias.
    pub async fn add_sound(self: &Arc<Self>, sound: Sound) -> Result<MediaItem> {
        let instruments = synth::find_instruments(&self.tool_dirs);
        let wav = tokio::task::spawn_blocking(move || sound.render(instruments.as_deref()))
            .await
            .map_err(|_| Error::invalid("la fabrication du son a échoué"))??;

        self.save_media(&sound.name(), "wav", &wav).await
    }

    /// Dessine une scène animée à la taille et à la cadence du projet, en vidéo.
    pub async fn create_scene(self: &Arc<Self>, name: &str, scene: Scene) -> Result<MediaItem> {
        scene.validate()?;

        let (session, dir, format) = {
            let editor = lock(&self.editor);
            let p = &editor.project;
            (
                editor.session,
                editor.dir.clone(),
                (p.width, p.height, p.fps),
            )
        };

        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(&media_dir).await?;
        let stem = format!("scene-{}", paths::sanitize_file_stem(name));
        let target = paths::unique_path(&media_dir, &stem, "mp4");

        // Le dessin occupe un cœur, ffmpeg encode en même temps.
        let (sender, frames) = tokio::sync::mpsc::channel(4);
        let (width, height, fps) = format;
        let drawing = tokio::task::spawn_blocking(move || {
            scene::render_frames(&scene, width, height, fps, |frame| {
                sender.blocking_send(frame.to_vec()).is_ok()
            })
        });

        let encoded = self.ffmpeg.encode_frames(&target, format, frames).await;
        let drawn = drawing
            .await
            .map_err(|_| Error::invalid("le dessin de la scène a échoué"))?;

        let result = match drawn.and(encoded) {
            Ok(()) => {
                let relative = Path::new(MEDIA_DIR).join(file_name(&target));
                self.register_media(session, &dir, &relative, Origin::Ui)
                    .await
            }
            Err(error) => Err(error),
        };

        if result.is_err() {
            let _ = tokio::fs::remove_file(&target).await;
        }

        result
    }

    /// Écrit un fichier dans le dossier des médias et l'ajoute au projet.
    async fn save_media(
        self: &Arc<Self>,
        stem: &str,
        extension: &str,
        bytes: &[u8],
    ) -> Result<MediaItem> {
        let (session, dir) = {
            let editor = lock(&self.editor);
            (editor.session, editor.dir.clone())
        };

        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(&media_dir).await?;
        let target = paths::unique_path(&media_dir, stem, extension);
        tokio::fs::write(&target, bytes).await?;

        let relative = Path::new(MEDIA_DIR).join(file_name(&target));
        let result = self
            .register_media(session, &dir, &relative, Origin::Ui)
            .await;

        if result.is_err() {
            let _ = tokio::fs::remove_file(&target).await;
        }

        result
    }

    /// Ajoute un enregistrement du micro (WebM), gardé en WAV.
    pub async fn add_recording(self: &Arc<Self>, bytes: &[u8]) -> Result<MediaItem> {
        let (session, dir) = {
            let editor = lock(&self.editor);
            (editor.session, editor.dir.clone())
        };

        let work = dir.join(CACHE_DIR).join("tmp");
        tokio::fs::create_dir_all(&work).await?;
        let source = work.join(format!("{}.webm", Uuid::new_v4()));
        tokio::fs::write(&source, bytes).await?;

        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(&media_dir).await?;
        let target = paths::unique_path(&media_dir, "voix", "wav");
        let converted = self.ffmpeg.voice_wav(&source, &target).await;
        let _ = tokio::fs::remove_file(&source).await;

        let result = match converted {
            Ok(()) => {
                let relative = Path::new(MEDIA_DIR).join(file_name(&target));
                self.register_media(session, &dir, &relative, Origin::Ui)
                    .await
            }
            Err(_) => Err(Error::invalid("l'enregistrement est illisible")),
        };

        if result.is_err() {
            let _ = tokio::fs::remove_file(&target).await;
        }

        result
    }

    async fn copy_into_project(&self, source: &Path, dir: &Path) -> Result<PathBuf> {
        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(&media_dir).await?;

        let part = |p: Option<&std::ffi::OsStr>| {
            p.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };

        let stem = paths::sanitize_file_stem(&part(source.file_stem()));
        let target = paths::unique_path(&media_dir, &stem, &part(source.extension()));

        let (job, cancel) = self.start_job(JobKind::Import, file_name(source));
        let copy = tokio::select! {
            () = cancel.cancelled() => Err(Error::Cancelled),
            copied = tokio::fs::copy(source, &target) => copied.map(|_| ()).map_err(Error::from),
        };

        let failed = copy.is_err();
        self.finish_job(job.id, copy.map(|()| None));

        if failed {
            let _ = tokio::fs::remove_file(&target).await;
            return Err(Error::invalid(
                "la copie du fichier dans le projet a échoué",
            ));
        }

        Ok(Path::new(MEDIA_DIR).join(file_name(&target)))
    }

    async fn register_media(
        self: &Arc<Self>,
        session: u64,
        dir: &Path,
        relative: &Path,
        origin: Origin,
    ) -> Result<MediaItem> {
        let info = self.ffmpeg.probe(&dir.join(relative)).await?;
        let item = MediaItem {
            id: Uuid::new_v4(),
            path: relative.to_path_buf(),
            duration: info.duration,
            width: info.width,
            height: info.height,
            fps: info.fps,
            has_audio: info.has_audio,
            still: info.still,
            cleaned_from: None,
            proxy_path: None,
            thumbnail_path: None,
        };

        self.change(|editor| {
            if editor.session != session {
                return Err(Error::Cancelled);
            }

            let command = Box::new(ImportMedia::new(item.clone()));
            editor.history.execute(&mut editor.project, command, origin)
        })?;

        self.derive_missing();

        Ok(item)
    }

    /// Lance la génération des proxies et vignettes qui manquent.
    pub fn derive_missing(self: &Arc<Self>) {
        let (session, dir, missing) = {
            let editor = lock(&self.editor);
            let missing: Vec<MediaItem> = editor
                .project
                .media
                .iter()
                .filter(|m| m.proxy_path.is_none())
                .cloned()
                .collect();

            (editor.session, editor.dir.clone(), missing)
        };

        for media in missing {
            if !lock(&self.deriving).insert(media.id) {
                continue;
            }

            let (engine, dir) = (Arc::clone(self), dir.clone());
            tokio::spawn(async move {
                engine.derive(session, &dir, &media).await;
                lock(&engine.deriving).remove(&media.id);
            });
        }
    }

    async fn derive(&self, session: u64, dir: &Path, media: &MediaItem) {
        let Ok(_permit) = self.transcodes.acquire().await else {
            return;
        };

        if lock(&self.editor).session != session {
            return;
        }

        let (job, cancel) = self.start_job(JobKind::Proxy, media.file_name());
        let result = self
            .derive_files(session, dir, media, &cancel, |value| {
                self.job_progress(job.id, value);
            })
            .await;

        self.finish_job(job.id, result.map(|()| None));
    }

    async fn derive_files(
        &self,
        session: u64,
        dir: &Path,
        media: &MediaItem,
        cancel: &CancellationToken,
        on_progress: impl FnMut(f64),
    ) -> Result<()> {
        let source = dir.join(&media.path);
        let cache = Path::new(CACHE_DIR);

        // Une image peut être transparente par endroits, ce que le JPEG ignore.
        let picture = if media.still && keeps_alpha(&media.path) {
            "png"
        } else {
            "jpg"
        };

        if media.has_video() {
            let relative = cache.join("thumbs").join(format!("{}.{picture}", media.id));
            let target = dir.join(&relative);
            tokio::fs::create_dir_all(dir.join(cache).join("thumbs")).await?;
            let duration = if media.still { 0.0 } else { media.duration };
            self.ffmpeg.thumbnail(&source, &target, duration).await?;
            self.set_derived(session, media.id, |m| m.thumbnail_path = Some(relative));
        }

        let ext = match (media.still, media.has_video()) {
            (true, _) => picture,
            (_, true) => "mp4",
            _ => "m4a",
        };

        let relative = cache.join("proxies").join(format!("{}.{ext}", media.id));
        let target = dir.join(&relative);
        let partial = target.with_extension(format!("part.{ext}"));
        tokio::fs::create_dir_all(dir.join(cache).join("proxies")).await?;

        let made = if media.still {
            self.ffmpeg.still_proxy(&source, &partial).await
        } else {
            self.ffmpeg
                .proxy(
                    &source,
                    &partial,
                    media.has_video(),
                    media.duration,
                    cancel,
                    on_progress,
                )
                .await
        };

        if let Err(error) = made {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(error);
        }

        tokio::fs::rename(&partial, &target).await?;
        self.set_derived(session, media.id, |m| m.proxy_path = Some(relative));

        Ok(())
    }

    /// Les fichiers dérivés ne sont pas une édition : hors historique.
    fn set_derived(&self, session: u64, media_id: Uuid, set: impl FnOnce(&mut MediaItem)) {
        let result = self.change(|editor| {
            if editor.session != session {
                return Err(Error::Cancelled);
            }

            let media = editor.project.media.iter_mut().find(|m| m.id == media_id);
            set(media.ok_or(Error::MediaNotFound(media_id))?);

            Ok(())
        });

        if let Err(error) = result {
            tracing::debug!(%error, "fichier dérivé ignoré");
        }
    }

    /// Vidéos et sons du dossier du projet, importés ou non.
    pub async fn list_files(&self) -> Result<Vec<FoundFile>> {
        let (dir, project) = self.snapshot();
        let files = tokio::task::spawn_blocking(move || find_files(&dir, &project));
        files
            .await
            .map_err(|error| Error::Io(std::io::Error::other(error)))
    }

    /// Inspecte un fichier du projet sans l'importer.
    pub async fn probe(&self, path: &Path) -> Result<MediaInfo> {
        check_extension(path)?;
        let path = paths::resolve_inside(&self.dir(), path)?;
        self.ffmpeg.probe(&path).await
    }
}

/// Parcourt le dossier sans suivre les liens ni entrer dans le cache et les exports.
fn find_files(dir: &Path, project: &Project) -> Vec<FoundFile> {
    const MAX_FILES: usize = 500;
    const MAX_DEPTH: usize = 6;
    let mut found = Vec::new();
    let mut pending = vec![(dir.to_path_buf(), 0)];

    while let Some((folder, depth)) = pending.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };

            if name.starts_with('.') || (depth == 0 && name == EXPORT_DIR) {
                continue;
            }

            let path = entry.path();
            if kind.is_dir() && depth < MAX_DEPTH {
                pending.push((path, depth + 1));
            } else if kind.is_file() && is_supported(&path) && found.len() < MAX_FILES {
                let Ok(relative) = path.strip_prefix(dir) else {
                    continue;
                };

                found.push(FoundFile {
                    path: relative.to_string_lossy().replace('\\', "/"),
                    bytes: entry.metadata().map_or(0, |m| m.len()),
                    imported: project.media.iter().any(|m| m.path == relative),
                });
            }
        }
    }

    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn is_supported(path: &Path) -> bool {
    has_extension(path, &EXTENSIONS)
}

fn check_extension(path: &Path) -> Result<()> {
    if is_supported(path) {
        Ok(())
    } else {
        Err(Error::invalid(format!(
            "format non pris en charge : {} (vidéo ou audio attendu)",
            file_name(path)
        )))
    }
}
