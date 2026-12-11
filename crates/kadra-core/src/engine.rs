//! Moteur partagé par l'UI et le serveur MCP : il détient le projet, seule source
//! de vérité, et publie chaque changement.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::{broadcast, oneshot, Notify, Semaphore};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    analysis::{self, Loudness, Silence},
    command::{
        Batch, CutRanges, EditCommand, History, ImportMedia, Origin, ReplaceMedia, SetCaptions,
    },
    denoise,
    ffmpeg::{has_extension, Ffmpeg, MediaInfo},
    intent::{self, BatchOutcome, EditIntent, EditOutcome, TextPatch, TimeRange},
    jobs::{Job, JobKind, JobStatus, Jobs},
    model::{file_name, MediaItem, Project, TextStyle, TrackRole},
    paths,
    render::{self, Quality},
    speech::{self, CaptionLimits, Finding},
    storage::{self, CACHE_DIR, EXPORT_DIR, MEDIA_DIR, TRANSCRIPTS_DIR},
    styles,
    transcribe::{check_language, Transcript, Whisper, Word},
    Error, Result,
};

/// Fichiers importables.
pub const EXTENSIONS: [&str; 18] = [
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus",
    "wma", "png", "jpg", "jpeg", "webp",
];
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(55);
const AUTOSAVE_DELAY: Duration = Duration::from_millis(800);
const JOURNAL_LIMIT: usize = 500;

#[derive(Debug, Clone, Serialize)]
pub struct ProjectState {
    pub revision: u64,
    pub dir: PathBuf,
    pub project: Project,
    pub duration: f64,
    pub dirty: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    /// Commandes MCP encore annulables.
    pub mcp_edits: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct JournalEntry {
    pub id: Uuid,
    /// Millisecondes Unix.
    pub time: u64,
    pub tool: String,
    pub summary: String,
    pub ok: bool,
    /// Vrai si l'appel a modifié le projet.
    pub edit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfirmRequest {
    pub id: Uuid,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub enum Event {
    Project(Box<ProjectState>),
    Job(Job),
    Journal(JournalEntry),
    Confirm(ConfirmRequest),
    /// La demande n'attend plus de réponse.
    ConfirmClosed(Uuid),
    /// Un client MCP authentifié vient d'appeler le serveur.
    McpActivity,
}

/// Fichier utilisable trouvé dans le dossier du projet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoundFile {
    /// Relatif au dossier du projet, avec des `/`.
    pub path: String,
    pub bytes: u64,
    pub imported: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct UndoMcp {
    pub undone: usize,
    /// Restantes, protégées par une modification plus récente de l'utilisateur.
    pub remaining: usize,
}

struct Editor {
    /// Change à chaque ouverture de projet, pour ignorer les tâches périmées.
    session: u64,
    dir: PathBuf,
    project: Project,
    history: History,
    revision: u64,
    saved: u64,
}

pub struct Engine {
    ffmpeg: Ffmpeg,
    /// Où chercher whisper, installé à part.
    tool_dirs: Vec<PathBuf>,
    editor: Mutex<Editor>,
    jobs: Jobs,
    events: broadcast::Sender<Event>,
    changed: Notify,
    saving: tokio::sync::Mutex<()>,
    transcodes: Semaphore,
    deriving: Mutex<HashSet<Uuid>>,
    confirmations: Mutex<HashMap<Uuid, oneshot::Sender<bool>>>,
    /// L'utilisateur a choisi de ne plus confirmer les demandes de Claude.
    auto_accept: AtomicBool,
    journal: Mutex<Vec<JournalEntry>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    pub fn new(ffmpeg: Ffmpeg, tool_dirs: &[PathBuf], dir: &Path) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            ffmpeg,
            tool_dirs: tool_dirs.to_vec(),
            editor: Mutex::new(Editor::open(dir, 1)?),
            jobs: Jobs::default(),
            events: broadcast::channel(256).0,
            changed: Notify::new(),
            saving: tokio::sync::Mutex::new(()),
            transcodes: Semaphore::new(2),
            deriving: Mutex::default(),
            confirmations: Mutex::default(),
            auto_accept: AtomicBool::new(false),
            journal: Mutex::default(),
        }))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    fn emit(&self, event: Event) {
        // Une erreur signifie seulement que personne n'écoute.
        let _ = self.events.send(event);
    }

