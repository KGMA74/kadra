use uuid::Uuid;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("clip introuvable : {0}")]
    ClipNotFound(Uuid),
    #[error("piste introuvable : {0}")]
    TrackNotFound(Uuid),
    #[error("média introuvable : {0}")]
    MediaNotFound(Uuid),
    #[error("repère introuvable : {0}")]
    MarkerNotFound(Uuid),
    #[error("tâche introuvable : {0}")]
    JobNotFound(Uuid),
    #[error("la piste « {0} » est verrouillée")]
    TrackLocked(String),
    #[error("{0}")]
    Invalid(String),
    #[error("accès refusé hors du dossier du projet : {0}")]
    PathForbidden(String),
    #[error("ce projet est déjà ouvert dans une autre fenêtre de Kadra")]
    AlreadyOpen,
    #[error("rien à annuler")]
    NothingToUndo,
    #[error("rien à rétablir")]
    NothingToRedo,
    #[error("ffmpeg : {0}")]
    Ffmpeg(String),
    #[error("transcription : {0}")]
    Whisper(String),
    #[error("opération annulée")]
    Cancelled,
    #[error("l'utilisateur a refusé l'opération, ou n'a pas répondu à temps")]
    Refused,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("fichier de projet illisible : {0}")]
    Json(#[from] serde_json::Error),
}

impl Error {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}
