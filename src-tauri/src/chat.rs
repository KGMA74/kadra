//! Discuter avec Claude dans Kadra : Claude Code tourne en arrière-plan, relié au
//! serveur MCP de Kadra, avec l'abonnement Claude de l'utilisateur. Pas de clé à
//! saisir, et Claude n'a que les outils de Kadra.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Mutex, PoisonError},
};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::oneshot,
};

use crate::App;

const SERVER: &str = "kadra";

const INSTRUCTIONS: &str = "You are inside Kadra, the user's video editor, talking in its \
    chat panel. The project open on screen is reachable through the kadra tools: use them to \
    look (get_project, get_frame) and to edit. Reply in the user's language, briefly: the \
    panel is narrow. Say what you changed; the user can undo it from the MCP journal.";

/// Outils de Claude Code fermés : il ne touche qu'au projet, par Kadra.
const CLOSED: [&str; 12] = [
    "Bash",
    "Read",
    "Grep",
    "Glob",
    "LS",
    "Edit",
    "Write",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
    "Task",
    "Agent",
];

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatEvent {
    Text { text: String },
    Tool { name: String },
    Done { error: Option<String> },
}

#[derive(Default)]
pub struct Chat {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    session: Option<String>,
    stop: Option<oneshot::Sender<()>>,
}

impl Chat {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Oublie la conversation : le prochain message en commence une nouvelle.
    pub fn reset(&self) {
        let mut state = self.lock();
        if let Some(stop) = state.stop.take() {
            let _ = stop.send(());
        }
        state.session = None;
    }

    pub fn stop(&self) {
        if let Some(stop) = self.lock().stop.take() {
            let _ = stop.send(());
        }
    }
}

/// Envoie un message ; la réponse arrive en événements `chat-event`.
pub fn send(handle: &AppHandle, app: &App, text: &str) -> Result<(), String> {
    let program = find_claude().ok_or(
        "Claude Code est introuvable sur cet ordinateur. Installez-le, connectez-vous avec \
         « claude », puis réessayez. Sinon, reliez Claude Desktop depuis « Connexion MCP ».",
    )?;

    let (session, stop) = {
        let mut state = app.chat.lock();
        if state.stop.is_some() {
            return Err("Claude répond encore.".into());
        }

        let (sender, receiver) = oneshot::channel();
        state.stop = Some(sender);
        (state.session.clone(), receiver)
    };

    let config = match write_config(handle, app) {
        Ok(config) => config,
        Err(error) => {
            app.chat.lock().stop = None;
            return Err(error);
        }
    };

    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--strict-mcp-config",
        "--allowedTools",
        "mcp__kadra",
        "--append-system-prompt",
        INSTRUCTIONS,
    ]
    .map(String::from)
    .into();

    args.extend(["--mcp-config".into(), config.to_string_lossy().into_owned()]);
    args.push("--disallowedTools".into());
    args.extend(CLOSED.map(String::from));

    if let Some(session) = session {
        args.extend(["--resume".into(), session]);
    }

    let mut command = command(&program, &args);
    command.current_dir(app.engine.dir());

    let handle = handle.clone();
    let text = text.to_owned();
    tauri::async_runtime::spawn(async move {
        let error = converse(&handle, command, &text, stop).await.err();
        emit(&handle, ChatEvent::Done { error });

        if let Some(app) = handle.try_state::<App>() {
            app.chat.lock().stop = None;
        }
    });

    Ok(())
}