    /// Publie l'état courant. L'envoi se fait sous le verrou pour que les
    /// abonnés reçoivent les révisions dans l'ordre.
    pub fn emit_project(&self) {
        let editor = lock(&self.editor);
        self.emit(Event::Project(Box::new(editor.state())));
    }

    // --- Projet -----------------------------------------------------------

    pub fn state(&self) -> ProjectState {
        lock(&self.editor).state()
    }

    pub fn dir(&self) -> PathBuf {
        lock(&self.editor).dir.clone()
    }

    fn snapshot(&self) -> (PathBuf, Project) {
        let editor = lock(&self.editor);
        (editor.dir.clone(), editor.project.clone())
    }

    /// Ouvre le projet d'un dossier, ou l'y crée.
    pub async fn open_project(self: &Arc<Self>, dir: &Path) -> Result<()> {
        self.save().await?;
        let session = lock(&self.editor).session + 1;
        let editor = Editor::open(dir, session)?;
        self.jobs.cancel_all();
        *lock(&self.editor) = editor;
        lock(&self.journal).clear();
        self.emit_project();
        self.derive_missing();
        Ok(())
    }

    pub async fn save(&self) -> Result<()> {
        let _guard = self.saving.lock().await;
        let (dir, project, revision, session) = {
            let editor = lock(&self.editor);
            if editor.revision == editor.saved {
                return Ok(());
            }
            (
                editor.dir.clone(),
                editor.project.clone(),
                editor.revision,
                editor.session,
            )
        };
        tokio::task::spawn_blocking(move || storage::save(&dir, &project))
            .await
            .map_err(std::io::Error::other)??;
        {
            let mut editor = lock(&self.editor);
            if editor.session == session {
                editor.saved = revision;
            }
        }
        self.emit_project();
        Ok(())
    }

    /// Enregistre peu après chaque changement. Ne se termine jamais.
    pub async fn autosave(self: Arc<Self>) {
        loop {
            self.changed.notified().await;
            while tokio::time::timeout(AUTOSAVE_DELAY, self.changed.notified())
                .await
                .is_ok()
            {}
            if let Err(error) = self.save().await {
                tracing::error!(%error, "enregistrement automatique impossible");
            }
        }
    }

    /// Modifie l'éditeur, puis publie le nouvel état si tout s'est bien passé.
    fn change<T>(&self, change: impl FnOnce(&mut Editor) -> Result<T>) -> Result<T> {
        let value = {
            let mut editor = lock(&self.editor);
            let value = change(&mut editor)?;
            editor.revision += 1;
            self.emit(Event::Project(Box::new(editor.state())));
            value
        };
        self.changed.notify_one();
        Ok(value)
    }

    // --- Édition ----------------------------------------------------------

    pub fn edit(&self, intent: EditIntent, origin: Origin) -> Result<EditOutcome> {
        self.change(|editor| {
            let (command, clip_id) = intent.into_command(&editor.project)?;
            let label = editor
                .history
                .execute(&mut editor.project, command, origin)?;
            Ok(EditOutcome {
                label,
                clip_id,
                revision: editor.revision + 1,
            })
        })
    }

    /// Applique plusieurs actions d'un coup : toutes ou aucune, annulées ensemble.
    pub fn edit_batch(
        &self,
        actions: Vec<Value>,
        label: Option<String>,
        origin: Origin,
    ) -> Result<BatchOutcome> {
        self.change(|editor| {
            let (batch, clip_ids) = intent::build_batch(&editor.project, actions, label)?;
            let label = editor
                .history
                .execute(&mut editor.project, Box::new(batch), origin)?;
            Ok(BatchOutcome {
                label,
                clip_ids,
                revision: editor.revision + 1,
            })
        })
    }

    pub fn undo(&self) -> Result<String> {
        self.change(|editor| editor.history.undo(&mut editor.project))
    }

    /// Annule la dernière modification si elle vient du MCP : Claude ne défait pas
    /// le travail de l'utilisateur.
    pub fn undo_own(&self) -> Result<String> {
        self.change(|editor| match editor.history.last_origin() {
            Some(Origin::Ui) => Err(Error::invalid(
                "la dernière modification est celle de l'utilisateur : lui seul peut l'annuler",
            )),
            _ => editor.history.undo(&mut editor.project),
        })
    }

