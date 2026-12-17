//! Cœur de Kadra : modèle, commandes d'édition et rendu, sans dépendance Tauri.

pub mod align;
pub mod analysis;
pub mod command;
mod denoise;
pub mod easing;
pub mod engine;
pub mod error;
pub mod ffmpeg;
pub mod fonts;
pub mod intent;
pub mod jobs;
pub mod model;
pub mod paths;
pub mod render;
pub mod review;
pub mod scene;
pub mod speech;
pub mod storage;
pub mod styles;
pub mod synth;
pub mod template;
pub mod touched;
pub mod transcribe;

pub use engine::Engine;
pub use error::{Error, Result};
