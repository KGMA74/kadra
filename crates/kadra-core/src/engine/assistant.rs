//! Ce qui concerne Claude : journal et demandes d'accord.

use super::*;

impl Engine {
    /// `clips` : ce que l'appel a créé ou modifié.
    pub fn log(&self, tool: &str, summary: String, ok: bool, edit: bool, clips: Vec<Uuid>) {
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
            clips,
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

        self.ask(title, detail, true).await
    }

    /// Pose la question à l'utilisateur, quel que soit son réglage.
    pub(super) async fn ask(
        &self,
        title: String,
        detail: String,
        can_always_accept: bool,
    ) -> Result<()> {
        let id = Uuid::new_v4();
        let (sender, receiver) = oneshot::channel();
        lock(&self.confirmations).insert(id, sender);
        // Retire la demande même si l'appelant abandonne.
        let _cleanup = Cleanup { engine: self, id };
        self.emit(Event::Confirm(ConfirmRequest {
            id,
            title,
            detail,
            can_always_accept,
        }));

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