    pub fn redo(self: &Arc<Self>) -> Result<String> {
        let label = self.change(|editor| editor.history.redo(&mut editor.project))?;
        self.derive_missing();
        Ok(label)
    }

    /// Annule les modifications de Claude, sans toucher à celles de l'utilisateur.
    pub fn undo_mcp(&self) -> Result<UndoMcp> {
        self.change(|editor| {
            let undone = editor.history.undo_mcp(&mut editor.project)?;
            Ok(UndoMcp {
                undone,
                remaining: editor.history.mcp_count(),
            })
        })
    }

    // --- Médias -----------------------------------------------------------

    /// Importe un média. Un fichier extérieur au projet y est copié (UI) ou refusé (MCP).
    pub async fn import_media(self: &Arc<Self>, path: &Path, origin: Origin) -> Result<MediaItem> {
        let (session, dir) = {
            let editor = lock(&self.editor);
            (editor.session, editor.dir.clone())
        };
        check_extension(path)?;
        let source = match origin {
            Origin::Mcp => paths::resolve_inside(&dir, path)?,
            Origin::Ui => dunce::canonicalize(path)?,
        };
        if !source.is_file() {
            return Err(Error::invalid("ce chemin n'est pas un fichier"));
        }

        let inside = source.strip_prefix(&dir).map(Path::to_path_buf).ok();
        let relative = match &inside {
            Some(relative) => relative.clone(),
            None => self.copy_into_project(&source, &dir).await?,
        };
        let result = self.register_media(session, &dir, &relative, origin).await;
        if result.is_err() && inside.is_none() {
            // La copie n'a servi à rien.
            let _ = tokio::fs::remove_file(dir.join(&relative)).await;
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
        if media.has_video() {
            let relative = cache.join("thumbs").join(format!("{}.jpg", media.id));
            let target = dir.join(&relative);
            tokio::fs::create_dir_all(dir.join(cache).join("thumbs")).await?;
            let duration = if media.still { 0.0 } else { media.duration };
            self.ffmpeg.thumbnail(&source, &target, duration).await?;
            self.set_derived(session, media.id, |m| m.thumbnail_path = Some(relative));
        }

        let ext = match (media.still, media.has_video()) {
            (true, _) => "jpg",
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

    // --- Analyse ----------------------------------------------------------

    /// Silences d'un média, en temps du média.
    pub async fn detect_silences(
        &self,
        media_id: Uuid,
        threshold_db: f64,
        min_duration: f64,
    ) -> Result<Vec<Silence>> {
        let (path, duration) = self.audio_source(media_id)?;
        analysis::detect_silences(&self.ffmpeg, &path, duration, threshold_db, min_duration).await
    }

    pub async fn loudness(&self, media_id: Uuid) -> Result<Loudness> {
        let (path, _) = self.audio_source(media_id)?;
        analysis::loudness(&self.ffmpeg, &path).await
    }

    fn audio_source(&self, media_id: Uuid) -> Result<(PathBuf, f64)> {
        let editor = lock(&self.editor);
        let media = editor.project.media(media_id)?;
        if !media.has_audio {
            return Err(Error::invalid(format!(
                "« {} » n'a pas de son",
                media.file_name()
            )));
        }
        Ok((editor.dir.join(&media.path), media.duration))
    }

    // --- Paroles ----------------------------------------------------------

    /// Lance la transcription d'un média en arrière-plan.
    pub fn start_transcription(
        self: &Arc<Self>,
        media_id: Uuid,
        language: Option<&str>,
    ) -> Result<Job> {
        let whisper = Whisper::discover(&self.tool_dirs)?;
        let language = check_language(language)?;
        let (source, _) = self.audio_source(media_id)?;
        let (dir, project) = self.snapshot();
        let label = project.media(media_id)?.file_name();
        if self.jobs.is_running(JobKind::Transcribe, &label) {
            return Err(Error::invalid("cette transcription est déjà en cours"));
        }
        let (job, cancel) = self.start_job(JobKind::Transcribe, label);
        let (engine, id) = (Arc::clone(self), job.id);
        tokio::spawn(async move {
            let work = dir
                .join(CACHE_DIR)
                .join("tmp")
                .join(Uuid::new_v4().to_string());
            let result = async {
                tokio::fs::create_dir_all(&work).await?;
                let wav = work.join("audio.wav");
                engine.ffmpeg.speech_wav(&source, &wav).await?;
                let progress = |value| engine.job_progress(id, value);
                let transcript = whisper.run(&work, &language, &cancel, progress).await?;
                save_transcript(&dir, media_id, &transcript).await
            }
            .await;
            let _ = tokio::fs::remove_dir_all(&work).await;
            engine.finish_job(id, result.map(|()| None));
        });
        Ok(job)
    }

    /// Paroles d'un média déjà transcrit, en temps du média.
    pub fn transcript(&self, media_id: Uuid) -> Result<Transcript> {
        let (dir, project) = self.snapshot();
        let media = project.media(media_id)?;
        read_transcript(&dir, media_id).ok_or_else(|| {
            Error::invalid(format!(
                "« {} » n'est pas encore transcrit",
                media.file_name()
            ))
        })
    }

    /// Paroles du montage, en temps de la timeline.
    pub fn timeline_words(&self) -> Vec<Word> {
        let (dir, project) = self.snapshot();
        speech::timeline_words(&project, |id| read_transcript(&dir, id))
    }

    /// Hésitations, reprises et longues pauses du montage.
    pub fn find_hesitations(&self) -> Vec<Finding> {
        speech::find_hesitations(&self.timeline_words())
    }

    /// Remplace les sous-titres par les paroles déjà transcrites. Retourne leur nombre.
    pub fn add_captions(
        &self,
        limits: CaptionLimits,
        style: TextPatch,
        origin: Origin,
    ) -> Result<usize> {
        // De nouveaux sous-titres gardent l'allure des précédents.
        let project = self.state().project;
        let current = project
            .tracks
            .iter()
            .filter(|t| t.role == TrackRole::Captions)
            .flat_map(|t| &t.clips)
            .find_map(|c| c.text.clone());
        let base = match current {
            Some(style) => style,
            None => styles::preset(styles::CAPTIONS)?.apply(TextStyle::default())?,
        };
        let style = style.apply(base)?;
        let clips = speech::captions(&self.timeline_words(), limits, &style);
        if clips.is_empty() {
            return Err(Error::invalid("aucune parole transcrite sur la timeline"));
        }
        let count = clips.len();
        self.change(|editor| {
            let command = Box::new(SetCaptions::new(clips));
            editor.history.execute(&mut editor.project, command, origin)
        })?;
        Ok(count)
    }

    /// Transcrit ce qui ne l'est pas, puis sous-titre le montage.
    pub async fn caption_timeline(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        let (dir, project) = self.snapshot();
        let missing: HashSet<Uuid> = speech::speech_clips(&project)
            .iter()
            .filter_map(|c| c.media_id)
            .filter(|id| read_transcript(&dir, *id).is_none())
            .collect();
        for media_id in missing {
            let job = self.start_transcription(media_id, None)?;
            self.wait_job(job.id).await?;
        }
        self.add_captions(CaptionLimits::default(), TextPatch::default(), origin)
    }

    // --- Nettoyage de la voix ---------------------------------------------

    /// Nettoie la voix de tout le montage. Retourne le nombre de médias nettoyés.
    pub async fn clean_timeline(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        let (_, project) = self.snapshot();
        let media: HashSet<Uuid> = speech::speech_clips(&project)
            .iter()
            .filter_map(|c| c.media_id)
            .filter(|id| project.media(*id).is_ok_and(|m| !is_clean(m)))
            .collect();
        if media.is_empty() {
            return Err(Error::invalid("aucune voix à nettoyer sur la timeline"));
        }
        for id in &media {
            let job = self.start_cleaning(*id, origin)?;
            self.wait_job(job.id).await?;
        }
        Ok(media.len())
    }

    /// Nettoie le son d'un média en arrière-plan : la copie nettoyée le remplace dans
    /// tous les clips.
    pub fn start_cleaning(self: &Arc<Self>, media_id: Uuid, origin: Origin) -> Result<Job> {
        self.audio_source(media_id)?;
        let (session, dir, media) = {
            let editor = lock(&self.editor);
            let media = editor.project.media(media_id)?.clone();
            (editor.session, editor.dir.clone(), media)
        };
        let label = media.file_name();
        if is_clean(&media) {
            return Err(Error::invalid(format!("« {label} » est déjà nettoyé")));
        }
        if media.duration > denoise::MAX_DURATION {
            return Err(Error::invalid(
                "ce média est trop long à nettoyer (30 minutes au plus)",
            ));
        }
        if self.jobs.is_running(JobKind::Clean, &label) {
            return Err(Error::invalid("ce nettoyage est déjà en cours"));
        }
        let (job, cancel) = self.start_job(JobKind::Clean, label);
        let (engine, id) = (Arc::clone(self), job.id);
        tokio::spawn(async move {
            let result = engine
                .clean(session, &dir, &media, origin, id, &cancel)
                .await;
            engine.finish_job(id, result.map(|()| None));
        });
        Ok(job)
    }

    async fn clean(
        self: &Arc<Self>,
        session: u64,
        dir: &Path,
        media: &MediaItem,
        origin: Origin,
        job: Uuid,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let work = dir
            .join(CACHE_DIR)
            .join("tmp")
            .join(Uuid::new_v4().to_string());
        let made = self.clean_copy(dir, &work, media, job, cancel).await;
        let _ = tokio::fs::remove_dir_all(&work).await;
        let item = made?;
        if let Some(transcript) = read_transcript(dir, media.id) {
            save_transcript(dir, item.id, &transcript).await?;
        }
        let result = self.change(|editor| {
            if editor.session != session {
                return Err(Error::Cancelled);
            }
            let commands: Vec<Box<dyn EditCommand>> = vec![
                Box::new(ImportMedia::new(item.clone())),
                Box::new(ReplaceMedia::new(media.id, item.id)),
            ];
            let command = Box::new(Batch::new("Nettoyer la voix".into(), commands));
            editor.history.execute(&mut editor.project, command, origin)
        });
        if result.is_err() {
            let _ = tokio::fs::remove_file(dir.join(&item.path)).await;
        }
        result?;
        self.derive_missing();
        Ok(())
    }

    /// Crée dans `media/` une copie de `media` au son nettoyé.
    async fn clean_copy(
        self: &Arc<Self>,
        dir: &Path,
        work: &Path,
        media: &MediaItem,
        job: Uuid,
        cancel: &CancellationToken,
    ) -> Result<MediaItem> {
        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(work).await?;
        tokio::fs::create_dir_all(&media_dir).await?;
        let source = dir.join(&media.path);
        let (raw, clean) = (work.join("in.f32"), work.join("out.f32"));
        self.ffmpeg.raw_audio(&source, &raw, cancel).await?;

        let (engine, token, to) = (Arc::clone(self), cancel.clone(), clean.clone());
        tokio::task::spawn_blocking(move || {
            denoise::denoise_file(&raw, &to, |value| {
                engine.job_progress(job, 0.9 * value);
                !token.is_cancelled()
            })
        })
        .await
        .map_err(|error| Error::invalid(format!("nettoyage interrompu : {error}")))??;

        let ext = match media.path.extension().and_then(|e| e.to_str()) {
            _ if !media.has_video() => "wav",
            Some(ext) if ["mp4", "mov", "m4v"].contains(&ext.to_ascii_lowercase().as_str()) => ext,
            _ => "mkv",
        };
        let partial = work.join(format!("clean.{ext}"));
        let video = media.has_video().then_some(source.as_path());
        self.ffmpeg
            .clean_audio(&clean, video, &partial, media.duration, cancel)
            .await?;
        let stem = media.path.file_stem().unwrap_or_default().to_string_lossy();
        let stem = format!("{}{}", paths::sanitize_file_stem(&stem), denoise::SUFFIX);
        let target = paths::unique_path(&media_dir, &stem, ext);
        tokio::fs::rename(&partial, &target).await?;
        Ok(MediaItem {
            id: Uuid::new_v4(),
            path: Path::new(MEDIA_DIR).join(file_name(&target)),
            proxy_path: None,
            thumbnail_path: None,
            ..media.clone()
        })
    }

    /// Coupe les silences de la voix sur toute la timeline. Retourne la durée gagnée.
    pub async fn cut_silences(&self, origin: Origin) -> Result<f64> {
        let before = self.state();
        let mut ranges: Vec<TimeRange> = Vec::new();
        for clip in speech::speech_clips(&before.project) {
            if let Some(media_id) = clip.media_id {
                let silences = self.detect_silences(media_id, -35.0, 0.5).await?;
                ranges.extend(speech::silences_to_cut(clip, &silences));
            }
        }
        if ranges.is_empty() {
            return Err(Error::invalid("aucun silence à couper"));
        }
        let ranges = ranges.iter().map(|r| (r.start, r.end)).collect();
        let duration = self.change(|editor| {
            // Pas la révision : un proxy terminé entre-temps la change aussi.
            if editor.project.tracks != before.project.tracks {
                return Err(Error::invalid("le montage a changé pendant l'analyse"));
            }
            let command = Box::new(CutRanges::new(ranges));
            editor
                .history
                .execute(&mut editor.project, command, origin)?;
            Ok(editor.project.duration())
        })?;
        Ok(before.duration - duration)
    }

    async fn wait_job(&self, id: Uuid) -> Result<()> {
        loop {
            let job = self.jobs.get(id)?;
            match job.status {
                JobStatus::Running => tokio::time::sleep(Duration::from_millis(200)).await,
                JobStatus::Done => return Ok(()),
                JobStatus::Cancelled => return Err(Error::Cancelled),
                JobStatus::Failed => return Err(Error::invalid(job.error.unwrap_or_default())),
            }
        }
    }

    // --- Rendu ------------------------------------------------------------

    /// Image PNG de la timeline (petit côté de 540 px).
    pub async fn frame_png(&self, time: f64) -> Result<Vec<u8>> {
        let (dir, project) = self.snapshot();
        render::frame_png(&self.ffmpeg, &project, &dir, time).await
    }

    /// Planche JPEG d'images d'un média, réparties entre deux instants de la source.
    pub async fn media_sheet(
        &self,
        media_id: Uuid,
        start: Option<f64>,
        end: Option<f64>,
        count: usize,
    ) -> Result<Vec<u8>> {
        let (dir, project) = self.snapshot();
        let media = project.media(media_id)?;
        if !media.has_video() {
            return Err(Error::invalid(format!(
                "« {} » n'a pas d'image",
                media.file_name()
            )));
        }
        let times = if media.still {
            vec![0.0]
        } else {
            render::sheet_times(media, start, end, count)?
        };
        render::sheet_jpg(&self.ffmpeg, &project, &dir, media, &times).await
    }

    /// Lance un rendu en arrière-plan. Les exports vont dans `exports/`.
    pub fn start_render(self: &Arc<Self>, quality: Quality, name: Option<&str>) -> Result<Job> {
        let (dir, project) = self.snapshot();
        render::graph::timeline(&project, (project.width, project.height))?;
        let (kind, label) = match quality {
            Quality::Preview => (JobKind::Preview, "Aperçu 540p".to_owned()),
            Quality::Export(preset) => {
                let name = name
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or(&project.name);
                let name = name.trim().trim_end_matches(".mp4");
                let label = paths::sanitize_file_stem(&format!("{name}-{}", preset.slug()));
                (JobKind::Export, label)
            }
        };
        if self.jobs.is_running(kind, &label) {
            return Err(Error::invalid("ce rendu est déjà en cours"));
        }
        let (job, cancel) = self.start_job(kind, label.clone());
        let (engine, id) = (Arc::clone(self), job.id);
        tokio::spawn(async move {
            let target = match quality {
                Quality::Preview => dir.join(CACHE_DIR).join("preview.mp4"),
                Quality::Export(_) => paths::unique_path(&dir.join(EXPORT_DIR), &label, "mp4"),
            };
            let progress = |value| engine.job_progress(id, value);
            let result = render::render(
                &engine.ffmpeg,
                &project,
                &dir,
                quality,
                &target,
                &cancel,
                progress,
            )
            .await;
            engine.finish_job(id, result.map(|()| Some(target)));
        });
        Ok(job)
    }

    // --- Tâches -----------------------------------------------------------

    pub fn jobs(&self) -> &Jobs {
        &self.jobs
    }

    fn start_job(&self, kind: JobKind, label: String) -> (Job, CancellationToken) {
        let (job, token) = self.jobs.start(kind, label);
        self.emit(Event::Job(job.clone()));
        (job, token)
    }

    fn job_progress(&self, id: Uuid, value: f64) {
        if let Some(job) = self.jobs.progress(id, value) {
            self.emit(Event::Job(job));
        }
    }

    fn finish_job(&self, id: Uuid, result: Result<Option<PathBuf>>) {
        if let Some(job) = self.jobs.finish(id, result) {
            self.emit(Event::Job(job));
        }
    }

    // --- MCP --------------------------------------------------------------

    pub fn log(&self, tool: &str, summary: String, ok: bool, edit: bool) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        let entry = JournalEntry {
            id: Uuid::new_v4(),
            time,
            tool: tool.into(),
            summary,
            ok,
            edit,
        };
        {
            let mut journal = lock(&self.journal);
            if journal.len() >= JOURNAL_LIMIT {
                journal.remove(0);
            }
            journal.push(entry.clone());
        }
        self.emit(Event::Journal(entry));
    }

    pub fn journal(&self) -> Vec<JournalEntry> {
        lock(&self.journal).clone()
    }

    pub fn mcp_activity(&self) {
        self.emit(Event::McpActivity);
    }

    /// Réglage de l'utilisateur : aucun outil MCP ne doit y donner accès.
    pub fn set_auto_accept(&self, enabled: bool) {
        self.auto_accept.store(enabled, Ordering::Relaxed);
    }

    pub fn auto_accept(&self) -> bool {
        self.auto_accept.load(Ordering::Relaxed)
    }

    /// Demande l'accord de l'utilisateur dans l'UI, sauf s'il l'a donné une fois pour
    /// toutes. Sans réponse, c'est un refus.
    pub async fn confirm(&self, title: String, detail: String) -> Result<()> {
        if self.auto_accept() {
            return Ok(());
        }
        let id = Uuid::new_v4();
        let (sender, receiver) = oneshot::channel();
        lock(&self.confirmations).insert(id, sender);
        // Retire la demande même si l'appelant abandonne.
        let _cleanup = Cleanup { engine: self, id };
        self.emit(Event::Confirm(ConfirmRequest { id, title, detail }));
        match tokio::time::timeout(CONFIRM_TIMEOUT, receiver).await {
            Ok(Ok(true)) => Ok(()),
            _ => Err(Error::Refused),
        }
    }

    pub fn resolve_confirmation(&self, id: Uuid, accepted: bool) {
        if let Some(sender) = lock(&self.confirmations).remove(&id) {
            let _ = sender.send(accepted);
        }
    }
}

struct Cleanup<'a> {
    engine: &'a Engine,
    id: Uuid,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        lock(&self.engine.confirmations).remove(&self.id);
        self.engine.emit(Event::ConfirmClosed(self.id));
    }
}

