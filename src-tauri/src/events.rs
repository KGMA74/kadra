//! Relais des événements du moteur vers l'UI.

use std::sync::Arc;

use kadra_core::{engine::Event, Engine};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

pub async fn forward(handle: AppHandle, engine: Arc<Engine>) {
    let mut events = engine.subscribe();
    loop {
        let event = match events.recv().await {
            Ok(event) => event,
            // L'UI a raté des changements : l'état complet suffit à la resynchroniser.
            Err(RecvError::Lagged(_)) => {
                engine.emit_project();
                continue;
            }

            Err(RecvError::Closed) => return,
        };

        let sent = match event {
            Event::Project(state) => handle.emit("project-changed", state),
            Event::Job(job) => handle.emit("job-updated", job),
            Event::Journal(entry) => handle.emit("mcp-log", entry),
            Event::Confirm(request) => handle.emit("confirm-request", request),
            Event::ConfirmClosed(id) => handle.emit("confirm-closed", id),
            Event::McpActivity => handle.emit("mcp-activity", ()),
        };

        if let Err(error) = sent {
            tracing::warn!(%error, "event non transmis à l'UI");
        }
    }
}
