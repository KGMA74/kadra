//! Un vrai client MCP contre le vrai serveur (ignoré si ffmpeg est absent).

#![allow(clippy::unwrap_used)]

use std::{path::Path, sync::Arc};

use kadra_core::{command::Origin, engine::Event, ffmpeg::Ffmpeg, Engine};
use kadra_mcp::{generate_token, serve, ServerHandle};

use rmcp::{
    model::{
        CallToolRequestParams, CallToolResult, GetPromptRequestParams, ReadResourceRequestParams,
        ResourceContents,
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
    // Avec tout l'espace de travail, reqwest est compilé sans fournisseur de chiffrement
    // (fonctionnalité `rustls-no-provider` du plugin de mise à jour).
    // ring est déjà compilé (rustls) ; aws-lc-rs demanderait cmake et NASM pour construire.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let binaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
    let Ok(ffmpeg) = Ffmpeg::discover(std::slice::from_ref(&binaries)) else {
        eprintln!("ffmpeg absent : test ignoré");
        return None;
    };

    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(ffmpeg, &[binaries], dir.path()).unwrap();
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
        "list_files",
        "preview_media",
        "get_frames",
        "edit_batch",
        "analyze_mix",
        "review_edit",
        "propose_skill_change",
        "save_caption_style",
        "list_caption_styles",
        "apply_caption_style",
        "cut_ranges",
        "set_track",
        "list_jobs",
        "cancel_job",
        "transcribe",
        "clean_voice",
        "get_transcript",
        "find_hesitations",
        "add_captions",
        "set_framing",
        "set_speed",
        "set_transition",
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
        "duplicate_clip",
        "remove_media",
        "add_track",
        "remove_track",
        "move_track",
        "set_project",
        "set_transform",
        "set_keyframes",
        "set_effects",
        "set_script",
        "set_publish",
        "generate_sound",
        "create_scene",
        "get_scene",
        "update_scene",
        "preview_scene",
        "list_primitives",
        "make_shorts",
        "fix_transcript",
        "replace_media",
        "replace_range",
        "list_markers",
        "add_marker",
        "update_marker",
        "remove_marker",
        "list_projects",
        "open_project",
        "create_project",
        "get_project_folder",
    ];

    expected.sort_unstable();
    assert_eq!(tools, expected);

    let prompts = h.client.list_all_prompts().await.unwrap();
    assert_eq!(prompts.len(), 4);
    let prompt = GetPromptRequestParams::new("cut_silences");
    assert_eq!(h.client.get_prompt(prompt).await.unwrap().messages.len(), 1);

    let resources = h.client.list_all_resources().await.unwrap();
    assert_eq!(resources[0].uri, "kadra://project");

    for uri in ["kadra://media/nope", "kadra://autre", "file:///etc/passwd"] {
        let request = ReadResourceRequestParams::new(uri);
        assert!(h.client.read_resource(request).await.is_err(), "{uri}");
    }

    let request = ReadResourceRequestParams::new("kadra://project");
    assert!(h.client.read_resource(request).await.is_ok());

    // Les règles de goût, servies à tout client sans rien installer.
    let skills: Vec<&str> = resources
        .iter()
        .map(|r| r.uri.as_str())
        .filter(|uri| uri.starts_with("skill://kadra/"))
        .collect();
    assert_eq!(skills.len(), 7, "{skills:?}");
    assert!(skills.contains(&"skill://kadra/SOURCES.md"));

    for uri in skills {
        let request = ReadResourceRequestParams::new(uri);
        let result = h.client.read_resource(request).await.unwrap();
        let Some(ResourceContents::TextResourceContents {
            text, mime_type, ..
        }) = result.contents.first()
        else {
            panic!("{uri}");
        };

        assert_eq!(mime_type.as_deref(), Some("text/markdown"));
        assert!(
            text.starts_with("---") || text.starts_with("# Sources"),
            "{uri}"
        );
    }

    let request = ReadResourceRequestParams::new("skill://kadra/nope/SKILL.md");
    assert!(h.client.read_resource(request).await.is_err());
}

