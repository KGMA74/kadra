//! Moteur partagé par l'UI et le serveur MCP : il détient le projet, seule source
//! de vérité, et publie chaque changement.

mod assistant;
mod corrections;
mod finish;
mod looks;
mod media;
mod output;
mod pictures;
mod projects;
mod proofread;
mod requests;
mod review;
mod scenes;
mod shorts;
mod visuals;
mod voice;
mod words;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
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
    ffmpeg::{has_extension, keeps_alpha, Ffmpeg, MediaInfo},
    intent::{self, BatchOutcome, EditIntent, EditOutcome, TextPatch, TimeRange},
    jobs::{Job, JobKind, JobStatus, Jobs},
    model::{file_name, MediaItem, Project, SceneRecipe, TextStyle, TrackRole},
    paths,
    render::{self, mix::MixReport, Quality},
    speech::{self, CaptionLimits, Finding},
    storage::{self, CACHE_DIR, EXPORT_DIR, MEDIA_DIR, TRANSCRIPTS_DIR},
    styles, touched,
    transcribe::{Hints, Transcript, Whisper, Word},
    Error, Result,
};

pub use looks::SavedStyle;
pub use media::EXTENSIONS;
pub use projects::{NewProject, ProjectInfo};
pub use proofread::{Reworded, Rewording};
pub use review::{BenchScore, BENCH_DIR, LIMITS_FILE};
pub use scenes::{SceneChange, SceneMade, SceneOrder, ThemeChoice};
pub use shorts::{ShortProject, ShortSpec, SHORTS_DIR};
pub use visuals::Filmstrip;
pub use words::{Corrections, Replacement, Speech, WordEdit, WordSource};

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

    /// Clips créés ou modifiés, que l'interface met en évidence.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfirmRequest {
    pub id: Uuid,
    pub title: String,
    pub detail: String,

    /// L'utilisateur peut répondre « oui » une fois pour toutes.
    pub can_always_accept: bool,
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

    /// Empêche une autre fenêtre d'ouvrir le même projet.
    _lock: std::fs::File,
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

    /// Où ranger les projets que Claude crée.
    projects_dir: OnceLock<PathBuf>,

    /// Styles de sous-titres gardés d'un projet à l'autre.
    styles_file: OnceLock<PathBuf>,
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

fn track_ids(project: &Project) -> Vec<Uuid> {
    project.tracks.iter().map(|t| t.id).collect()
}

/// Pistes apparues depuis `before` : Claude en a besoin pour y poser des clips.
fn new_tracks(project: &Project, before: &[Uuid]) -> Vec<Uuid> {
    project
        .tracks
        .iter()
        .map(|t| t.id)
        .filter(|id| !before.contains(id))
        .collect()
}

impl Engine {
    pub fn new(ffmpeg: Ffmpeg, tool_dirs: &[PathBuf], dir: &Path) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            ffmpeg,
            tool_dirs: tool_dirs.to_vec(),
            projects_dir: OnceLock::new(),
            styles_file: OnceLock::new(),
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
        std::fs::create_dir_all(dir)?;
        if dunce::canonicalize(dir)? == self.dir() {
            return Ok(());
        }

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
            let before = track_ids(&editor.project);
            let markers: Vec<Uuid> = editor.project.markers.iter().map(|m| m.id).collect();
            let replaced = match intent {
                EditIntent::ReplaceRange { start, end, .. } => {
                    Some(((start, end), editor.project.clone()))
                }
                _ => None,
            };

            let (command, clip_id) = intent.into_command(&editor.project)?;
            let label = editor
                .history
                .execute(&mut editor.project, command, origin)?;

            let touched = replaced
                .map(|(range, old)| touched::compare(&old, &editor.project, range, clip_id));

            Ok(EditOutcome {
                label,
                clip_id,
                touched,
                track_id: new_tracks(&editor.project, &before).first().copied(),
                marker_id: editor
                    .project
                    .markers
                    .iter()
                    .map(|m| m.id)
                    .find(|id| !markers.contains(id)),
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
            let before = track_ids(&editor.project);
            let (batch, clip_ids) = intent::build_batch(&editor.project, actions, label)?;
            let label = editor
                .history
                .execute(&mut editor.project, Box::new(batch), origin)?;

            Ok(BatchOutcome {
                label,
                clip_ids,
                track_ids: new_tracks(&editor.project, &before),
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
}

impl Editor {
    fn open(dir: &Path, session: u64) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let dir = dunce::canonicalize(dir)?;
        let lock = storage::lock(&dir)?;
        let mut project = storage::load_or_create(&dir)?;
        // Le cache a pu être vidé.
        for media in &mut project.media {
            // Les anciens aperçus, en JPEG, perdaient la transparence.
            let opaque = |p: &PathBuf| p.extension().is_some_and(|e| e == "jpg");
            if media.still
                && keeps_alpha(&media.path)
                && media.proxy_path.as_ref().is_some_and(opaque)
            {
                media.proxy_path = None;
            }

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
            _lock: lock,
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
