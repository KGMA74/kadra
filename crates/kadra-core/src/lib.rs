//! Cœur de Kadra : modèle, commandes d'édition et rendu, sans dépendance Tauri.

pub mod analysis;
pub mod command;
pub mod engine;
pub mod error;
pub mod ffmpeg;
pub mod intent;
pub mod jobs;
pub mod model;
pub mod paths;
pub mod render;
pub mod storage;

pub use engine::Engine;
pub use error::{Error, Result};
