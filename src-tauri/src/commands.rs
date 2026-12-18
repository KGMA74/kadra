//! Commandes appelées par l'UI. Elles transmettent des intentions au moteur.

use std::path::PathBuf;

use kadra_core::{
    command::Origin,
    engine::{
        Filmstrip, JournalEntry, ProjectState, Reworded, Rewording, SavedStyle, SceneChange,
        SceneMade, SceneOrder, ShortProject, Speech, UndoMcp,
    },
    intent::{BatchOutcome, EditIntent, EditOutcome, TextPatch},
    jobs::Job,
    model::{Finish, MediaItem, TextStyle},
    render::{mix::MixReport, room::Room, ExportOptions, Quality},
    review::Report,
    speech::CaptionLimits,
    synth::Sound,
    template::{self, Lang, TemplateInfo},
    transcribe::Hints,
};

use serde::Serialize;
use serde_json::Value;
use tauri::{ipc::Response, AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::{mcp::McpInfo, App};

/// Message d'erreur affiché tel quel.
#[derive(Debug, Serialize)]
pub struct UiError(String);

impl<E: std::fmt::Display> From<E> for UiError {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

pub type Reply<T> = Result<T, UiError>;

#[derive(Serialize)]
pub struct Startup {
    state: ProjectState,
    error: Option<String>,
}

#[tauri::command]
pub async fn get_state(app: State<'_, App>) -> Reply<Startup> {
    Ok(Startup {
        state: app.engine.state(),
        error: app.startup_error.clone(),
    })
}

#[tauri::command]
pub async fn edit(app: State<'_, App>, intent: EditIntent) -> Reply<EditOutcome> {
    Ok(app.engine.edit(intent, Origin::Ui)?)
}

/// Plusieurs modifications d'un coup, annulées ensemble.
#[tauri::command]
pub async fn edit_batch(
    app: State<'_, App>,
    actions: Vec<Value>,
    label: String,
) -> Reply<BatchOutcome> {
    Ok(app.engine.edit_batch(actions, Some(label), Origin::Ui)?)
}

#[tauri::command]
pub async fn undo(app: State<'_, App>) -> Reply<String> {
    Ok(app.engine.undo()?)
}

#[tauri::command]
pub async fn redo(app: State<'_, App>) -> Reply<String> {
    Ok(app.engine.redo()?)
}

#[tauri::command]
pub async fn undo_mcp(app: State<'_, App>) -> Reply<UndoMcp> {
    Ok(app.engine.undo_mcp()?)
}

#[tauri::command]
pub async fn import_media(app: State<'_, App>, path: PathBuf) -> Reply<MediaItem> {
    Ok(app.engine.import_media(&path, Origin::Ui).await?)
}

/// Ajoute un fichier créé par l'interface. Son nom est dans l'en-tête `name`.
#[tauri::command]
pub async fn add_media(app: State<'_, App>, request: tauri::ipc::Request<'_>) -> Reply<MediaItem> {
    let name = request.headers().get("name").and_then(|n| n.to_str().ok());

    match (request.body(), name) {
        (tauri::ipc::InvokeBody::Raw(bytes), Some(name)) => {
            Ok(app.engine.add_media(name, bytes).await?)
        }
        _ => Err("fichier illisible".into()),
    }
}

/// Retire un média, ses clips, et met son fichier à la corbeille.
#[tauri::command]
pub async fn delete_media(app: State<'_, App>, id: Uuid) -> Reply<EditOutcome> {
    Ok(app.engine.delete_media(id).await?)
}

/// Niveaux de la voix et de la musique, tels que l'export les mélange.
#[tauri::command]
pub async fn analyze_mix(app: State<'_, App>) -> Reply<MixReport> {
    Ok(app.engine.analyze_mix().await?)
}

/// Finition du projet (absente : aucune), puis ses whooshs refaits. Retourne leur nombre.
#[tauri::command]
pub async fn set_finish(app: State<'_, App>, finish: Option<Finish>) -> Reply<usize> {
    let setting = finish.map_or(Value::Bool(false), |f| serde_json::json!(f));
    let intent = serde_json::json!({ "type": "set_project", "finish": setting });
    let intent: EditIntent =
        serde_json::from_value(intent).map_err(|e| kadra_core::Error::invalid(e.to_string()))?;
    app.engine.edit(intent, Origin::Ui)?;
    Ok(app.engine.sync_whooshes(Origin::Ui).await?)
}

/// Vérification du montage avant l'export.
#[tauri::command]
pub async fn review_edit(app: State<'_, App>) -> Reply<Report> {
    Ok(app.engine.review_edit().await?)
}

/// Message pour Claude ; la réponse arrive en événements `chat-event`.
#[tauri::command]
pub fn chat_send(handle: AppHandle, app: State<'_, App>, text: String) -> Reply<()> {
    crate::chat::send(&handle, &app, &text).map_err(Into::into)
}

#[tauri::command]
pub fn chat_stop(app: State<'_, App>) {
    app.chat.stop();
}

/// Nouvelle conversation.
#[tauri::command]
pub fn chat_reset(app: State<'_, App>) {
    app.chat.reset();
}

/// Fabrique un bruitage ou une musique.
#[tauri::command]
pub async fn generate_sound(app: State<'_, App>, sound: Sound) -> Reply<MediaItem> {
    Ok(app.engine.add_sound(sound).await?)
}

/// Dessine une scène animée et la pose sur la timeline.
#[tauri::command]
pub async fn create_scene(
    app: State<'_, App>,
    name: String,
    order: SceneOrder,
) -> Reply<SceneMade> {
    Ok(app.engine.create_scene(&name, order, Origin::Ui).await?)
}

/// Redessine une scène déjà posée, à la même place.
#[tauri::command]
pub async fn update_scene(
    app: State<'_, App>,
    clip_id: Uuid,
    change: SceneChange,
) -> Reply<SceneMade> {
    Ok(app.engine.update_scene(clip_id, change, Origin::Ui).await?)
}

/// La même scène en petit, pour la voir bouger avant de l'ajouter.
#[tauri::command]
pub async fn scene_reel(app: State<'_, App>, order: SceneOrder) -> Reply<Response> {
    Ok(Response::new(app.engine.scene_reel(&order).await?))
}

/// Noms des thèmes enregistrés.
#[tauri::command]
pub async fn scene_themes(app: State<'_, App>) -> Reply<Vec<String>> {
    let themes = app.engine.scene_themes()?;
    Ok(themes.into_iter().map(|theme| theme.name).collect())
}

/// Ajoute un enregistrement du micro.
#[tauri::command]
pub async fn add_recording(
    app: State<'_, App>,
    request: tauri::ipc::Request<'_>,
) -> Reply<MediaItem> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(app.engine.add_recording(bytes).await?),
        _ => Err("enregistrement illisible".into()),
    }
}

