use std::{net::Ipv4Addr, sync::Arc};

use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    Router,
};
use kadra_core::Engine;
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::tools::KadraServer;

/// 244 bits aléatoires issus du générateur du système.
pub fn generate_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Arrête le serveur quand on l'abandonne.
#[derive(Debug)]
pub struct ServerHandle {
    port: u16,
    cancel: CancellationToken,
}

impl ServerHandle {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

struct Guard {
    engine: Arc<Engine>,
    token: String,
}

/// Démarre le serveur sur `http://127.0.0.1:{port}/mcp` (port 0 : choisi par l'OS).
pub async fn serve(engine: Arc<Engine>, port: u16, token: String) -> std::io::Result<ServerHandle> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let port = listener.local_addr()?.port();
    let cancel = CancellationToken::new();

    // Hôtes : boucle locale seulement (valeur par défaut de rmcp). Origines : aucune,
    // un site web ouvert dans le navigateur n'a rien à faire ici.
    let config = StreamableHttpServerConfig::default()
        .enforce_origin_validation()
        .with_cancellation_token(cancel.child_token());
    let guard = Arc::new(Guard {
        engine: Arc::clone(&engine),
        token,
    });
    let service = StreamableHttpService::new(
        move || Ok(KadraServer::new(Arc::clone(&engine))),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    let app = Router::new()
        .nest_service("/mcp", service)
        .layer(middleware::from_fn_with_state(guard, authorize));

    let shutdown = cancel.clone();
    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(shutdown.cancelled_owned());
        if let Err(error) = server.await {
            tracing::error!(%error, "le serveur MCP s'est arrêté");
        }
    });
    Ok(ServerHandle { port, cancel })
}

async fn authorize(State(guard): State<Arc<Guard>>, request: Request, next: Next) -> Response {
    let authorized = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|token| token.as_bytes().ct_eq(guard.token.as_bytes()).into());
    if !authorized {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
        )
            .into_response();
    }
    guard.engine.mcp_activity();
    next.run(request).await
}
