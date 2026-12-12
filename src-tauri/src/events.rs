//! Relais des événements du moteur vers l'UI.

use std::sync::Arc;

use kadra_core::{engine::Event, Engine};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::broadcast::error::RecvError;

use crate::{allow_preview, App};

pub async fn forward(handle: AppHandle, engine: Arc<Engine>) {
    let mut events = engine.subscribe();
    let mut dir = engine.dir();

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

        // L'utilisateur ou Claude a changé de projet : l'aperçu doit pouvoir lire ses images
        // avant que l'interface les demande.
        if let Event::Project(state) = &event {
            if state.dir != dir {
                dir.clone_from(&state.dir);
                allow_preview(&handle, &dir);

                if let Some(app) = handle.try_state::<App>() {
                    app.settings.update(|s| s.last_project = Some(dir.clone()));
                }
            }
        }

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