/// Choix de fichiers à importer.
#[tauri::command]
pub async fn pick_media(handle: AppHandle) -> Reply<Vec<PathBuf>> {
    let (sender, receiver) = oneshot::channel();
    handle
        .dialog()
        .file()
        .add_filter("Vidéo, son et images", &kadra_core::engine::EXTENSIONS)
        .pick_files(move |files| {
            let _ = sender.send(files.unwrap_or_default());
        });
    let files = receiver.await?;
    Ok(files
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .collect())
}

/// Ouvre le projet d'un dossier choisi, ou l'y crée. Faux si l'utilisateur renonce.
#[tauri::command]
pub async fn pick_project(handle: AppHandle, app: State<'_, App>) -> Reply<bool> {
    let (sender, receiver) = oneshot::channel();
    handle.dialog().file().pick_folder(move |folder| {
        let _ = sender.send(folder);
    });

    let Some(folder) = receiver.await? else {
        return Ok(false);
    };

    app.engine.open_project(&folder.into_path()?).await?;
    Ok(true)
}

#[tauri::command]
pub fn list_templates(app: State<'_, App>, lang: Lang) -> Vec<TemplateInfo> {
    app.templates.list(lang)
}

/// Enregistre le projet ouvert comme modèle.
#[tauri::command]
pub fn save_template(app: State<'_, App>, name: String) -> Reply<TemplateInfo> {
    Ok(app.templates.save(&app.engine.state().project, &name)?)
}

#[tauri::command]
pub fn remove_template(app: State<'_, App>, id: String) -> Reply<()> {
    Ok(app.templates.remove(&id)?)
}

