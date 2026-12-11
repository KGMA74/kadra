// Pas de console à côté de l'app en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat;
mod commands;
mod events;
mod mcp;
mod settings;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use kadra_core::{ffmpeg::Ffmpeg, Engine};
use tauri::{AppHandle, Manager, RunEvent};

use crate::{
    mcp::Mcp,
    settings::{Settings, SettingsStore},
};

pub struct App {
    pub engine: Arc<Engine>,
    pub settings: SettingsStore,
    pub mcp: Mcp,
    pub chat: chat::Chat,

    /// Problème survenu au démarrage, à montrer dans l'UI.
    pub startup_error: Option<String>,
}

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    let app = tauri::Builder::default()
        // En premier : une deuxième fenêtre s'arrête là et montre celle qui est ouverte.
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = tauri::async_runtime::block_on(start(app.handle()))?;
            app.manage(state);
            tauri::async_runtime::spawn(mcp::retry(app.handle().clone()));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::edit,
            commands::edit_batch,
            commands::undo,
            commands::redo,
            commands::undo_mcp,
            commands::import_media,
            commands::add_media,
            commands::add_recording,
            commands::generate_sound,
            commands::list_shorts,
            commands::open_short,
            commands::open_parent,
            commands::chat_send,
            commands::chat_stop,
            commands::chat_reset,
            commands::pick_media,
            commands::pick_project,
            commands::save_project,
            commands::speech,
            commands::transcribe_timeline,
            commands::caption_timeline,
            commands::clean_timeline,
            commands::cut_silences,
            commands::export,
            commands::list_jobs,
            commands::cancel_job,
            commands::reveal,
            commands::open_folder,
            commands::waveform,
            commands::filmstrip,
            commands::mcp_journal,
            commands::mcp_info,
            commands::set_mcp_port,
            commands::regenerate_mcp_token,
            commands::set_auto_accept,
            commands::resolve_confirmation,
        ])
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(on_event),
        Err(error) => {
            tracing::error!(%error, "démarrage impossible");
            std::process::exit(1);
        }
    }
}

/// Dernière sauvegarde avant de quitter.
fn on_event(handle: &AppHandle, event: RunEvent) {
    if let RunEvent::Exit = event {
        let engine = Arc::clone(&handle.state::<App>().engine);
        engine.jobs().cancel_all();

        if let Err(error) = tauri::async_runtime::block_on(engine.save()) {
            tracing::error!(%error, "dernière sauvegarde impossible");
        }
    }
}

async fn start(handle: &AppHandle) -> anyhow::Result<App> {
    let tools = sidecar_dirs();
    let ffmpeg = Ffmpeg::discover(&tools)?;
    let settings = SettingsStore::load(handle.path().app_config_dir()?);
    let projects = handle.path().document_dir()?.join("Kadra");
    // `kadra <dossier>` ouvre ce projet, sans changer celui du prochain démarrage.
    let (engine, startup_error) = match std::env::args_os().nth(1) {
        Some(dir) => (Engine::new(ffmpeg, &tools, Path::new(&dir))?, None),
        None => {
            let last = settings.get().last_project;
            let opened = open_last_project(ffmpeg, &tools, last, &projects)?;
            settings.update(|s| s.last_project = Some(opened.0.dir()));
            opened
        }
    };

    allow_preview(handle, &engine.dir());
    tokio::spawn(events::forward(handle.clone(), Arc::clone(&engine)));
    tokio::spawn(Arc::clone(&engine).autosave());
    engine.derive_missing();

    let Settings {
        mcp_port,
        mcp_token,
        auto_accept,
        ..
    } = settings.get();
    engine.set_auto_accept(auto_accept);
    // Un jeton trop court viendrait d'un fichier modifié à la main.
    let token = mcp_token.filter(|t| t.len() >= 32).unwrap_or_else(|| {
        let token = kadra_mcp::generate_token();
        settings.update(|s| s.mcp_token = Some(token.clone()));
        token
    });

    let mcp = Mcp::start(Arc::clone(&engine), mcp_port, token).await;
    Ok(App {
        engine,
        settings,
        mcp,
        chat: chat::Chat::default(),
        startup_error,
    })
}

/// Les sidecars sont à côté de l'exécutable, ou dans `binaries/` en développement.
fn sidecar_dirs() -> Vec<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));

    let mut dirs: Vec<PathBuf> = exe_dir.into_iter().collect();
    if cfg!(debug_assertions) {
        dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries"));
    }

    dirs
}

/// Un projet illisible n'est jamais écrasé : on en ouvre un autre et on le signale.
fn open_last_project(
    ffmpeg: Ffmpeg,
    tools: &[PathBuf],
    last: Option<PathBuf>,
    projects: &Path,
) -> anyhow::Result<(Arc<Engine>, Option<String>)> {
    let mut problem = None;
    let candidates = last
        .filter(|dir| dir.is_dir())
        .into_iter()
        .chain([projects.join("Mon short")])
        .chain((2..50).map(|n| projects.join(format!("Mon short {n}"))));

    for dir in candidates {
        match Engine::new(ffmpeg.clone(), tools, &dir) {
            Ok(engine) => return Ok((engine, problem)),
            Err(error) => {
                tracing::error!(%error, dir = %dir.display(), "projet illisible");
                problem.get_or_insert_with(|| {
                    format!("Impossible d'ouvrir {} : {error}", dir.display())
                });
            }
        }
    }

    let problem = problem.unwrap_or_else(|| "aucun dossier de projet utilisable".into());
    Err(anyhow::Error::msg(problem))
}

/// Autorise la webview à lire les proxies et vignettes du projet, et rien d'autre.
pub fn allow_preview(handle: &AppHandle, project_dir: &Path) {
    let cache = project_dir.join(kadra_core::storage::CACHE_DIR);
    let result = std::fs::create_dir_all(&cache)
        .map_err(tauri::Error::from)
        .and_then(|()| handle.asset_protocol_scope().allow_directory(&cache, true));

    if let Err(error) = result {
        tracing::error!(%error, "aperçu indisponible");
    }
}
