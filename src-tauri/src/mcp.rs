//! Cycle de vie du serveur MCP.

use std::sync::{Arc, Mutex, PoisonError};

use kadra_core::Engine;
use kadra_mcp::{generate_token, serve, ServerHandle};
use serde::Serialize;

pub struct Mcp {
    engine: Arc<Engine>,
    server: Mutex<Server>,
}

struct Server {
    port: u16,
    token: String,
    running: Result<ServerHandle, String>,
}

#[derive(Debug, Serialize)]
pub struct McpInfo {
    pub port: u16,
    pub url: String,
    pub token: String,
    pub error: Option<String>,
    pub auto_accept: bool,
}

impl Mcp {
    pub async fn start(engine: Arc<Engine>, port: u16, token: String) -> Self {
        let running = listen(&engine, port, &token).await;
        let server = Mutex::new(Server {
            port,
            token,
            running,
        });

        Self { engine, server }
    }

    /// Change de port. L'ancien serveur n'est arrêté que si le nouveau démarre.
    pub async fn set_port(&self, port: u16) -> Result<(), String> {
        let token = {
            let server = self.lock();
            if server.port == port && server.running.is_ok() {
                return Ok(());
            }

            server.token.clone()
        };

        let handle = listen(&self.engine, port, &token).await?;
        let mut server = self.lock();
        // Le jeton a pu changer pendant le démarrage.
        handle.set_token(server.token.clone());
        server.port = port;
        server.running = Ok(handle);

        Ok(())
    }

    /// Nouveau jeton, effectif tout de suite.
    pub fn regenerate_token(&self) -> String {
        let token = generate_token();
        let mut server = self.lock();
        server.token.clone_from(&token);

        if let Ok(handle) = &server.running {
            handle.set_token(token.clone());
        }

        token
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
            token: server.token.clone(),
            error: server.running.as_ref().err().cloned(),
            auto_accept: self.engine.auto_accept(),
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
