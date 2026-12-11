//! Cycle de vie du serveur MCP.

use std::sync::{Arc, Mutex, PoisonError};

use kadra_core::Engine;
use kadra_mcp::{generate_token, serve, ServerHandle};
use serde::Serialize;

pub struct Mcp {
    engine: Arc<Engine>,
    /// Nouveau à chaque démarrage de l'application.
    token: String,
    server: Mutex<Server>,
}

struct Server {
    port: u16,
    running: Result<ServerHandle, String>,
}

#[derive(Debug, Serialize)]
pub struct McpInfo {
    pub port: u16,
    pub url: String,
    pub token: String,
    pub error: Option<String>,
}

impl Mcp {
    pub async fn start(engine: Arc<Engine>, port: u16) -> Self {
        let token = generate_token();
        let running = listen(&engine, port, &token).await;
        Self {
            engine,
            token,
            server: Mutex::new(Server { port, running }),
        }
    }

    /// Change de port. L'ancien serveur n'est arrêté que si le nouveau démarre.
    pub async fn set_port(&self, port: u16) -> Result<(), String> {
        {
            let server = self.lock();
            if server.port == port && server.running.is_ok() {
                return Ok(());
            }
        }
        let handle = listen(&self.engine, port, &self.token).await?;
        *self.lock() = Server {
            port,
            running: Ok(handle),
        };
        Ok(())
    }

    pub fn info(&self) -> McpInfo {
        let server = self.lock();
        let port = server
            .running
            .as_ref()
            .map_or(server.port, ServerHandle::port);
        McpInfo {
            port,
            url: format!("http://127.0.0.1:{port}/mcp"),
            token: self.token.clone(),
            error: server.running.as_ref().err().cloned(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Server> {
        self.server.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

async fn listen(engine: &Arc<Engine>, port: u16, token: &str) -> Result<ServerHandle, String> {
    serve(Arc::clone(engine), port, token.to_owned())
        .await
        .map_err(|error| format!("Le port {port} n'est pas disponible : {error}"))
}
