//! Réglages de l'application (hors projet).

use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub last_project: Option<PathBuf>,
    pub mcp_port: u16,

    /// Gardé d'un lancement à l'autre, pour ne pas avoir à reconnecter Claude.
    pub mcp_token: Option<String>,

    /// Ne plus confirmer ce que demande Claude : imports du dossier du projet, exports,
    /// changements de projet.
    pub auto_accept: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_project: None,
            mcp_port: 7717,
            mcp_token: None,
            auto_accept: false,
        }
    }
}

pub struct SettingsStore {
    dir: PathBuf,
    settings: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(dir: PathBuf) -> Self {
        let settings = std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();

        Self {
            dir,
            settings: Mutex::new(settings),
        }
    }

    pub fn get(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn update(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.settings.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut settings);

        let result = std::fs::create_dir_all(&self.dir).and_then(|()| {
            let json = serde_json::to_vec_pretty(&*settings)?;
            std::fs::write(self.dir.join(FILE), json)
        });

        if let Err(error) = result {
            tracing::error!(%error, "réglages non enregistrés");
        }
    }
}
