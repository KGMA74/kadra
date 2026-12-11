//! Un vrai client MCP contre le vrai serveur (ignoré si ffmpeg est absent).

#![allow(clippy::unwrap_used)]

use std::{path::Path, sync::Arc, time::Duration};

use kadra_core::{command::Origin, engine::Event, ffmpeg::Ffmpeg, Engine};
use kadra_mcp::{generate_token, serve, ServerHandle};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResult, GetPromptRequestParams, ReadResourceRequestParams,
    },
    service::RunningService,
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport,
    },
    RoleClient, ServiceExt,
};
use serde_json::{json, Value};
use tempfile::TempDir;

struct Harness {
    engine: Arc<Engine>,
    client: RunningService<RoleClient, ()>,
    server: ServerHandle,
    dir: TempDir,
}

async fn start() -> Option<Harness> {
    let binaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
    let Ok(ffmpeg) = Ffmpeg::discover(&[binaries]) else {
        eprintln!("ffmpeg absent : test ignoré");
        return None;
    };
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(ffmpeg, dir.path()).unwrap();
    let token = generate_token();
    let server = serve(Arc::clone(&engine), 0, token.clone()).await.unwrap();
    let config = StreamableHttpClientTransportConfig::with_uri(url(&server)).auth_header(token);
    let client = ().serve(StreamableHttpClientTransport::from_config(config)).await.unwrap();
    Some(Harness {
        engine,
        client,
        server,
        dir,
    })
}

fn url(server: &ServerHandle) -> String {
    format!("http://127.0.0.1:{}/mcp", server.port())
}

impl Harness {
    async fn call(&self, tool: &'static str, args: Value) -> CallToolResult {
        let args = args.as_object().unwrap().clone();
        self.client
            .call_tool(CallToolRequestParams::new(tool).with_arguments(args))
            .await
            .unwrap()
    }

    async fn ok(&self, tool: &'static str, args: Value) -> Value {
        let result = self.call(tool, args).await;
        let text = &result.content[0].as_text().unwrap().text;
        assert_ne!(result.is_error, Some(true), "{tool} : {text}");
        serde_json::from_str(text).unwrap()
    }

    async fn fails(&self, tool: &'static str, args: Value) -> String {
        let result = self.call(tool, args).await;
        assert_eq!(result.is_error, Some(true), "{tool} devait échouer");
        result.content[0].as_text().unwrap().text.clone()
    }

    /// Répond à la prochaine demande de confirmation.
    fn answer_next(&self, accepted: bool) {
        let mut events = self.engine.subscribe();
        let engine = Arc::clone(&self.engine);
        tokio::spawn(async move {
            while let Ok(event) = events.recv().await {
                if let Event::Confirm(request) = event {
                    engine.resolve_confirmation(request.id, accepted);
                    return;
                }
            }
        });
    }

