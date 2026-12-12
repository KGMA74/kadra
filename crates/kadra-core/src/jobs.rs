//! Tâches longues : copies, proxies, aperçus et exports.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Import,
    Proxy,
    Preview,
    Export,
    Transcribe,
    Clean,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub id: Uuid,
    pub kind: JobKind,
    pub label: String,
    pub status: JobStatus,

    /// De 0 à 1.
    pub progress: f64,
    pub output: Option<PathBuf>,

    /// Média créé par la tâche.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<Uuid>,
    pub error: Option<String>,
    #[serde(skip)]
    order: u64,
}

type Entries = HashMap<Uuid, (Job, CancellationToken)>;

#[derive(Default)]
pub struct Jobs {
    entries: Mutex<Entries>,
}

impl Jobs {
    fn lock(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn start(&self, kind: JobKind, label: String) -> (Job, CancellationToken) {
        let mut entries = self.lock();
        let job = Job {
            id: Uuid::new_v4(),
            kind,
            label,
            status: JobStatus::Running,
            progress: 0.0,
            output: None,
            media_id: None,
            error: None,
            order: entries.len() as u64,
        };

        let token = CancellationToken::new();
        entries.insert(job.id, (job.clone(), token.clone()));

        (job, token)
    }

    /// Retourne la tâche si l'avancement affiché (au pour cent) a changé.
    pub fn progress(&self, id: Uuid, progress: f64) -> Option<Job> {
        let mut entries = self.lock();
        let (job, _) = entries.get_mut(&id)?;
        let changed = (job.progress * 100.0) as u32 != (progress * 100.0) as u32;
        job.progress = progress;
        changed.then(|| job.clone())
    }

    /// Note le média que la tâche vient de créer.
    pub fn created(&self, id: Uuid, media_id: Uuid) {
        if let Some((job, _)) = self.lock().get_mut(&id) {
            job.media_id = Some(media_id);
        }
    }

    pub fn finish(&self, id: Uuid, result: Result<Option<PathBuf>>) -> Option<Job> {
        let mut entries = self.lock();
        let (job, _) = entries.get_mut(&id)?;

        match result {
            Ok(output) => {
                job.status = JobStatus::Done;
                job.progress = 1.0;
                job.output = output;
            }

            Err(Error::Cancelled) => job.status = JobStatus::Cancelled,
            Err(error) => {
                job.status = JobStatus::Failed;
                job.error = Some(error.to_string());
            }
        }

        Some(job.clone())
    }

    pub fn get(&self, id: Uuid) -> Result<Job> {
        self.lock()
            .get(&id)
            .map(|(j, _)| j.clone())
            .ok_or(Error::JobNotFound(id))
    }

    /// Par ordre de création.
    pub fn list(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self.lock().values().map(|(j, _)| j.clone()).collect();
        jobs.sort_by_key(|j| j.order);
        jobs
    }

    pub fn cancel(&self, id: Uuid) -> Result<()> {
        let entries = self.lock();
        let (_, token) = entries.get(&id).ok_or(Error::JobNotFound(id))?;
        token.cancel();

        Ok(())
    }

    pub fn cancel_all(&self) {
        self.lock().values().for_each(|(_, token)| token.cancel());
    }

    pub fn is_running(&self, kind: JobKind, label: &str) -> bool {
        self.lock()
            .values()
            .any(|(j, _)| j.kind == kind && j.label == label && j.status == JobStatus::Running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle() {
        let jobs = Jobs::default();
        let (job, token) = jobs.start(JobKind::Export, "a".into());
        assert!(jobs.progress(job.id, 0.5).is_some());
        assert!(jobs.progress(job.id, 0.501).is_none());
        assert!(jobs.is_running(JobKind::Export, "a"));
        jobs.cancel(job.id).unwrap();
        assert!(token.is_cancelled());
        jobs.finish(job.id, Err(Error::Cancelled));
        assert_eq!(jobs.get(job.id).unwrap().status, JobStatus::Cancelled);
        let (other, _) = jobs.start(JobKind::Proxy, "b".into());
        assert_eq!(jobs.list().last().map(|j| j.id), Some(other.id));
    }
}
