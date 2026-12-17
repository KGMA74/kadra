//! Fenêtre « Skills » : les propositions de Claude, mesurées sur le banc d'essai, puis
//! acceptées ou refusées par l'utilisateur.

use std::path::PathBuf;

use kadra_core::engine::{BenchScore, BENCH_DIR};
use kadra_mcp::skills::proposals::{self, Proposal};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    commands::{Reply, UiError},
    App,
};

/// Notes du banc d'essai avec les seuils actuels, puis avec ceux de la proposition.
#[derive(Serialize)]
pub struct Bench {
    before: Vec<BenchScore>,
    after: Vec<BenchScore>,

    /// La proposition change un seuil de la vérification : sinon, les notes sont les mêmes.
    changes_limits: bool,
}

fn data_dir(app: &App) -> Result<PathBuf, UiError> {
    app.engine
        .data_dir()
        .ok_or_else(|| "Kadra n'a pas de dossier de données".into())
}

#[tauri::command]
pub async fn skill_proposals(app: State<'_, App>) -> Reply<Vec<Proposal>> {
    Ok(proposals::list(&data_dir(&app)?))
}

#[tauri::command]
pub async fn measure_skill_proposal(app: State<'_, App>, id: u32) -> Reply<Bench> {
    let dir = data_dir(&app)?;
    let proposal = proposals::list(&dir)
        .into_iter()
        .find(|p| p.id == id)
        .ok_or("proposition introuvable")?;

    let before = proposals::current_limits(&dir);
    let after = proposals::limits_of(&dir, &proposal)?;

    Ok(Bench {
        before: app.engine.bench(&before)?,
        after: app.engine.bench(&after)?,
        changes_limits: before != after,
    })
}

/// `bench` : les notes avant et après, gardées avec la décision.
#[tauri::command]
pub async fn accept_skill_proposal(app: State<'_, App>, id: u32, bench: String) -> Reply<Proposal> {
    Ok(proposals::accept(&data_dir(&app)?, id, &bench)?)
}

#[tauri::command]
pub async fn refuse_skill_proposal(
    app: State<'_, App>,
    id: u32,
    reason: String,
) -> Reply<Proposal> {
    Ok(proposals::refuse(&data_dir(&app)?, id, &reason)?)
}

/// Écrit le patch des skills affinés et le montre dans l'explorateur.
#[tauri::command]
pub async fn export_skills(handle: AppHandle, app: State<'_, App>) -> Reply<String> {
    let file = proposals::export(&data_dir(&app)?)?;
    handle.opener().reveal_item_in_dir(&file)?;

    Ok(file.to_string_lossy().into_owned())
}

/// Ouvre le dossier du banc d'essai, créé s'il manque : on y copie des projets de référence.
#[tauri::command]
pub async fn open_bench(handle: AppHandle, app: State<'_, App>) -> Reply<()> {
    let dir = data_dir(&app)?.join(BENCH_DIR);
    std::fs::create_dir_all(&dir)?;
    handle
        .opener()
        .open_path(dir.to_string_lossy(), None::<&str>)?;

    Ok(())
}