    /// 1 s de son, 1 s de silence, 1 s de son.
    fn write_voice(&self) {
        let rate = 16_000_u32;
        let samples: Vec<i16> = (0..rate * 3)
            .map(|i| {
                let loud = i / rate != 1;
                let value = (f64::from(i) * 0.15).sin() * 12_000.0;
                if loud {
                    value as i16
                } else {
                    0
                }
            })
            .collect();
        let size = samples.len() as u32 * 2;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        std::fs::write(self.dir.path().join("voix.wav"), wav).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_everything_from_the_spec() {
    let Some(h) = start().await else { return };
    let mut tools: Vec<String> = h
        .client
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    tools.sort();
    let mut expected = vec![
        "get_project",
        "list_media",
        "probe_media",
        "get_frame",
        "detect_silences",
        "loudness",
        "import_media",
        "add_clip",
        "remove_clip",
        "move_clip",
        "trim_clip",
        "split_clip",
        "add_text",
        "update_text",
        "set_audio",
        "undo",
        "redo",
        "render_preview",
        "export",
        "get_job",
    ];
    expected.sort_unstable();
    assert_eq!(tools, expected);

    let prompts = h.client.list_all_prompts().await.unwrap();
    assert_eq!(prompts.len(), 2);
    let prompt = GetPromptRequestParams::new("couper_les_silences");
    assert_eq!(h.client.get_prompt(prompt).await.unwrap().messages.len(), 1);

    let resources = h.client.list_all_resources().await.unwrap();
    assert_eq!(resources[0].uri, "kadra://project");
    for uri in ["kadra://media/nope", "kadra://autre", "file:///etc/passwd"] {
        let request = ReadResourceRequestParams::new(uri);
        assert!(h.client.read_resource(request).await.is_err(), "{uri}");
    }
    let request = ReadResourceRequestParams::new("kadra://project");
    assert!(h.client.read_resource(request).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn cuts_a_silence_then_user_undoes_everything() {
    let Some(h) = start().await else { return };
    h.write_voice();
    h.answer_next(true);
    let media = h.ok("import_media", json!({"path": "voix.wav"})).await;
    let before = h.engine.state().project;

    let added = h
        .ok("add_clip", json!({"media_id": media["id"], "start": 2.0}))
        .await;
    let clip = &added["clip_id"];
    let found = h.ok("detect_silences", json!({"clip_id": clip})).await;
    let silence = &found["silences"][0];
    let (start, end) = (
        silence["start"].as_f64().unwrap(),
        silence["end"].as_f64().unwrap(),
    );
    assert!(
        (start - 3.0).abs() < 0.05 && (end - 4.0).abs() < 0.05,
        "{found}"
    );

    h.ok("split_clip", json!({"clip_id": clip, "at": end}))
        .await;
    let middle = h
        .ok("split_clip", json!({"clip_id": clip, "at": start}))
        .await;
    h.ok(
        "remove_clip",
        json!({"clip_id": middle["clip_id"], "ripple": true}),
    )
    .await;

    let project = h.ok("get_project", json!({})).await;
    let duration = project["duration"].as_f64().unwrap();
    assert!((duration - 4.0).abs() < 0.1, "durée {duration}");

    // Le journal montre tout, et « Annuler tout » ramène à l'état initial.
    let edits = h.engine.journal().iter().filter(|e| e.edit && e.ok).count();
    assert_eq!(edits, 5);
    assert_eq!(h.engine.undo_mcp().unwrap().undone, 5);
    let after = h.engine.state().project;
    assert!(after.media.is_empty(), "l'import aussi est annulé");
    assert_eq!(after.tracks, before.tracks);
}

#[tokio::test(flavor = "multi_thread")]
async fn text_frame_and_render() {
    let Some(h) = start().await else { return };
    let text = h
        .ok(
            "add_text",
            json!({"content": "Salut", "start": 0.0, "duration": 1.0}),
        )
        .await;
    h.ok(
        "update_text",
        json!({"clip_id": text["clip_id"], "color": "#FFCC00"}),
    )
    .await;
    h.ok(
        "set_audio",
        json!({"clip_id": text["clip_id"], "fade_in": 0.2}),
    )
    .await;
    h.ok(
        "trim_clip",
        json!({"clip_id": text["clip_id"], "out_point": 0.8}),
    )
    .await;
    h.ok(
        "move_clip",
        json!({"clip_id": text["clip_id"], "start": 0.5}),
    )
    .await;
    h.ok("undo", json!({})).await;
    h.ok("redo", json!({})).await;

    let frame = h.call("get_frame", json!({"time": 0.6})).await;
    let image = frame.content[0].as_image().unwrap();
    assert_eq!(image.mime_type, "image/png");

    let job = h.ok("render_preview", json!({})).await;
    for _ in 0..200 {
        let state = h.ok("get_job", json!({"job_id": job["id"]})).await;
        match state["status"].as_str().unwrap() {
            "running" => tokio::time::sleep(Duration::from_millis(100)).await,
            "done" => return,
            other => panic!("{other} : {state}"),
        }
    }
    panic!("rendu trop long");
}

#[tokio::test(flavor = "multi_thread")]
async fn refusals() {
    let Some(h) = start().await else { return };
    h.write_voice();

    h.answer_next(false);
    h.fails("import_media", json!({"path": "voix.wav"})).await;
    assert!(h.engine.state().project.media.is_empty());

    // Un chemin interdit est refusé sans même demander à l'utilisateur.
    let mut events = h.engine.subscribe();
    h.fails("import_media", json!({"path": "../voix.wav"}))
        .await;
    h.fails("probe_media", json!({"path": "C:/Windows/Media/tada.wav"}))
        .await;
    while let Ok(event) = events.try_recv() {
        assert!(!matches!(event, Event::Confirm(_)));
    }

    let media = h
        .engine
        .import_media(&h.dir.path().join("voix.wav"), Origin::Ui)
        .await
        .unwrap();
    h.ok("add_clip", json!({"media_id": media.id})).await;
    h.answer_next(false);
    h.fails("export", json!({"preset": "shorts_9x16"})).await;
    assert!(!h.dir.path().join("exports").exists());

    let error = h
        .fails("add_clip", json!({"media_id": media.id, "start": 0.5}))
        .await;
    assert!(error.contains("chevauchent"), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn requires_the_token() {
    let Some(h) = start().await else { return };
    for token in [None, Some("mauvais"), Some("")] {
        let mut config = StreamableHttpClientTransportConfig::with_uri(url(&h.server));
        if let Some(token) = token {
            config = config.auth_header(token);
        }
        let transport = StreamableHttpClientTransport::from_config(config);
        assert!(().serve(transport).await.is_err(), "{token:?}");
    }
}
