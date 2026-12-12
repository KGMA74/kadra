//! Mises à jour : Kadra lit `latest.json` sur la dernière release GitHub, signée avec la
//! clé dont la partie publique est dans `tauri.conf.json`. Rien ne s'installe sans un clic.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{commands::Reply, App};

/// Mise à jour trouvée, gardée jusqu'à ce que l'utilisateur l'installe.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

/// Version plus récente publiée, s'il y en a une. Hors ligne ou sans release : rien.
#[tauri::command]
pub async fn check_update(
    handle: AppHandle,
    pending: State<'_, Pending>,
) -> Reply<Option<UpdateInfo>> {
    // Les versions de développement ne se remplacent pas par une release.
    if cfg!(debug_assertions) {
        return Ok(None);
    }

    let found = match handle.updater()?.check().await {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!(%error, "mises à jour : vérification impossible");
            return Ok(None);
        }
    };

    let info = found.as_ref().map(|update| UpdateInfo {
        version: update.version.clone(),
        notes: update.body.clone(),
    });

    *pending.0.lock().map_err(|_| "verrou empoisonné")? = found;
    Ok(info)
}

/// Télécharge, installe et redémarre. La progression part dans `update-progress`, de 0 à 1.
#[tauri::command]
pub async fn install_update(handle: AppHandle, pending: State<'_, Pending>) -> Reply<()> {
    let update = pending
        .0
        .lock()
        .map_err(|_| "verrou empoisonné")?
        .take()
        .ok_or("aucune mise à jour à installer")?;

    // L'installeur ferme Kadra : le projet doit être enregistré avant.
    handle.state::<App>().engine.save().await?;

    let mut received = 0usize;
    let progress = handle.clone();
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk;
                if let Some(total) = total.filter(|t| *t > 0) {
                    let _ = progress.emit("update-progress", received as f64 / total as f64);
                }
            },
            || tracing::info!("mise à jour téléchargée"),
        )
        .await?;

    handle.restart()
}