impl Editor {
    fn open(dir: &Path, session: u64) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let dir = dunce::canonicalize(dir)?;
        let mut project = storage::load_or_create(&dir)?;
        // Le cache a pu être vidé.
        for media in &mut project.media {
            for path in [&mut media.proxy_path, &mut media.thumbnail_path] {
                if path.as_ref().is_some_and(|p| !dir.join(p).is_file()) {
                    *path = None;
                }
            }
        }
        // Restes d'un rendu interrompu.
        let _ = std::fs::remove_dir_all(dir.join(CACHE_DIR).join("tmp"));
        Ok(Self {
            session,
            dir,
            project,
            history: History::default(),
            revision: 0,
            saved: 0,
        })
    }

    fn state(&self) -> ProjectState {
        ProjectState {
            revision: self.revision,
            dir: self.dir.clone(),
            project: self.project.clone(),
            duration: self.project.duration(),
            dirty: self.revision != self.saved,
            undo_label: self.history.undo_label(),
            redo_label: self.history.redo_label(),
            mcp_edits: self.history.mcp_count(),
        }
    }
}

fn is_clean(media: &MediaItem) -> bool {
    media.file_name().contains(denoise::SUFFIX)
}

fn transcript_file(dir: &Path, media_id: Uuid) -> PathBuf {
    dir.join(CACHE_DIR)
        .join(TRANSCRIPTS_DIR)
        .join(format!("{media_id}.json"))
}

fn read_transcript(dir: &Path, media_id: Uuid) -> Option<Transcript> {
    let json = std::fs::read(transcript_file(dir, media_id)).ok()?;
    serde_json::from_slice(&json).ok()
}

async fn save_transcript(dir: &Path, media_id: Uuid, transcript: &Transcript) -> Result<()> {
    let target = transcript_file(dir, media_id);
    tokio::fs::create_dir_all(dir.join(CACHE_DIR).join(TRANSCRIPTS_DIR)).await?;
    let partial = target.with_extension("part");
    tokio::fs::write(&partial, serde_json::to_vec(transcript)?).await?;
    tokio::fs::rename(&partial, &target).await?;
    Ok(())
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