/// Crée un projet à partir d'un modèle, dans un dossier choisi. Faux si l'utilisateur renonce.
#[tauri::command]
pub async fn new_from_template(
    handle: AppHandle,
    app: State<'_, App>,
    id: String,
    lang: Lang,
) -> Reply<bool> {
    let template = app.templates.get(&id, lang)?;

    let (sender, receiver) = oneshot::channel();
    handle.dialog().file().pick_folder(move |folder| {
        let _ = sender.send(folder);
    });

    let Some(folder) = receiver.await? else {
        return Ok(false);
    };

    let dir = folder.into_path()?;
    template::create(&dir, &template)?;
    app.engine.open_project(&dir).await?;

    Ok(true)
}

/// Shorts tirés de ce projet, et projet d'origine si c'en est un.
#[derive(Serialize)]
pub struct Shorts {
    shorts: Vec<ShortProject>,
    parent: Option<String>,
}

#[tauri::command]
pub fn list_shorts(app: State<'_, App>) -> Shorts {
    let parent = app.engine.parent_project().and_then(|dir| {
        kadra_core::storage::load(&dir)
            .ok()
            .map(|project| project.name)
    });

    Shorts {
        shorts: app.engine.shorts(),
        parent,
    }
}

#[tauri::command]
pub async fn open_short(app: State<'_, App>, folder: String) -> Reply<()> {
    let dir = app.engine.short_dir(&folder)?;
    Ok(app.engine.open_project(&dir).await?)
}

/// Revient au projet d'où vient ce short.
#[tauri::command]
pub async fn open_parent(app: State<'_, App>) -> Reply<()> {
    let dir = app
        .engine
        .parent_project()
        .ok_or("ce projet n'est pas un short")?;
    Ok(app.engine.open_project(&dir).await?)
}

#[tauri::command]
pub async fn save_project(app: State<'_, App>) -> Reply<()> {
    Ok(app.engine.save().await?)
}

/// Ce qui est dit dans le montage.
#[tauri::command]
pub async fn speech(app: State<'_, App>) -> Reply<Speech> {
    Ok(app.engine.speech())
}

/// Transcrit ce qui ne l'est pas ; avec `again`, tout le montage.
#[tauri::command]
pub async fn transcribe_timeline(app: State<'_, App>, hints: Hints, again: bool) -> Reply<()> {
    Ok(app.engine.transcribe_timeline(&hints, again).await?)
}

/// Corrige des mots mal entendus, et les sous-titres qui les montrent.
#[tauri::command]
pub async fn reword(app: State<'_, App>, wanted: Rewording) -> Reply<Reworded> {
    Ok(app.engine.reword(&wanted, Origin::Ui).await?)
}

/// Transcrit la voix et sous-titre le montage. Retourne le nombre de sous-titres.
#[tauri::command]
pub async fn caption_timeline(app: State<'_, App>, hints: Hints) -> Reply<usize> {
    Ok(app.engine.caption_timeline(&hints, Origin::Ui).await?)
}

/// Refait les sous-titres d'un passage ; les autres ne changent pas.
#[tauri::command]
pub async fn redo_captions(app: State<'_, App>, start: f64, end: f64) -> Reply<usize> {
    let (limits, style) = (CaptionLimits::default(), TextPatch::default());
    let zone = Some((start, end));

    Ok(app.engine.add_captions(limits, style, zone, Origin::Ui)?)
}

#[tauri::command]
pub async fn caption_styles(app: State<'_, App>) -> Reply<Vec<SavedStyle>> {
    Ok(app.engine.caption_styles()?)
}

/// Garde l'allure d'un sous-titre sous un nom, pour tous les projets.
#[tauri::command]
pub async fn save_caption_style(
    app: State<'_, App>,
    name: String,
    style: TextStyle,
) -> Reply<SavedStyle> {
    Ok(app.engine.save_look(&name, style)?)
}

#[tauri::command]
pub async fn remove_caption_style(app: State<'_, App>, name: String) -> Reply<()> {
    Ok(app.engine.remove_caption_style(&name)?)
}

/// Donne la même allure à tous les sous-titres. Leur texte et leurs temps restent.
#[tauri::command]
pub async fn restyle_captions(app: State<'_, App>, style: TextStyle) -> Reply<usize> {
    Ok(app.engine.restyle_captions(&style, Origin::Ui)?)
}

/// Monte ou descend les sous-titres là où ils cachent le moins l'image.
#[tauri::command]
pub async fn clear_captions(app: State<'_, App>) -> Reply<Room> {
    Ok(app.engine.clear_captions(Origin::Ui).await?)
}