/// Les clients MCP s'en servent pour distinguer ce qui lit de ce qui écrase.
#[tokio::test(flavor = "multi_thread")]
async fn every_tool_carries_its_four_hints() {
    let Some(h) = start().await else { return };

    for tool in h.client.list_all_tools().await.unwrap() {
        let name = &tool.name;
        let hints = tool
            .annotations
            .unwrap_or_else(|| panic!("{name} sans annotations"));
        let all = [
            hints.read_only_hint,
            hints.destructive_hint,
            hints.idempotent_hint,
            hints.open_world_hint,
        ];

        assert!(
            all.iter().all(Option::is_some),
            "{name} : indication manquante"
        );
        assert!(
            hints.read_only_hint != Some(true) || hints.destructive_hint == Some(false),
            "{name} : en lecture seule et destructif"
        );
    }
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
async fn finds_files_and_edits_in_one_step() {
    let Some(h) = start().await else { return };
    h.write_voice();
    std::fs::create_dir(h.dir.path().join(".secret")).unwrap();
    std::fs::write(h.dir.path().join(".secret/a.wav"), "x").unwrap();
    std::fs::write(h.dir.path().join("notes.txt"), "x").unwrap();
    let files = h.ok("list_files", json!({})).await;
    assert_eq!(files.as_array().unwrap().len(), 1, "{files}");
    assert_eq!(files[0]["path"], "voix.wav");
    assert_eq!(files[0]["imported"], false);

    h.answer_next(true);
    let media = h.ok("import_media", json!({"path": "voix.wav"})).await;
    let batch = h
        .ok(
            "edit_batch",
            json!({"label": "Montage", "actions": [
                {"type": "add_clip", "media_id": media["id"]},
                {"type": "set_audio", "clip_id": "$0", "volume_db": -3},
                {"type": "add_text", "content": "Salut", "start": 0, "duration": 3},
                {"type": "cut_ranges", "ranges": [{"start": 1, "end": 2}]},
            ]}),
        )
        .await;

    assert_eq!(batch["label"], "Montage");
    let state = h.engine.state();
    assert_eq!(state.project.tracks[2].clips.len(), 2);
    assert!((state.duration - 2.0).abs() < 1e-6);
    assert_eq!(state.project.tracks[2].clips[0].volume_db, -3.0);

    // Une seule annulation défait tout le groupe.
    h.ok("undo", json!({})).await;
    assert_eq!(h.engine.state().duration, 0.0);

    let bad = json!({"actions": [{"type": "add_clip", "media_id": media["id"], "begin": 1}]});
    let error = h.fails("edit_batch", bad).await;
    assert!(error.contains("begin"), "{error}");

    // Paroles.
    h.fails("get_transcript", json!({"media_id": media["id"]}))
        .await;

    h.ok("add_clip", json!({"media_id": media["id"]})).await;
    let cache = h.dir.path().join(".kadra/transcripts");
    std::fs::create_dir_all(&cache).unwrap();

    std::fs::write(
        cache.join(format!("{}.json", media["id"].as_str().unwrap())),
        json!({"language": "fr", "words": [
            {"start": 0.2, "end": 0.6, "text": "Bonjour"},
            {"start": 0.6, "end": 0.9, "text": "toi"},
        ]})
        .to_string(),
    )
    .unwrap();
    let spoken = h.ok("get_transcript", json!({})).await;
    assert!(
        spoken["lines"][0]
            .as_str()
            .unwrap()
            .ends_with("| Bonjour toi"),
        "{spoken}"
    );
    let spoken = h.ok("get_transcript", json!({"words": true})).await;
    assert_eq!(spoken["words"][1]["text"], "toi", "{spoken}");
    let captions = json!({"max_words": 1, "color": "#FFCC00", "preset": "one_word",
                          "animation": "pop"});
    let made = h.ok("add_captions", captions).await;
    assert_eq!(made["captions"], 2, "{made}");
    let style = h.engine.state().project.tracks[1].clips[0].text.clone();
    let style = style.unwrap();
    assert_eq!((style.size, style.color.as_str()), (130.0, "#FFCC00"));
    assert_eq!(style.animation, kadra_core::model::Animation::Pop);
    assert_eq!(h.ok("find_hesitations", json!({})).await, json!([]));

    // Le son n'a pas d'images à montrer.
    h.fails("preview_media", json!({"media_id": media["id"]}))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn never_undoes_the_user() {
    let Some(h) = start().await else { return };
    let track = h.engine.state().project.tracks[0].id;
    h.ok("set_track", json!({"track_id": track, "locked": true}))
        .await;

    let unlock = json!({"type": "set_track", "track_id": track, "locked": false});
    let intent = serde_json::from_value(unlock).unwrap();
    h.engine.edit(intent, Origin::Ui).unwrap();
    h.fails("undo", json!({})).await;
    assert!(!h.engine.state().project.tracks[0].locked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_track_comes_back_with_its_identifier() {
    let Some(h) = start().await else { return };
    let added = h
        .ok("add_track", json!({"kind": "audio", "name": "Bruitages"}))
        .await;

    let id = added["track_id"].as_str().unwrap().to_owned();
    let project = h.engine.state().project;
    assert!(project.tracks.iter().any(|t| t.id.to_string() == id));

    // Le projet lu par Claude omet les valeurs par défaut.
    let read = h.ok("get_project", json!({})).await;
    assert!(read["project"]["tracks"][0].get("clips").is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_token_replaces_the_old_one() {
    let Some(h) = start().await else { return };
    let fresh = generate_token();
    h.server.set_token(fresh.clone());
    let arguments = CallToolRequestParams::new("get_project");
    assert!(h.client.call_tool(arguments).await.is_err());
    let config = StreamableHttpClientTransportConfig::with_uri(url(&h.server)).auth_header(fresh);
    let transport = StreamableHttpClientTransport::from_config(config);
    assert!(().serve(transport).await.is_ok());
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
    let frames = h.call("get_frames", json!({"times": [0.6, 0.7]})).await;
    assert_eq!(frames.content.len(), 4);
    h.fails("get_frames", json!({"times": []})).await;

    // Un texte jaune, contour noir, à 0,5 s : rien à redire. Sous le seuil de confort, avertir.
    let review = h.ok("review_edit", json!({})).await;
    assert_eq!(review["score"], 100, "{review}");
    h.ok(
        "update_text",
        json!({"clip_id": text["clip_id"], "size": 30}),
    )
    .await;
    let review = h.ok("review_edit", json!({})).await;
    assert!(review["score"].as_u64().unwrap() < 100, "{review}");
    assert!(
        review["warnings"][0]
            .as_str()
            .unwrap()
            .contains("text_too_small"),
        "{review}"
    );
    h.ok("undo", json!({})).await;

    let job = h.ok("render_preview", json!({})).await;
    let state = h
        .ok("get_job", json!({"job_id": job["id"], "wait_seconds": 25}))
        .await;

    assert_eq!(state["status"], "done", "{state}");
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
async fn accepts_by_itself_when_the_user_chose_so() {
    let Some(h) = start().await else { return };
    h.write_voice();
    let mut events = h.engine.subscribe();
    h.engine.set_auto_accept(true);
    h.ok("import_media", json!({"path": "voix.wav"})).await;

    while let Ok(event) = events.try_recv() {
        assert!(!matches!(event, Event::Confirm(_)));
    }

    // Hors du dossier du projet, la question est toujours posée.
    let other = tempfile::tempdir().unwrap();
    let outside = other.path().join("ma voix.wav");
    std::fs::copy(h.dir.path().join("voix.wav"), &outside).unwrap();
    h.answer_next(false);
    h.fails("import_media", json!({"path": outside})).await;
    h.answer_next(true);
    let media = h.ok("import_media", json!({"path": outside})).await;
    let path = media["path"].as_str().unwrap().replace('\\', "/");
    assert_eq!(path, "media/ma voix.wav");
    assert!(h.dir.path().join(path).is_file());

    // Plusieurs fichiers, une seule question.
    let more = json!({"paths": ["voix.wav", outside]});
    h.answer_next(true);
    let both = h.ok("import_media", more).await;
    assert_eq!(both.as_array().unwrap().len(), 2, "{both}");
    assert!(both[1]["media"]["path"].is_string(), "{both}");

    let count = h.engine.state().project.media.len();
    let absent = json!({"paths": ["voix.wav", other.path().join("absent.wav")]});
    let error = h.fails("import_media", absent).await;
    assert!(error.contains("absent.wav"), "{error}");
    h.fails(
        "import_media",
        json!({"path": "voix.wav", "paths": ["voix.wav"]}),
    )
    .await;
    h.fails("import_media", json!({})).await;
    assert_eq!(h.engine.state().project.media.len(), count);

    h.engine.set_auto_accept(false);
    h.answer_next(false);
    h.fails("export", json!({"preset": "shorts_9x16"})).await;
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

/// Changer une seule scène d'un montage fini, sans toucher au reste.
#[tokio::test(flavor = "multi_thread")]
async fn one_scene_changes_alone() {
    let Some(h) = start().await else { return };
    h.write_voice();
    h.answer_next(true);
    let media = h.ok("import_media", json!({"path": "voix.wav"})).await;
    let id = media["id"].as_str().unwrap().to_owned();
    h.ok("add_clip", json!({"media_id": id})).await;

    let cache = h.dir.path().join(".kadra/transcripts");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(
        cache.join(format!("{id}.json")),
        json!({"language": "fr", "words": [
            {"start": 0.1, "end": 0.4, "text": "Mauva"},
            {"start": 0.4, "end": 0.7, "text": "monnaie."},
        ]})
        .to_string(),
    )
    .unwrap();

    let words = json!({"media_id": id, "words": true, "from": 0.5});
    let words = h.ok("get_transcript", words).await;
    assert_eq!(words["words"][0]["index"], 1, "{words}");

    let fix = json!({"media_id": id, "replacements": [
        {"from": "mauva monnaie", "to": "Moov Money"}, {"from": "absent", "to": "x"}]});
    let fixed = h.ok("fix_transcript", fix).await;
    assert_eq!(fixed["replacements"][0]["found"], 1, "{fixed}");
    assert_eq!(fixed["replacements"][1]["found"], 0, "{fixed}");
    h.fails("fix_transcript", json!({"media_id": id})).await;

    h.ok("add_captions", json!({})).await;
    h.ok("add_captions", json!({"start": 0.0, "end": 0.5}))
        .await;
    let captions = h.engine.state().project.tracks;
    let captions: Vec<_> = captions
        .iter()
        .flat_map(|t| &t.clips)
        .filter_map(|c| c.text.as_ref())
        .collect();
    assert_eq!(captions.len(), 1);
    assert_eq!(captions[0].content, "Moov Money.");

    let first = h
        .ok("add_marker", json!({"time": 0.0, "name": "Accroche"}))
        .await;
    h.ok("add_marker", json!({"time": 0.5})).await;
    let scenes = h.ok("list_markers", json!({})).await;
    let revision = h.engine.state().revision;
    assert_eq!(scenes["revision"], revision, "{scenes}");
    let scenes = &scenes["markers"];
    assert_eq!(scenes[0]["marker_id"], first["marker_id"], "{scenes}");
    assert_eq!(scenes[0]["end"], 0.5, "{scenes}");
    assert_eq!(scenes[1]["name"], "Scène 2", "{scenes}");

    let summary = h.ok("get_project", json!({"fields": "summary"})).await;
    assert_eq!(summary["project"]["markers"][1]["name"], "Scène 2");
    assert!(summary.get("warnings").is_none(), "{summary}");

    // Une piste muette se voit dès la lecture du projet, et à l'export.
    let tracks = summary["project"]["tracks"].as_array().unwrap();
    let voice = tracks.iter().find(|t| t["role"] == "voice").unwrap();
    assert_eq!(voice["clips"], 1, "{summary}");
    h.ok("set_track", json!({"track_id": voice["id"], "muted": true}))
        .await;
    let seen = h
        .ok("get_project", json!({"tracks": [voice["id"]], "to": 1.0}))
        .await;
    assert_eq!(seen["project"]["tracks"].as_array().unwrap().len(), 1);
    assert!(
        seen["warnings"][0].as_str().unwrap().contains("muette"),
        "{seen}"
    );
    let job = h.ok("render_preview", json!({})).await;
    assert!(
        job["warnings"][0].as_str().unwrap().contains("Voix"),
        "{job}"
    );

    // Un son ne va pas sur la piste vidéo.
    let bad = json!({"start": 0.0, "end": 0.5, "media_id": id});
    h.fails("replace_range", bad).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn switches_projects() {
    let Some(h) = start().await else { return };
    let projects = tempfile::tempdir().unwrap();
    h.engine.set_projects_dir(projects.path().to_path_buf());
    let first = h.ok("get_project_folder", json!({})).await;
    let name = json!({"name": " WariLink : pub ", "width": 720, "height": 1280});

    h.answer_next(false);
    h.fails("create_project", name.clone()).await;
    assert_eq!(std::fs::read_dir(projects.path()).unwrap().count(), 0);

    h.answer_next(true);
    let made = h.ok("create_project", name.clone()).await;
    assert!(h.engine.state().project.finish.is_none());
    assert_eq!(made["name"], "WariLink : pub", "{made}");
    let project = h.ok("get_project", json!({})).await;
    assert_eq!(project["project"]["width"], 720, "{project}");
    assert_eq!(project["folder"], made["folder"], "{project}");

    // Le même nom donne un autre dossier.
    h.engine.set_auto_accept(true);
    let twin = h.ok("create_project", name).await;
    assert_ne!(twin["folder"], made["folder"]);

    let list = h.ok("list_projects", json!({})).await;
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    let open: Vec<_> = list.iter().filter(|p| p["open"] == true).collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["id"], twin["id"]);

    let back = h.ok("open_project", json!({"project": made["id"]})).await;
    assert_eq!(back["folder"], made["folder"], "{back}");
    let again = json!({"project": made["folder"]});
    assert_eq!(h.ok("open_project", again).await["open"], true);

    // Seuls les projets connus s'ouvrent, et un dossier quelconque n'en devient pas un.
    for unknown in [first["folder"].clone(), json!("C:/Windows"), json!("x")] {
        h.fails("open_project", json!({"project": unknown})).await;
    }
    h.fails("create_project", json!({"name": "  "})).await;
    h.fails("create_project", json!({"name": "a", "width": 3}))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn captions_keep_a_look_and_avoid_what_is_on_screen() {
    let Some(h) = start().await else { return };
    h.engine.set_styles_file(h.dir.path().join("styles.json"));
    h.write_voice();
    h.answer_next(true);
    let media = h.ok("import_media", json!({ "path": "voix.wav" })).await;
    let media = media["id"].as_str().unwrap();
    h.ok("add_clip", json!({ "media_id": media })).await;

    let cache = h.dir.path().join(".kadra/transcripts");
    std::fs::create_dir_all(&cache).unwrap();
    let words = json!({ "language": "fr", "words": [
        { "start": 0.1, "end": 0.5, "text": "Bonjour" },
        { "start": 2.1, "end": 2.9, "text": "salut" },
    ]});
    std::fs::write(cache.join(format!("{media}.json")), words.to_string()).unwrap();

    // Rien à éviter : la place habituelle.
    let done = h.ok("add_captions", json!({ "avoid_overlap": true })).await;
    assert_eq!((&done["captions"], &done["y"]), (&json!(2), &json!(0.6)));

    // Un texte à cette place, d'un bord à l'autre.
    let content = "PRIX PRIX PRIX\nPRIX PRIX PRIX";
    h.ok(
        "add_text",
        json!({ "content": content, "start": 0, "duration": 3, "y": 0.6, "size": 110 }),
    )
    .await;

    let done = h
        .ok("apply_caption_style", json!({ "avoid_overlap": true }))
        .await;
    let y = done["y"].as_f64().unwrap();
    assert!((0.2..0.53).contains(&y), "{done}");
    assert_eq!(done["clear"], true, "{done}");

    // Style gardé, puis remis après un changement.
    h.ok("apply_caption_style", json!({ "name": "boxed", "y": 0.4 }))
        .await;
    h.ok("save_caption_style", json!({ "name": "Ma marque" }))
        .await;
    h.ok("apply_caption_style", json!({ "name": "karaoke" }))
        .await;
    h.ok("apply_caption_style", json!({ "name": "ma marque" }))
        .await;

    let saved = h.ok("list_caption_styles", json!({})).await;
    assert_eq!(saved[0]["name"], "Ma marque");
    assert_eq!(saved[0]["y"], 0.4);
    assert!(saved[0].get("content").is_none());

    let captions = h.engine.captions();
    let text = captions[0].text.as_ref().unwrap();
    assert_eq!(
        (text.content.as_str(), text.size, text.y),
        ("Bonjour", 72.0, 0.4)
    );
    assert_eq!(text.word_times.len(), 1);

    h.ok(
        "add_captions",
        json!({ "saved_style": "Ma marque", "size": 60 }),
    )
    .await;
    let captions = h.engine.captions();
    let text = captions[0].text.as_ref().unwrap();
    assert_eq!(
        (text.size, text.background.as_deref()),
        (60.0, Some("#FFFFFF"))
    );

    let unknown = h
        .fails("apply_caption_style", json!({ "name": "autre" }))
        .await;
    assert!(unknown.contains("Ma marque") && unknown.contains("karaoke"));
    h.fails("save_caption_style", json!({ "name": "karaoke" }))
        .await;
}

/// Le fichier d'un média ne part qu'avec l'accord de l'utilisateur.
#[tokio::test(flavor = "multi_thread")]
async fn keeps_the_file_when_the_user_refuses() {
    let Some(h) = start().await else { return };
    h.write_voice();
    h.engine.set_auto_accept(true);
    let first = h.ok("import_media", json!({"path": "voix.wav"})).await;
    let delete = json!({"media_id": first["id"], "delete_file": true});

    // Demandé même quand tout est accepté d'avance.
    h.answer_next(false);
    h.fails("remove_media", delete.clone()).await;
    assert_eq!(h.engine.state().project.media.len(), 1);

    // Encore utilisé : refusé sans rien demander.
    h.ok("add_clip", json!({"media_id": first["id"]})).await;
    let error = h.fails("remove_media", delete).await;
    assert!(error.contains("sert encore"), "{error}");
    h.ok("undo", json!({})).await;

    // Sans delete_file, le fichier reste.
    h.ok("remove_media", json!({"media_id": first["id"]})).await;
    assert!(h.dir.path().join("voix.wav").is_file());
}

/// À lancer à la main : laisse un petit fichier dans la corbeille.
#[ignore = "met un fichier à la corbeille de l'ordinateur"]
#[tokio::test(flavor = "multi_thread")]
async fn moves_the_file_to_the_trash() {
    let Some(h) = start().await else { return };
    h.write_voice();
    h.engine.set_auto_accept(true);
    let media = h.ok("import_media", json!({"path": "voix.wav"})).await;

    h.answer_next(true);
    let delete = json!({"media_id": media["id"], "delete_file": true});
    h.ok("remove_media", delete).await;
    assert!(h.engine.state().project.media.is_empty());
    assert!(!h.dir.path().join("voix.wav").exists());
}

/// Claude découvre ce qu'il peut dessiner, regarde, puis pose la scène sur la timeline.
#[tokio::test(flavor = "multi_thread")]
async fn scenes_are_previewed_then_placed() {
    let Some(h) = start().await else { return };
    h.engine.set_styles_file(h.dir.path().join("styles.json"));

    let scene = json!({ "duration": 0.5, "children": [
        { "type": "button", "text": "Payer", "color": "vif", "anim": "pop" }
    ]});
    let theme = json!({ "name": "Marque", "colors": { "vif": "#3366FF" } });

    let shown = h
        .call(
            "preview_scene",
            json!({ "scene": scene, "theme": theme, "times": [0.4] }),
        )
        .await;
    assert_ne!(shown.is_error, Some(true));
    assert_eq!(shown.content.len(), 2);
    assert!(h.engine.state().project.media.is_empty());

    let catalogue = h.ok("list_primitives", json!({})).await;
    assert_eq!(catalogue["saved_themes"], json!(["Marque"]));
    assert!(catalogue["primitives"]["phone"].is_object());

    let made = h
        .ok(
            "create_scene",
            json!({ "name": "payer", "scene": scene, "theme": "marque", "start": 1 }),
        )
        .await;
    assert!(made["clip_id"].is_string(), "{made}");
    assert_eq!(made["media"]["transparent"], true);
    assert_eq!(made["media"]["scene"], "payer");

    // Reprendre la scène posée, sans la reconstruire.
    let clip = json!({ "clip_id": made["clip_id"] });
    let mut recipe = h.ok("get_scene", clip).await;
    assert_eq!(recipe["theme"], "marque");
    recipe["scene"]["children"][0]["text"] = json!("Payer vite");
    let change = json!({ "clip_id": made["clip_id"], "scene": recipe["scene"] });
    let again = h.ok("update_scene", change).await;
    assert_eq!(again["clip_id"], made["clip_id"]);
    assert_ne!(again["media"]["id"], made["media"]["id"]);
    assert_eq!(h.engine.state().project.media.len(), 1);

    let wrong = json!({ "name": "a", "scene": { "children": [{ "type": "bouton" }] } });
    let error = h.fails("create_scene", wrong).await;
    assert!(error.contains("button"), "{error}");
    let unknown = json!({ "name": "a", "scene": scene, "themes": "x" });
    let error = h.fails("create_scene", unknown).await;
    assert!(error.contains("themes"), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn proposes_a_skill_change_without_touching_the_skill() {
    let Some(h) = start().await else { return };
    let data = tempfile::tempdir().unwrap();
    h.engine
        .set_styles_file(data.path().join("caption-styles.json"));

    let change = "Titles max 3 lines. [BRINGHURST · reference]";
    let done = h
        .ok(
            "propose_skill_change",
            json!({"skill": "typo-color", "rule": "Titles max 2 lines", "change": change,
                   "reason": "The user wanted longer titles"}),
        )
        .await;
    assert_eq!(done["proposal"], 1);

    let proposals = std::fs::read_to_string(data.path().join("skills/PROPOSALS.md")).unwrap();
    assert!(proposals.contains(change));
    assert!(!data.path().join("skills/typo-color").exists());

    let refused = h
        .fails(
            "propose_skill_change",
            json!({"skill": "typo-color", "rule": "Text contrast", "change": change,
                   "reason": "Too strict"}),
        )
        .await;
    assert!(refused.contains("standard"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_finish_adds_whooshes_well_under_the_voice() {
    let Some(h) = start().await else { return };
    h.write_voice();
    let voice = h
        .engine
        .import_media(&h.dir.path().join("voix.wav"), Origin::Ui)
        .await
        .unwrap();
    h.ok("add_clip", json!({"media_id": voice.id})).await;

    let scene = json!({ "duration": 1, "children": [{ "type": "title_reveal", "title": "Hi" }] });
    h.ok(
        "create_scene",
        json!({ "name": "titre", "scene": scene, "start": 0.6 }),
    )
    .await;

    let done = h
        .ok(
            "set_project",
            json!({ "finish": { "punch_words": ["hi"] } }),
        )
        .await;
    assert_eq!(done["whooshes"], 1, "{done}");
    assert_eq!(done["finish"]["grain"], 0.03);

    let project = h.engine.state().project;
    let sfx = project.tracks.iter().find(|t| t.name == "SFX").unwrap();
    assert_eq!(sfx.clips.len(), 1);
    assert!((sfx.clips[0].start - 0.1).abs() < 1e-9);
    assert_eq!(sfx.clips[0].volume_db, -20.0);
    assert_eq!(sfx.clips[0].fade_in, 0.0, "pas rogné : pas de fondu");

    // Refaire ne double pas les whooshs ; l'enlever les retire.
    h.ok("set_project", json!({ "finish": true })).await;
    let count = |p: &kadra_core::model::Project| {
        p.tracks
            .iter()
            .filter(|t| t.name == "SFX")
            .map(|t| t.clips.len())
            .sum::<usize>()
    };
    assert_eq!(count(&h.engine.state().project), 1);

    // ffmpeg accepte la finition, et la voix passe 12 dB au moins au-dessus des whooshs.
    let frame = h.call("get_frame", json!({"time": 0.8})).await;
    assert_ne!(frame.is_error, Some(true));
    let mix = h.engine.analyze_mix().await.unwrap();
    let margins: Vec<f64> = mix
        .voice_db
        .iter()
        .zip(&mix.effects_db)
        .filter(|(voice, effects)| **voice > -40.0 && **effects > -60.0)
        .map(|(voice, effects)| voice - effects)
        .collect();
    assert!(!margins.is_empty(), "{mix:?}");
    assert!(margins.iter().all(|m| *m >= 12.0), "{margins:?}");

    h.ok("set_project", json!({ "finish": false })).await;
    let project = h.engine.state().project;
    assert_eq!((project.finish.is_none(), count(&project)), (true, 0));

    // Un bruitage posé à la main sur la piste SFX survit à la finition, dans les deux sens.
    let sfx = project.tracks.iter().find(|t| t.name == "SFX").unwrap().id;
    let manual = h
        .ok(
            "add_clip",
            json!({"media_id": voice.id, "track_id": sfx, "start": 3.0}),
        )
        .await;
    h.ok("set_project", json!({ "finish": true })).await;
    assert_eq!(count(&h.engine.state().project), 2);

    h.ok("set_project", json!({ "finish": false })).await;
    let project = h.engine.state().project;
    let kept = &project.tracks.iter().find(|t| t.id == sfx).unwrap().clips;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id.to_string(), manual["clip_id"].as_str().unwrap());
    assert_eq!(kept[0].start, 3.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn project_settings_track_destination() {
    let Some(h) = start().await else { return };
    let before = h.ok("get_project", json!({})).await;
    h.ok(
        "set_publish",
        json!({
            "destination": "web"
        }),
    )
    .await;
    let after = h.ok("get_project", json!({})).await;
    let settings = &after["review_settings"];
    assert_eq!(settings["destination"], "web");
    assert_eq!(settings["limits"]["voice_margin_db"], 8.0);
    assert_ne!(settings["version"], before["review_settings"]["version"]);
}
