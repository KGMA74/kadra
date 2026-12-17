//! Serveur MCP de Kadra : Streamable HTTP sur 127.0.0.1, protégé par un jeton.

mod args;
mod compact;
mod http;
mod prompts;
pub mod skills;
mod tools;

pub use http::{generate_token, serve, ServerHandle};