async fn converse(
    handle: &AppHandle,
    mut command: Command,
    text: &str,
    mut stop: oneshot::Receiver<()>,
) -> Result<(), String> {
    let mut child = command
        .spawn()
        .map_err(|error| format!("Claude Code ne démarre pas : {error}"))?;

    // Le message passe par l'entrée standard : aucun souci de guillemets.
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .await
            .map_err(|error| error.to_string())?;
    }

    let stdout = child.stdout.take().ok_or("Claude Code ne répond pas")?;
    let mut stderr = child.stderr.take();
    let mut lines = BufReader::new(stdout).lines();
    let mut outcome = Err("Claude Code s'est arrêté sans répondre.".to_owned());

    loop {
        let line = tokio::select! {
            line = lines.next_line() => line.map_err(|error| error.to_string())?,
            _ = &mut stop => {
                let _ = child.kill().await;
                return Err("Arrêté.".into());
            }
        };

        let Some(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };

        if let Some(result) = read(handle, &message) {
            outcome = result;
        }
    }

    let _ = child.wait().await;

    if outcome.is_err() {
        let mut details = String::new();
        if let Some(stderr) = stderr.as_mut() {
            let _ = stderr.read_to_string(&mut details).await;
        }

        let details = details.trim();
        if !details.is_empty() {
            let start = details.char_indices().rev().nth(400).map_or(0, |(i, _)| i);
            return Err(details[start..].to_owned());
        }
    }

    outcome
}

/// Lit un message de Claude Code ; retourne l'issue s'il annonce la fin.
fn read(handle: &AppHandle, message: &Value) -> Option<Result<(), String>> {
    let remember = |session: Option<&str>| {
        if let (Some(session), Some(app)) = (session, handle.try_state::<App>()) {
            app.chat.lock().session = Some(session.to_owned());
        }
    };

    match message["type"].as_str()? {
        "system" => {
            remember(message["session_id"].as_str());
            None
        }

        "assistant" => {
            for block in message["message"]["content"].as_array()? {
                match block["type"].as_str() {
                    Some("text") => {
                        let text = block["text"].as_str().unwrap_or_default().trim();
                        if !text.is_empty() {
                            emit(handle, ChatEvent::Text { text: text.into() });
                        }
                    }
                    // Seuls les outils de Kadra intéressent l'utilisateur.
                    Some("tool_use") => {
                        let name = block["name"].as_str().unwrap_or_default();
                        if let Some(name) = name.strip_prefix("mcp__kadra__") {
                            emit(handle, ChatEvent::Tool { name: name.into() });
                        }
                    }
                    _ => {}
                }
            }

            None
        }

        "result" => {
            remember(message["session_id"].as_str());
            if message["is_error"].as_bool() == Some(true) {
                let text = message["result"]
                    .as_str()
                    .unwrap_or("Claude n'a pas pu répondre.");
                Some(Err(text.into()))
            } else {
                Some(Ok(()))
            }
        }

        _ => None,
    }
}

fn emit(handle: &AppHandle, event: ChatEvent) {
    if let Err(error) = handle.emit("chat-event", event) {
        tracing::warn!(%error, "message de Claude non transmis");
    }
}

/// Configuration MCP de Claude Code, à côté des réglages (elle contient le jeton).
fn write_config(handle: &AppHandle, app: &App) -> Result<PathBuf, String> {
    let info = app.mcp.info();
    if let Some(error) = info.error {
        return Err(format!("le serveur MCP est arrêté : {error}"));
    }

    let config = json!({
        "mcpServers": {
            SERVER: {
                "type": "http",
                "url": info.url,
                "headers": { "Authorization": format!("Bearer {}", info.token) },
            }
        }
    });

    let dir = handle
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;

    let path = dir.join("claude-mcp.json");
    std::fs::write(&path, config.to_string()).map_err(|error| error.to_string())?;
    Ok(path)
}

fn command(program: &Path, args: &[String]) -> Command {
    let is_script = program
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd"));

    let mut command = if is_script {
        let mut command = Command::new("cmd");
        command.arg("/C").arg(program);
        command
    } else {
        Command::new(program)
    };

    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
}

/// `claude` dans le PATH, ou là où ses installeurs le mettent.
fn find_claude() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["claude.exe", "claude.cmd"]
    } else {
        &["claude"]
    };

    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();

    if let Some(home) = home {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".claude").join("local"));
    }

    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("npm"));
    }

    names
        .iter()
        .flat_map(|name| dirs.iter().map(move |dir| dir.join(name)))
        .find(|path| path.is_file())
}