/// Retourne le nombre de médias nettoyés.
#[tauri::command]
pub async fn clean_timeline(app: State<'_, App>) -> Reply<usize> {
    Ok(app.engine.clean_timeline(Origin::Ui).await?)
}

/// Retourne la durée gagnée, en secondes.
#[tauri::command]
pub async fn cut_silences(app: State<'_, App>) -> Reply<f64> {
    Ok(app.engine.cut_silences(Origin::Ui).await?)
}

#[tauri::command]
pub async fn export(
    app: State<'_, App>,
    options: ExportOptions,
    name: Option<String>,
) -> Reply<Job> {
    let quality = Quality::Export(options);
    Ok(app.engine.start_render(quality, name.as_deref())?)
}

#[tauri::command]
pub async fn list_jobs(app: State<'_, App>) -> Reply<Vec<Job>> {
    Ok(app.engine.jobs().list())
}

#[tauri::command]
pub async fn cancel_job(app: State<'_, App>, id: Uuid) -> Reply<()> {
    Ok(app.engine.jobs().cancel(id)?)
}

/// Montre le fichier produit par une tâche dans l'explorateur.
#[tauri::command]
pub async fn reveal(handle: AppHandle, app: State<'_, App>, id: Uuid) -> Reply<()> {
    if let Some(output) = app.engine.jobs().get(id)?.output {
        handle.opener().reveal_item_in_dir(output)?;
    }

    Ok(())
}

/// Ouvre la page d'envoi d'une vidéo, et seulement celle-là.
#[tauri::command]
pub fn open_publish_site(handle: AppHandle, site: String) -> Reply<()> {
    let url = match site.as_str() {
        "youtube" => "https://www.youtube.com/upload",
        "tiktok" => "https://www.tiktok.com/upload",
        _ => return Err("site inconnu".into()),
    };

    handle.opener().open_url(url, None::<&str>)?;
    Ok(())
}

/// Montre le dossier du projet dans l'explorateur.
#[tauri::command]
pub async fn open_folder(handle: AppHandle, app: State<'_, App>) -> Reply<()> {
    let dir = app.engine.dir();
    handle
        .opener()
        .open_path(dir.to_string_lossy(), None::<&str>)?;

    Ok(())
}

/// Crêtes du son d'un média, pour dessiner sa forme d'onde.
#[tauri::command]
pub async fn waveform(app: State<'_, App>, id: Uuid) -> Reply<Response> {
    Ok(Response::new(app.engine.waveform(id).await?))
}

/// Images d'une vidéo, pour dessiner sa pellicule.
#[tauri::command]
pub async fn filmstrip(app: State<'_, App>, id: Uuid) -> Reply<Filmstrip> {
    Ok(app.engine.filmstrip(id).await?)
}

#[tauri::command]
pub async fn mcp_journal(app: State<'_, App>) -> Reply<Vec<JournalEntry>> {
    Ok(app.engine.journal())
}

#[tauri::command]
pub async fn mcp_info(app: State<'_, App>) -> Reply<McpInfo> {
    Ok(app.mcp.info())
}

#[tauri::command]
pub async fn set_mcp_port(app: State<'_, App>, port: u16) -> Reply<McpInfo> {
    if port < 1024 {
        return Err("Choisissez un port entre 1024 et 65535.".into());
    }

    app.mcp.set_port(port).await?;
    app.settings.update(|s| s.mcp_port = port);

    Ok(app.mcp.info())
}

#[tauri::command]
pub async fn regenerate_mcp_token(app: State<'_, App>) -> Reply<McpInfo> {
    let token = app.mcp.regenerate_token();
    app.settings.update(|s| s.mcp_token = Some(token));

    Ok(app.mcp.info())
}

/// Ne plus confirmer les imports et exports demandés par Claude.
#[tauri::command]
pub async fn set_auto_accept(app: State<'_, App>, enabled: bool) -> Reply<McpInfo> {
    app.engine.set_auto_accept(enabled);
    app.settings.update(|s| s.auto_accept = enabled);

    Ok(app.mcp.info())
}

#[tauri::command]
pub async fn resolve_confirmation(app: State<'_, App>, id: Uuid, accepted: bool) -> Reply<()> {
    app.engine.resolve_confirmation(id, accepted);
    Ok(())
}
