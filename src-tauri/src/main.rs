// Pas de console à côté de l'app en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat;
mod commands;
mod events;
mod mcp;
mod settings;
mod skills;
mod splash;
mod update;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use kadra_core::{ffmpeg::Ffmpeg, template::Templates, Engine};
use tauri::{webview::PageLoadEvent, AppHandle, Manager, RunEvent};

use crate::{
    mcp::Mcp,
    settings::{Settings, SettingsStore},
};

pub struct App {
    pub engine: Arc<Engine>,
    pub settings: SettingsStore,
    pub mcp: Mcp,
    pub chat: chat::Chat,
    pub templates: Templates,

    /// Problème survenu au démarrage, à montrer dans l'UI.
    pub startup_error: Option<String>,
}

fn main() {
    let launched = std::time::Instant::now();

    // Le plugin de mise à jour compile reqwest sans fournisseur de chiffrement : sans
    // celui-ci, sa première requête HTTPS paniquerait.
    // ring est déjà compilé (rustls) ; aws-lc-rs demanderait cmake et NASM pour construire.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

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
        .on_page_load(|webview, payload| {
            tracing::info!(event = ?payload.event(), "page");
            // La fenêtre, cachée au lancement, apparaît avec sa page.
            if payload.event() == PageLoadEvent::Finished {
                reveal(webview.window());
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Pending::default())
        .setup(|app| {
            let begin = std::time::Instant::now();
            tracing::info!("setup : début");
            let state = tauri::async_runtime::block_on(start(app.handle()))?;
            tracing::info!(ms = begin.elapsed().as_millis() as u64, "setup : fin");
            app.manage(state);
            tauri::async_runtime::spawn(mcp::retry(app.handle().clone()));

            // Si la page ne se charge jamais, la fenêtre doit quand même apparaître.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                if let Some(window) = handle.get_webview_window("main") {
                    reveal(window.as_ref().window());
                }
            });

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
            commands::create_scene,
            commands::update_scene,
            commands::scene_reel,
            commands::scene_themes,
            commands::list_shorts,
            commands::open_short,
            commands::open_parent,
            commands::chat_send,
            commands::chat_stop,
            commands::chat_reset,
            commands::pick_media,
            commands::pick_project,
            commands::open_publish_site,
            update::check_update,
            update::install_update,
            commands::list_templates,
            commands::save_template,
            commands::remove_template,
            commands::new_from_template,
            commands::save_project,
            commands::speech,
            commands::transcribe_timeline,
            commands::caption_timeline,
            commands::reword,
            commands::delete_media,
            commands::analyze_mix,
            commands::review_edit,
            commands::set_finish,
            skills::skill_proposals,
            skills::measure_skill_proposal,
            skills::accept_skill_proposal,
            skills::refuse_skill_proposal,
            skills::export_skills,
            skills::open_bench,
            commands::redo_captions,
            commands::caption_styles,
            commands::save_caption_style,
            commands::remove_caption_style,
            commands::restyle_captions,
            commands::clear_captions,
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

    tracing::info!(
        ms = launched.elapsed().as_millis() as u64,
        "application construite"
    );

    match app {
        Ok(app) => {
            splash::show();
            app.run(on_event)
        }
        Err(error) => {
            tracing::error!(%error, "démarrage impossible");
            std::process::exit(1);
        }
    }
}

fn reveal(window: tauri::Window) {
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
        let _ = window.set_focus();
    }
    splash::close();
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
    let tools = sidecar_dirs(handle);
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

    engine.set_projects_dir(projects);
    engine.set_styles_file(handle.path().app_data_dir()?.join("caption-styles.json"));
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
        templates: Templates::new(handle.path().app_data_dir()?.join("templates")),
        startup_error,
    })
}

/// Les sidecars sont à côté de l'exécutable, ou dans `binaries/` en développement. whisper
/// et les instruments sont des ressources : sous macOS et Linux, elles sont rangées ailleurs.
fn sidecar_dirs(handle: &AppHandle) -> Vec<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));

    let mut dirs: Vec<PathBuf> = exe_dir.into_iter().collect();
    dirs.extend(handle.path().resource_dir().ok());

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
