//! Parcours complet avec le vrai ffmpeg (ignoré s'il est absent).

#![allow(clippy::unwrap_used)]

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};

use kadra_core::{
    command::Origin,
    engine::{Event, Replacement, Rewording, SceneChange, SceneOrder, ShortSpec},
    ffmpeg::Ffmpeg,
    intent::EditIntent,
    jobs::{Job, JobStatus},
    model::TrackRole,
    render::{ExportOptions, Preset, Quality},
    storage,
    synth::{Effect, Sound, Style},
    transcribe::Hints,
    Engine, Error,
};

use serde_json::json;

fn binaries() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries")
}

fn ffmpeg() -> Option<Ffmpeg> {
    let found = Ffmpeg::discover(&[binaries()]).ok();
    if found.is_none() {
        eprintln!("ffmpeg absent : test ignoré");
    }

    found
}

/// Génère un fichier de test.
fn generate(target: &Path, args: &[&str]) {
    let exe = std::fs::read_dir(binaries())
        .ok()
        .and_then(|mut dir| {
            dir.find_map(|e| {
                let path = e.ok()?.path();
                let name = path.file_name()?.to_str()?;
                name.starts_with("ffmpeg").then(|| path.clone())
            })
        })
        .unwrap_or_else(|| "ffmpeg".into());

    let status = Command::new(exe)
        .args(["-v", "error", "-y"])
        .args(args)
        .arg(target)
        .status()
        .unwrap();

    assert!(status.success());
}

fn video(target: &Path) {
    let args = "-f lavfi -i testsrc=s=640x360:r=25:d=4 -f lavfi -i sine=f=300:d=4 \
                -pix_fmt yuv420p -c:v libx264 -preset ultrafast -shortest";
    generate(target, &args.split_whitespace().collect::<Vec<_>>());
}

/// 1 s de son, 1 s de silence, 1 s de son.
fn voice(target: &Path) {
    let source = "aevalsrc='0.4*sin(2*PI*440*t)*(lt(t,1)+gte(t,2))':d=3:s=48000";
    generate(target, &["-f", "lavfi", "-i", source]);
}

fn edit(engine: &Engine, json: serde_json::Value) -> uuid::Uuid {
    let intent: EditIntent = serde_json::from_value(json).unwrap();
    engine.edit(intent, Origin::Ui).unwrap().clip_id.unwrap()
}

async fn wait(engine: &Engine, id: uuid::Uuid) -> Job {
    // whisper peut mettre une minute sur une machine chargée.
    for _ in 0..3000 {
        let job = engine.jobs().get(id).unwrap();
        if job.status != JobStatus::Running {
            return job;
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    panic!("tâche trop longue");
}

async fn wait_for_proxies(engine: &Engine) {
    for _ in 0..600 {
        let media = engine.state().project.media;
        if media.iter().all(|m| m.proxy_path.is_some()) {
            return;
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    panic!("proxies trop longs : {:?}", engine.jobs().list());
}

fn open(ffmpeg: Ffmpeg, dir: &Path) -> Arc<Engine> {
    Engine::new(ffmpeg, &[binaries()], dir).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn waveform_and_filmstrip() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let engine = open(ffmpeg, dir.path());
    let root = engine.dir();
    std::fs::create_dir_all(root.join("media")).unwrap();
    voice(&root.join("media/voix.wav"));
    video(&root.join("media/film.mp4"));

    let import = |path| engine.import_media(Path::new(path), Origin::Mcp);
    let sound = import("media/voix.wav").await.unwrap();
    let film = import("media/film.mp4").await.unwrap();
    wait_for_proxies(&engine).await;

    let peaks = engine.waveform(sound.id).await.unwrap();
    assert_eq!(peaks.len(), 150);
    assert!(peaks[25] > 80 && peaks[75] < 5 && peaks[125] > 80);
    assert_eq!(engine.waveform(sound.id).await.unwrap(), peaks);

    let strip = engine.filmstrip(film.id).await.unwrap();
    assert!(root.join(&strip.path).is_file());
    assert_eq!((strip.count, strip.width, strip.height), (8, 128, 72));
    assert!(engine.filmstrip(sound.id).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn captions_and_silences() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    voice(&dir.path().join("voix.wav"));
    let engine = open(ffmpeg, dir.path());
    let media = engine
        .import_media(&dir.path().join("voix.wav"), Origin::Ui)
        .await
        .unwrap()
        .id;

    edit(&engine, json!({"type": "add_clip", "media_id": media}));
    assert!(engine.transcript(media).is_err());
    let captions = || engine.add_captions(Default::default(), Default::default(), None, Origin::Ui);
    assert!(captions().is_err());

    let cache = dir.path().join(".kadra/transcripts");
    std::fs::create_dir_all(&cache).unwrap();
    let transcript = json!({"language": "fr", "words": [
        {"start": 0.1, "end": 0.5, "text": "Bonjour"},
        {"start": 2.1, "end": 2.6, "text": "euh"},
        {"start": 2.6, "end": 2.9, "text": "salut"},
    ]});

    std::fs::write(cache.join(format!("{media}.json")), transcript.to_string()).unwrap();
    assert_eq!(captions().unwrap(), 2);
    assert_eq!(engine.find_hesitations().len(), 2);

    // 1 s de silence, moins la respiration.
    let saved = engine.cut_silences(Origin::Ui).await.unwrap();
    assert!((saved - 0.8).abs() < 0.1, "gagné {saved}");
    let project = engine.state().project;
    assert_eq!(project.tracks[1].clips.len(), 2);
    let words = engine.timeline_words();
    assert!((words[1].start - 1.3).abs() < 0.1, "{words:?}");
    assert!(engine.cut_silences(Origin::Ui).await.is_err());
}

/// Ignoré sans whisper ; vérifie surtout que le programme tourne et se laisse lire.
#[tokio::test(flavor = "multi_thread")]
async fn transcription_runs() {
    let Some(ffmpeg) = ffmpeg() else { return };
    if !binaries().join("whisper/model.bin").is_file() {
        eprintln!("whisper absent : test ignoré");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    voice(&dir.path().join("voix.wav"));
    let engine = open(ffmpeg, dir.path());
    let media = engine
        .import_media(&dir.path().join("voix.wav"), Origin::Ui)
        .await
        .unwrap()
        .id;

    let hints = Hints {
        language: Some("fr".into()),
        vocabulary: vec!["Moov Money".into(), "L'été à Ouagadougou".into()],
        script: None,
    };
    let job = engine.start_transcription(media, hints).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    assert!(engine.transcript(media).is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn cleaning_replaces_the_sound_everywhere() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    voice(&dir.path().join("voix.wav"));
    video(&dir.path().join("scène.mp4"));
    let engine = open(ffmpeg.clone(), dir.path());

    for (name, start) in [("voix.wav", 0.0), ("scène.mp4", 0.0)] {
        let path = dir.path().join(name);
        let id = engine.import_media(&path, Origin::Ui).await.unwrap().id;

        edit(
            &engine,
            json!({"type": "add_clip", "media_id": id, "start": start}),
        );
    }

    wait_for_proxies(&engine).await;
    let before = engine.state().project;

    // La piste voix d'abord ; l'original reste dans le projet.
    assert_eq!(engine.clean_timeline(Origin::Ui).await.unwrap(), 1);
    let after = engine.state().project;
    assert_eq!(after.media.len(), 3);
    let clean = &after.media[2];
    assert_eq!(clean.file_name(), "voix-nettoyee.wav");
    assert_eq!(after.tracks[2].clips[0].media_id, Some(clean.id));

    assert_eq!(
        after.tracks[2].clips[0].out_point,
        before.tracks[2].clips[0].out_point
    );

    let info = ffmpeg.probe(&dir.path().join(&clean.path)).await.unwrap();
    assert!((info.duration - 3.0).abs() < 0.01, "{info:?}");
    assert!(engine.clean_timeline(Origin::Ui).await.is_err());
    assert!(engine.start_cleaning(clean.id, true, Origin::Ui).is_err());

    // Une vidéo garde son image.
    let job = engine
        .start_cleaning(before.media[1].id, true, Origin::Ui)
        .unwrap();

    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let item = engine.state().project.media[3].clone();
    assert_eq!(job.media_id, Some(item.id));
    let info = ffmpeg.probe(&dir.path().join(&item.path)).await.unwrap();
    assert!(info.has_audio && info.width == 640, "{info:?}");
    assert!((info.duration - item.duration).abs() < 0.05, "{info:?}");

    // Une seule annulation par nettoyage.
    engine.undo().unwrap();
    engine.undo().unwrap();
    assert_eq!(engine.state().project.tracks, before.tracks);
    assert_eq!(engine.state().project.media.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn framing_speed_and_stills() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    video(&dir.path().join("a.mp4"));

    for image in ["photo.png", "photo.jpg"] {
        let source = "-f lavfi -i testsrc=s=801x601:d=1 -frames:v 1";
        let args: Vec<&str> = source.split_whitespace().collect();
        generate(&dir.path().join(image), &args);
    }

    let engine = open(ffmpeg.clone(), dir.path());
    let mut ids = Vec::new();

    for name in ["a.mp4", "photo.png", "photo.jpg"] {
        let path = dir.path().join(name);
        ids.push(engine.import_media(&path, Origin::Ui).await.unwrap().id);
    }

    wait_for_proxies(&engine).await;
    let media = engine.state().project.media;
    assert!(media.iter().all(|m| m.thumbnail_path.is_some()));

    for (item, ext) in [(&media[1], "png"), (&media[2], "jpg")] {
        assert_eq!(item.proxy_path.as_ref().unwrap().extension().unwrap(), ext);
    }

    engine.media_sheet(ids[1], None, None, 6).await.unwrap();

    let clips: Vec<_> = ids
        .iter()
        .map(|id| edit(&engine, json!({"type": "add_clip", "media_id": id})))
        .collect();

    edit(
        &engine,
        json!({"type": "set_speed", "clip_id": clips[0], "speed": 2}),
    );

    for (clip, fit) in clips.iter().zip(["contain", "cover", "blur"]) {
        edit(
            &engine,
            json!({"type": "set_framing", "clip_id": clip, "fit": fit, "zoom": 1.0,
                   "zoom_end": 1.3, "x": 0.2}),
        );
    }

    edit(
        &engine,
        json!({"type": "split_clip", "clip_id": clips[0], "at": 1.0}),
    );

    edit(
        &engine,
        json!({"type": "set_framing", "clip_id": clips[0], "zoom": 1.5}),
    );

    let duration = engine.state().duration;
    assert!((duration - 10.0).abs() < 0.1, "{duration}");

    for time in [0.5, 1.5, 4.0, 9.0] {
        assert!(engine.frame_png(time).await.unwrap().len() > 1000, "{time}");
    }

    let job = engine.start_render(Quality::Preview, None).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let info = ffmpeg
        .probe(&dir.path().join(job.output.unwrap()))
        .await
        .unwrap();

    assert!((info.duration - duration).abs() < 0.1, "{info:?}");
    assert!(info.has_audio);
}

#[tokio::test(flavor = "multi_thread")]
async fn transitions_and_animated_texts() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    video(&dir.path().join("a.mp4"));
    let engine = open(ffmpeg.clone(), dir.path());
    let media = engine
        .import_media(&dir.path().join("a.mp4"), Origin::Ui)
        .await
        .unwrap()
        .id;

    let kinds = [
        "crossfade",
        "slide_left",
        "slide_right",
        "slide_up",
        "slide_down",
        "flash",
    ];

    edit(
        &engine,
        json!({"type": "add_clip", "media_id": media, "out_point": 1}),
    );

    for kind in kinds {
        let clip = edit(
            &engine,
            json!({"type": "add_clip", "media_id": media, "out_point": 1}),
        );

        edit(
            &engine,
            json!({"type": "set_transition", "clip_id": clip, "kind": kind}),
        );
    }

    let bare = engine.frame_png(0.5).await.unwrap();
    for (second, animation) in ["pop", "slide", "highlight", "word", "reveal"]
        .iter()
        .enumerate()
    {
        edit(
            &engine,
            json!({"type": "add_text", "content": "Un deux\ntrois", "start": second,
                   "duration": 1, "preset": "boxed", "animation": animation}),
        );
    }

    let texted = engine.frame_png(0.5).await.unwrap();
    assert!(bare != texted, "le texte animé doit se voir");

    for second in 1..=6 {
        engine.frame_png(f64::from(second) + 0.1).await.unwrap();
    }

    let job = engine.start_render(Quality::Preview, None).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let output = dir.path().join(job.output.unwrap());
    assert!((ffmpeg.probe(&output).await.unwrap().duration - 7.0).abs() < 0.1);
}

#[tokio::test(flavor = "multi_thread")]
async fn contact_sheet_of_a_video() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    video(&dir.path().join("a.mp4"));
    voice(&dir.path().join("b.wav"));
    let engine = open(ffmpeg, dir.path());
    let found = engine.list_files().await.unwrap();

    assert_eq!(
        found.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["a.mp4", "b.wav"]
    );

    let import = |name: &str| {
        let (engine, path) = (Arc::clone(&engine), dir.path().join(name));
        async move { engine.import_media(&path, Origin::Ui).await.unwrap().id }
    };

    let (video, voice) = (import("a.mp4").await, import("b.wav").await);

    for count in [1, 6] {
        let jpg = engine.media_sheet(video, None, None, count).await.unwrap();
        assert_eq!(jpg[..2], [0xFF, 0xD8], "{count} images");
    }

    // Jusqu'à la toute fin du fichier.
    engine
        .media_sheet(video, Some(3.9), Some(4.0), 3)
        .await
        .unwrap();

    assert!(engine.media_sheet(voice, None, None, 4).await.is_err());
    assert!(engine
        .list_files()
        .await
        .unwrap()
        .iter()
        .all(|f| f.imported));
}

#[tokio::test(flavor = "multi_thread")]
async fn import_edit_export() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let outside = tempfile::tempdir().unwrap();
    // Espaces, accents et apostrophe dans les chemins.
    let dir = outside.path().join("mon projet d'été");
    let clip_file = outside.path().join("scène 1.mp4");
    let voice_file = outside.path().join("voix.wav");
    video(&clip_file);
    voice(&voice_file);

    let engine = open(ffmpeg.clone(), &dir);
    let scene = engine.import_media(&clip_file, Origin::Ui).await.unwrap();
    let voice = engine.import_media(&voice_file, Origin::Ui).await.unwrap();

    assert_eq!(
        (scene.width, scene.height, scene.has_audio),
        (640, 360, true)
    );

    assert!(!voice.has_video());
    assert!(
        dir.join(&scene.path).is_file(),
        "le média est copié dans le projet"
    );

    wait_for_proxies(&engine).await;
    let state = engine.state();

    for media in &state.project.media {
        let proxy = media.proxy_path.as_ref().unwrap();
        let info = ffmpeg.probe(&dir.join(proxy)).await.unwrap();
        assert!((info.duration - media.duration).abs() < 0.2);

        if media.has_video() {
            assert_eq!(info.height, 540);
            assert!(dir.join(media.thumbnail_path.as_ref().unwrap()).is_file());
        }
    }

    // Montage : deux scènes, un texte piégeux, voix et musique (donc ducking).
    let music = state.project.tracks[3].id;
    let first = edit(
        &engine,
        json!({"type": "add_clip", "media_id": scene.id, "out_point": 2.0}),
    );

    for clip in [
        json!({"type": "add_clip", "media_id": scene.id, "in_point": 1.0}),
        json!({"type": "add_clip", "media_id": voice.id, "start": 0.5}),
        json!({"type": "add_clip", "media_id": voice.id, "track_id": music, "start": 0.0}),
        json!({
            "type": "add_text", "start": 0.2, "duration": 2.0,
            "content": "L'été : 100%\n[ça marche]; \\o/", "background": "#00000080"
        }),
        json!({
            "type": "set_audio", "clip_id": first,
            "volume_db": -3.0, "fade_in": 0.3, "fade_out": 0.3
        }),
    ] {
        edit(&engine, clip);
    }

    assert_eq!(engine.state().duration, 5.0);

    // Image.
    let png = engine.frame_png(1.0).await.unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    assert!(engine.frame_png(99.0).await.is_ok(), "noir après la fin");

    // Exports.
    for (preset, size) in [
        (Preset::Shorts, (1080, 1920)),
        (Preset::Youtube, (1920, 1080)),
    ] {
        let mut events = engine.subscribe();
        let export = Quality::Export(ExportOptions::new(preset));
        let job = engine.start_render(export, None).unwrap();
        let job = wait(&engine, job.id).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        let output = job.output.unwrap();
        let info = ffmpeg.probe(&output).await.unwrap();
        assert_eq!((info.width, info.height), size);

        assert!(
            (info.duration - 5.0).abs() < 0.05,
            "durée {}",
            info.duration
        );

        assert!((info.fps - 30.0).abs() < 0.01);
        assert!(info.has_audio);

        let mut progressed = false;
        while let Ok(event) = events.try_recv() {
            progressed |= matches!(event, Event::Job(j) if j.progress > 0.0 && j.progress < 1.0);
        }

        assert!(progressed, "la progression doit remonter");
    }

    let temp = std::fs::read_dir(dir.join(".kadra/tmp")).unwrap().count();
    assert_eq!(temp, 0, "les fichiers temporaires sont supprimés");

    // Sauvegarde puis réouverture.
    engine.save().await.unwrap();
    assert!(!engine.state().dirty);
    let reopened = storage::load(&dir).unwrap();
    assert_eq!(reopened, engine.state().project);

    // Une autre fenêtre ne peut pas l'ouvrir en même temps.
    let again = Engine::new(ffmpeg, &[], &dir);
    assert!(matches!(again, Err(Error::AlreadyOpen)));
}

#[tokio::test(flavor = "multi_thread")]
async fn files_made_by_the_interface() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let engine = open(ffmpeg, dir.path());
    let png = dir.path().join("a.png");
    generate(
        &png,
        &"-f lavfi -i testsrc=s=64x64:d=1 -frames:v 1"
            .split_whitespace()
            .collect::<Vec<_>>(),
    );

    let bytes = std::fs::read(&png).unwrap();
    let first = engine.add_media("../emoji.png", &bytes).await.unwrap();
    let second = engine.add_media("emoji.png", &bytes).await.unwrap();
    assert!(first.still && first.path != second.path);
    for item in [first, second] {
        assert!(item.path.starts_with("media"), "{:?}", item.path);
    }

    let webm = dir.path().join("micro.webm");
    generate(
        &webm,
        &"-f lavfi -i sine=d=1 -c:a libopus"
            .split_whitespace()
            .collect::<Vec<_>>(),
    );

    let voice = engine
        .add_recording(&std::fs::read(&webm).unwrap())
        .await
        .unwrap();
    assert!(voice.has_audio && voice.path.extension().unwrap() == "wav");
    assert!((voice.duration - 1.0).abs() < 0.1, "{}", voice.duration);
    assert!(engine.add_recording(b"rien").await.is_err());

    let pop = Sound::Effect {
        effect: Effect::Pop,
    };
    let sound = engine.add_sound(pop).await.unwrap();
    assert!(sound.path.ends_with("bruitage-pop.wav"));
    assert!((sound.duration - 0.18).abs() < 0.02, "{}", sound.duration);

    let music = Sound::Music {
        style: Style::Tech,
        duration: 6.0,
        seed: 4,
    };
    let music = engine.add_sound(music).await.unwrap();
    assert!((music.duration - 6.0).abs() < 0.02, "{}", music.duration);

    let order = SceneOrder {
        scene: json!({
            "duration": 1,
            "background": "#102030",
            "elements": [{ "type": "counter", "from": 0, "to": 100, "enter": "pop" }]
        }),
        theme: None,
        start: None,
        form: None,
    };
    let made = engine
        .create_scene("compteur", order, Origin::Mcp)
        .await
        .unwrap();
    assert!(made.clip_id.is_none());
    let scene = made.media;
    assert!(scene.path.ends_with("scene-compteur.mp4"));
    assert!((scene.duration - 1.0).abs() < 0.05, "{}", scene.duration);
    assert_eq!((scene.width, scene.height), (1080, 1920));

    assert!(engine.add_media("emoji.exe", &bytes).await.is_err());
    assert!(engine.add_media("faux.png", b"rien").await.is_err());
    assert!(!dir.path().join("media/faux.png").exists());
}

/// Une scène se cale sur la voix, se pose sur la vidéo et la laisse voir autour.
#[tokio::test(flavor = "multi_thread")]
async fn transparent_scenes_lie_over_the_video() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    voice(&dir.path().join("voix.wav"));
    let blue = "-f lavfi -i color=c=0x0000ff:s=540x960:r=30:d=3 -pix_fmt yuv420p -c:v libx264";
    generate(
        &dir.path().join("fond.mp4"),
        &blue.split_whitespace().collect::<Vec<_>>(),
    );
    let engine = open(ffmpeg, dir.path());
    engine.set_styles_file(dir.path().join("reglages/styles.json"));

    let import = |path| engine.import_media(Path::new(path), Origin::Mcp);
    let sound = import("voix.wav").await.unwrap().id;
    let back = import("fond.mp4").await.unwrap().id;
    edit(&engine, json!({"type": "add_clip", "media_id": sound}));
    edit(&engine, json!({"type": "add_clip", "media_id": back}));

    let cache = dir.path().join(".kadra/transcripts");
    std::fs::create_dir_all(&cache).unwrap();
    let transcript = json!({"language": "fr", "words": [
        {"start": 0.2, "end": 0.5, "text": "Voici"},
        {"start": 1.5, "end": 1.9, "text": "Orange,"},
    ]});
    std::fs::write(cache.join(format!("{sound}.json")), transcript.to_string()).unwrap();

    let order = |theme: serde_json::Value| SceneOrder {
        scene: json!({ "duration": 2, "children": [
            { "type": "rect", "width": 0.5, "height": 0.5, "color": "vif", "anim": "fade_in",
              "speed": 30, "at": { "word": "orange", "offset": -0.1 } }
        ]}),
        theme: Some(serde_json::from_value(theme).unwrap()),
        start: Some(1.0),
        form: None,
    };
    assert!(engine
        .create_scene("carre", order(json!("essai")), Origin::Mcp)
        .await
        .is_err());

    let theme = json!({ "name": "Essai", "colors": { "vif": "#F5B700" } });
    let made = engine
        .create_scene("carre", order(theme), Origin::Mcp)
        .await
        .unwrap();
    assert!(made.media.transparent && made.media.path.ends_with("scene-carre.mov"));
    assert_eq!(made.words[0].at, 0.4);

    // Posée au-dessus de la vidéo, à sa place.
    let project = engine.state().project;
    assert_eq!(project.tracks[1].name, "Scènes");
    let clip = &project.tracks[1].clips[0];
    assert_eq!((Some(clip.id), clip.start), (made.clip_id, 1.0));

    let pixels = |png: Vec<u8>| {
        let image = tiny_skia::Pixmap::decode_png(&png).unwrap();
        let at = |x: f32, y: f32| {
            let (w, h) = (image.width() as f32, image.height() as f32);
            let p = image.pixel((x * w) as u32, (y * h) as u32).unwrap();
            [p.red(), p.green(), p.blue()].map(i32::from)
        };
        (at(0.5, 0.5), at(0.1, 0.1))
    };
    let near = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 8);

    // Des couleurs exactes : sans le grain ni le vignettage de la finition.
    let plain = serde_json::from_value(json!({ "type": "set_project", "finish": false })).unwrap();
    engine.edit(plain, Origin::Mcp).unwrap();

    let (centre, corner) = pixels(engine.frame_png(1.2).await.unwrap());
    assert!(
        near(centre, [0, 0, 255]) && near(corner, [0, 0, 255]),
        "{centre:?}"
    );
    let (centre, corner) = pixels(engine.frame_png(2.0).await.unwrap());
    assert!(near(corner, [0, 0, 255]), "{corner:?}");
    assert!(near(centre, [0xF5, 0xB7, 0]), "{centre:?}");

    // Reprise sur place : plus longue, sur un fond, et l'ancienne version s'en va.
    let clip_id = made.clip_id.unwrap();
    let recipe = engine.scene_recipe(clip_id).unwrap();
    assert_eq!(recipe.name, "carre");
    edit(
        &engine,
        json!({"type": "set_transform", "clip_id": clip_id, "rotation": 5}),
    );
    let mut scene = recipe.scene.clone();
    (scene["duration"], scene["background"]) = (json!(2.5), json!("#203040"));
    let change = SceneChange {
        scene: Some(scene),
        ..SceneChange::default()
    };
    let again = engine
        .update_scene(clip_id, change, Origin::Ui)
        .await
        .unwrap();
    assert_eq!((again.clip_id, again.words[0].at), (Some(clip_id), 0.4));
    let project = engine.state().project;
    let clip = project.clip(clip_id).unwrap().1;
    assert_eq!((clip.start, clip.transform.rotation), (1.0, 5.0));
    assert!((clip.duration() - 2.5).abs() < 0.05, "{}", clip.duration());
    assert!(project.media(made.media.id).is_err());
    assert!(engine
        .update_scene(
            project.tracks[2].clips[0].id,
            SceneChange::default(),
            Origin::Ui
        )
        .await
        .is_err());

    // Annuler rend l'ancienne.
    engine.undo().unwrap();
    let project = engine.state().project;
    assert_eq!(
        project.clip(clip_id).unwrap().1.media_id,
        Some(made.media.id)
    );
    for _ in 0..2 {
        engine.undo().unwrap();
    }

    // L'aperçu garde la transparence.
    wait_for_proxies(&engine).await;
    let scene = engine.state().project.media[2].clone();
    assert_eq!(scene.proxy_path.unwrap().extension().unwrap(), "webm");
    assert_eq!(scene.thumbnail_path.unwrap().extension().unwrap(), "png");

    // Le thème est retenu, et la place prise ouvre une autre piste.
    let (sheet, times) = engine
        .preview_scene(&order(json!("essai")), vec![0.1, 1.0])
        .await
        .unwrap();
    let sheet = tiny_skia::Pixmap::decode_png(&sheet).unwrap();
    assert_eq!((sheet.width(), sheet.height()), (405 * 2 + 6, 720));
    assert_eq!(times.len(), 2);

    // L'aperçu animé de l'interface : un en-tête, puis toutes les images.
    let reel = engine.scene_reel(&order(json!("essai"))).await.unwrap();
    let head: Vec<u32> = reel[..16]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    assert_eq!(head, [240, 427, 15, 30]);
    assert_eq!(reel.len(), 16 + 240 * 427 * 4 * 30);

    engine
        .create_scene("carre", order(json!("essai")), Origin::Mcp)
        .await
        .unwrap();
    let project = engine.state().project;
    let scenes = project.tracks.iter().filter(|t| t.name == "Scènes");
    assert_eq!(scenes.count(), 2);
}

/// ffmpeg accepte chaque effet, chaque transition et chaque mouvement.
#[tokio::test(flavor = "multi_thread")]
async fn movement_effects_and_transitions() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    video(&dir.path().join("film.mp4"));
    let engine = open(ffmpeg, dir.path());
    let media = engine
        .import_media(Path::new("film.mp4"), Origin::Mcp)
        .await
        .unwrap();

    for (index, kind) in [
        "crossfade",
        "slide_up",
        "flash",
        "black",
        "zoom",
        "wipe_left",
        "wipe_right",
        "wipe_up",
        "wipe_down",
        "circle",
    ]
    .into_iter()
    .enumerate()
    {
        let start = index as f64;
        let fit = if index % 2 == 0 { "cover" } else { "overlay" };
        let id = edit(
            &engine,
            json!({"type": "add_clip", "media_id": media.id, "start": start, "out_point": 1.0}),
        );

        for action in [
            json!({"type": "set_transition", "clip_id": id, "kind": kind}),
            json!({"type": "set_framing", "clip_id": id, "fit": fit}),
            json!({"type": "set_transform", "clip_id": id, "opacity": 0.8, "rotation": 5.0}),
            json!({
                "type": "set_effects", "clip_id": id,
                "brightness": 1.1, "saturation": 0.5, "warmth": 0.3, "blur": 0.1
            }),
        ] {
            edit(&engine, action);
        }

        if index % 3 == 0 {
            for property in ["x", "y", "scale", "rotation", "opacity", "volume"] {
                edit(
                    &engine,
                    json!({
                        "type": "set_keyframes", "clip_id": id, "property": property,
                        "keyframes": [
                            {"time": 0.0, "value": 0.1},
                            {"time": 0.5, "value": 0.6, "easing": "linear"},
                            {"time": 0.9, "value": 0.3, "easing": "hold"}
                        ]
                    }),
                );
            }
        }

        // Une image au milieu de la transition.
        let png = engine.frame_png(start + 0.2).await;
        assert!(png.unwrap().starts_with(b"\x89PNG"), "{kind}");
    }

    let job = engine.start_render(Quality::Preview, None).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
}

#[tokio::test(flavor = "multi_thread")]
async fn analysis() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    voice(&dir.path().join("voix.wav"));
    let engine = open(ffmpeg, dir.path());
    let media = engine
        .import_media(Path::new("voix.wav"), Origin::Mcp)
        .await
        .unwrap();

    assert_eq!(
        media.path,
        Path::new("voix.wav"),
        "déjà dans le projet : pas de copie"
    );

    let silences = engine.detect_silences(media.id, -35.0, 0.4).await.unwrap();
    assert_eq!(silences.len(), 1);
    assert!((silences[0].start - 1.0).abs() < 0.05 && (silences[0].end - 2.0).abs() < 0.05);

    let loudness = engine.loudness(media.id).await.unwrap();
    assert!(
        (-30.0..0.0).contains(&loudness.integrated_lufs),
        "{loudness:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_an_export_leaves_nothing() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    video(&dir.path().join("a.mp4"));
    let engine = open(ffmpeg, dir.path());
    let media = engine
        .import_media(Path::new("a.mp4"), Origin::Mcp)
        .await
        .unwrap();

    wait_for_proxies(&engine).await;
    for _ in 0..10 {
        edit(&engine, json!({"type": "add_clip", "media_id": media.id}));
    }

    let export = Quality::Export(ExportOptions::new(Preset::Shorts));
    let job = engine.start_render(export, None).unwrap();
    assert!(engine.start_render(export, None).is_err(), "déjà en cours");
    tokio::time::sleep(Duration::from_millis(300)).await;
    engine.jobs().cancel(job.id).unwrap();
    assert_eq!(wait(&engine, job.id).await.status, JobStatus::Cancelled);
    let exported = std::fs::read_dir(dir.path().join("exports")).map_or(0, Iterator::count);
    assert_eq!(exported, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_cannot_import_outside_the_project() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.mp4");
    std::fs::write(&secret, "x").unwrap();
    let engine = open(ffmpeg, &outside.path().join("projet"));

    for path in [secret.as_path(), Path::new("../secret.mp4")] {
        let error = engine.import_media(path, Origin::Mcp).await.unwrap_err();
        assert!(matches!(error, Error::PathForbidden(_)), "{error}");
    }

    let not_media = Path::new(".kadra.json");
    let error = engine
        .import_media(not_media, Origin::Mcp)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Invalid(_)), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_media_is_not_kept() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let outside = tempfile::tempdir().unwrap();
    let fake = outside.path().join("faux.mp4");
    std::fs::write(&fake, "pas une vidéo").unwrap();
    let dir = outside.path().join("projet");
    let engine = open(ffmpeg, &dir);
    assert!(engine.import_media(&fake, Origin::Ui).await.is_err());
    assert!(engine.state().project.media.is_empty());
    assert_eq!(std::fs::read_dir(dir.join("media")).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn autosave_writes_the_project() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let engine = open(ffmpeg, dir.path());
    tokio::spawn(Arc::clone(&engine).autosave());

    edit(
        &engine,
        json!({"type": "add_text", "start": 0.0, "duration": 1.0, "content": "Salut"}),
    );

    assert!(engine.state().dirty);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!engine.state().dirty);
    let saved = kadra_core::storage::load(dir.path()).unwrap();
    assert_eq!(saved.duration(), 1.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn confirmation() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let engine = open(ffmpeg, dir.path());

    for accepted in [true, false] {
        let mut events = engine.subscribe();
        let asking = Arc::clone(&engine);
        let task =
            tokio::spawn(async move { asking.confirm("Exporter ?".into(), "a.mp4".into()).await });
        let Ok(Event::Confirm(request)) = events.recv().await else {
            panic!("pas de demande")
        };

        engine.resolve_confirmation(request.id, accepted);
        assert_eq!(task.await.unwrap().is_ok(), accepted);
    }
}

#[tokio::test]
async fn long_video_becomes_shorts() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let engine = open(ffmpeg, dir.path());

    let long = dir.path().join("long.mp4");
    generate(
        &long,
        &"-f lavfi -i testsrc=s=320x180:d=12:r=30 -f lavfi -i sine=d=12 -shortest -c:v libx264 -c:a aac"
            .split_whitespace()
            .collect::<Vec<_>>(),
    );
    let media = engine
        .import_media(Path::new("long.mp4"), Origin::Mcp)
        .await
        .unwrap();

    let spec = |name: &str, start: f64, end: f64| ShortSpec {
        name: name.into(),
        start,
        end,
    };

    let made = engine
        .make_shorts(
            media.id,
            &[spec("Le début", 0.0, 4.0), spec("Le début", 6.0, 10.5)],
        )
        .await
        .unwrap();
    let folders: Vec<&str> = made.iter().map(|s| s.folder.as_str()).collect();
    assert_eq!(folders, ["Le début", "Le début-2"]);
    assert_eq!(engine.shorts(), made);

    // Chaque short est un projet vertical avec son seul extrait, posé sur la vidéo.
    let short = engine.short_dir("Le début-2").unwrap();
    let project = kadra_core::storage::load(&short).unwrap();
    assert_eq!((project.width, project.height), (1080, 1920));
    assert_eq!(project.media.len(), 1);
    assert!(
        (project.media[0].duration - 4.5).abs() < 0.1,
        "{}",
        project.media[0].duration
    );
    assert!(project.media[0].has_audio);
    assert!((project.duration() - project.media[0].duration).abs() < 1e-9);

    let bad = [spec("Trop court", 1.0, 2.0)];
    assert!(engine.make_shorts(media.id, &bad).await.is_err());
    let outside = [spec("Dehors", 10.0, 20.0)];
    assert!(engine.make_shorts(media.id, &outside).await.is_err());
    assert_eq!(engine.shorts().len(), 2);

    // Un short sait d'où il vient.
    assert!(engine.parent_project().is_none());
    engine.open_project(&short).await.unwrap();
    let parent = engine.parent_project().unwrap();
    assert_eq!(parent, dunce::canonicalize(dir.path()).unwrap());
}

/// Le parcours du retour d'usage : transcrire, nettoyer, corriger, sous-titrer.
#[tokio::test(flavor = "multi_thread")]
async fn a_cleaned_voice_keeps_its_words_and_its_track() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    voice(&dir.path().join("voix.wav"));
    let engine = open(ffmpeg, dir.path());
    let path = dir.path().join("voix.wav");
    let id = engine.import_media(&path, Origin::Ui).await.unwrap().id;
    edit(&engine, json!({"type": "add_clip", "media_id": id}));

    let captions =
        |zone| engine.add_captions(Default::default(), Default::default(), zone, Origin::Mcp);
    let error = captions(None).unwrap_err().to_string();
    assert!(error.contains(&id.to_string()), "{error}");

    let cache = dir.path().join(".kadra/transcripts");
    std::fs::create_dir_all(&cache).unwrap();
    let write = |words: serde_json::Value| {
        let text = json!({"language": "fr", "words": words}).to_string();
        std::fs::write(cache.join(format!("{id}.json")), text).unwrap();
    };

    // Comparer sans remplacer : le clip garde l'original.
    let job = engine.start_cleaning(id, false, Origin::Mcp).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let clean = job.media_id.unwrap();
    let project = engine.state().project;
    assert_eq!(project.tracks[2].clips[0].media_id, Some(id));
    assert!(project.tracks.iter().all(|t| !t.muted));

    let clip = project.tracks[2].clips[0].id;
    edit(
        &engine,
        json!({"type": "replace_media", "clip_id": clip, "media_id": clean}),
    );

    // Une transcription de l'original finie après le nettoyage sert quand même.
    write(json!([
        {"start": 0.2, "end": 0.6, "text": "Avec"},
        {"start": 0.6, "end": 0.9, "text": "mauva"},
        {"start": 0.9, "end": 1.3, "text": "monnaie."},
    ]));
    assert_eq!(engine.transcript(clean).unwrap().words.len(), 3);

    let fix = [Replacement {
        from: "Mauva monnaie".into(),
        to: "Moov Money".into(),
    }];
    let done = engine.fix_transcript(clean, &[], &fix).await.unwrap();
    assert_eq!((done.replaced, done.words), (vec![1], 3));
    assert_eq!(engine.transcript(id).unwrap().words[1].text, "mauva");

    assert_eq!(captions(None).unwrap(), 1);
    let text = |engine: &Engine| {
        let project = engine.state().project;
        let track = project
            .tracks
            .iter()
            .find(|t| t.role == TrackRole::Captions);
        track.unwrap().clips[0].text.clone().unwrap().content
    };
    assert_eq!(text(&engine), "Avec Moov Money.");
    assert!(captions(Some((2.0, 2.5))).is_ok());
    assert_eq!(text(&engine), "Avec Moov Money.");

    // Depuis le panneau des paroles : le sous-titre suit, sa place et son allure restent.
    let speech = engine.speech();
    assert_eq!((speech.media, speech.sources[1].index), (1, 1));
    let reword = |text: &str| Rewording {
        from: speech.sources[1],
        count: 2,
        text: text.into(),
        everywhere: true,
    };
    let done = engine.reword(&reword("Wave"), Origin::Ui).await.unwrap();
    assert_eq!((done.passages, done.captions), (1, 1));
    assert_eq!(text(&engine), "Avec Wave");
    assert!(engine
        .reword(&reword("trop loin"), Origin::Ui)
        .await
        .is_err());

    // Un sous-titre retouché à la main n'est pas réécrit.
    let caption = |engine: &Engine| engine.captions()[0].id;
    let touch = json!({"type": "update_text", "clip_id": caption(&engine), "content": "Avec 🌊"});
    engine
        .edit(serde_json::from_value(touch).unwrap(), Origin::Ui)
        .unwrap();
    let one = Rewording {
        count: 1,
        ..reword("Orange")
    };
    let done = engine.reword(&one, Origin::Ui).await.unwrap();
    assert_eq!((done.passages, done.captions), (1, 0));
    assert_eq!(text(&engine), "Avec 🌊");

    // Une piste muette le dit, au lieu de prétendre que rien n'est transcrit.
    let project = engine.state().project;
    let track = project.tracks.iter().find(|t| t.role == TrackRole::Voice);
    let mute = json!({"type": "set_track", "track_id": track.unwrap().id, "muted": true});
    engine
        .edit(serde_json::from_value(mute).unwrap(), Origin::Ui)
        .unwrap();
    let error = captions(None).unwrap_err().to_string();
    assert!(error.contains("muette"), "{error}");
}

/// Essai à la main : `KADRA_VOICE=voix.wav KADRA_WORDS="WariLink, Moov Money"
/// KADRA_SCRIPT=texte.txt cargo test --test engine real_voice -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "demande une vraie voix"]
async fn real_voice() {
    let dir = tempfile::tempdir().unwrap();
    let source = std::env::var("KADRA_VOICE").unwrap();
    let path = dir.path().join("voix.wav");
    std::fs::copy(source, &path).unwrap();
    let engine = open(ffmpeg().unwrap(), dir.path());
    let media = engine.import_media(&path, Origin::Ui).await.unwrap().id;

    let hints = Hints {
        language: Some("fr".into()),
        vocabulary: std::env::var("KADRA_WORDS")
            .unwrap_or_default()
            .split(',')
            .map(str::to_owned)
            .collect(),
        script: std::env::var("KADRA_SCRIPT")
            .ok()
            .map(|path| std::fs::read_to_string(path).unwrap()),
    };

    let job = engine.start_transcription(media, hints).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);

    for word in engine.transcript(media).unwrap().words {
        println!("{:6.2} {:6.2} {}", word.start, word.end, word.text);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn importing_never_changes_the_frame_rate() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let temp = tempfile::tempdir().unwrap();
    let film = temp.path().join("film.mp4");
    let args = "-f lavfi -i testsrc=s=320x180:r=60:d=1 -pix_fmt yuv420p -c:v libx264";
    generate(&film, &args.split_whitespace().collect::<Vec<_>>());

    let engine = open(ffmpeg, &temp.path().join("projet"));
    let film = engine.import_media(&film, Origin::Ui).await.unwrap();
    edit(&engine, json!({ "type": "add_clip", "media_id": film.id }));

    assert_eq!((film.fps, engine.state().project.fps), (60.0, 30));
}

#[tokio::test]
async fn music_goes_down_under_the_voice() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("mix");

    let (speech, music) = (temp.path().join("voix.wav"), temp.path().join("fond.wav"));
    // Trois secondes de pause pour mesurer le niveau après le relâchement complet.
    let voice = "aevalsrc='0.4*sin(2*PI*440*t)*(lt(t,1)+gte(t,4))':d=5:s=48000";
    generate(&speech, &["-f", "lavfi", "-i", voice]);
    let source = "aevalsrc=0.2*sin(2*PI*200*t):d=5:s=48000";
    generate(&music, &["-f", "lavfi", "-i", source]);

    let engine = open(ffmpeg.clone(), &dir);
    let speech = engine.import_media(&speech, Origin::Ui).await.unwrap().id;
    let music = engine.import_media(&music, Origin::Ui).await.unwrap().id;

    let tracks = engine.state().project.tracks;
    let of = |role| tracks.iter().find(|t| t.role == role).unwrap().id;
    let (voice_track, music_track) = (of(TrackRole::Voice), of(TrackRole::Music));

    edit(
        &engine,
        json!({ "type": "add_clip", "media_id": speech, "track_id": voice_track }),
    );
    edit(
        &engine,
        json!({ "type": "add_clip", "media_id": music, "track_id": music_track }),
    );

    // Écart de la musique entre le silence et la parole.
    let mut lowered = Vec::new();
    for duck_db in [None, Some(0.0), Some(6.0), Some(15.0)] {
        if let Some(duck_db) = duck_db {
            let intent = json!({
                "type": "set_track", "track_id": music_track, "duck_db": duck_db
            });
            let intent: EditIntent = serde_json::from_value(intent).unwrap();
            engine.edit(intent, Origin::Ui).unwrap();
        }

        let report = engine.analyze_mix().await.unwrap();
        assert_eq!(report.voice_db.len(), 10, "{report:?}");
        assert!(report.voice_db[2] < -50.0, "silence au milieu : {report:?}");
        lowered.push(report.music_db[7] - report.music_db[1]);
    }

    assert!(lowered[0] > 5.0, "{lowered:?}");
    assert!(lowered[1].abs() <= 1.0, "{lowered:?}");
    assert!((lowered[2] - 6.0).abs() <= 1.5, "{lowered:?}");
    assert!((lowered[3] - 15.0).abs() <= 2.0, "{lowered:?}");

    let wrong = json!({ "type": "set_track", "track_id": voice_track, "duck_db": 6.0 });
    let wrong: EditIntent = serde_json::from_value(wrong).unwrap();
    assert!(engine.edit(wrong, Origin::Ui).is_err());

    // Un passage seulement.
    let part = Quality::Excerpt {
        start: 1000,
        end: 2500,
    };
    let job = engine.start_render(part, None).unwrap();
    let job = wait(&engine, job.id).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let info = ffmpeg.probe(&job.output.unwrap()).await.unwrap();
    assert!(
        (info.duration - 1.5).abs() < 0.06,
        "durée {}",
        info.duration
    );

    let after = Quality::Excerpt {
        start: 9000,
        end: 9500,
    };
    assert!(engine.start_render(after, None).is_err());

    // Préréglage d'un site, puis débit imposé.
    for (preset, bitrate_mbps) in [(Preset::Tiktok, None), (Preset::Reels, Some(5))] {
        let options = ExportOptions {
            bitrate_mbps,
            ..ExportOptions::new(preset)
        };
        let job = engine.start_render(Quality::Export(options), None).unwrap();
        let job = wait(&engine, job.id).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);

        let info = ffmpeg.probe(&job.output.unwrap()).await.unwrap();
        assert_eq!((info.width, info.height), (1080, 1920));
    }

    let options = ExportOptions {
        bitrate_mbps: Some(500),
        ..ExportOptions::new(Preset::Reels)
    };
    assert!(engine.start_render(Quality::Export(options), None).is_err());
}

/// Une scène montre les images et les dessins du projet, et rien d'autre.
#[tokio::test(flavor = "multi_thread")]
async fn scenes_show_the_pictures_of_the_project() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let green = "-f lavfi -i color=c=0x00ff00:s=200x100 -frames:v 1";
    generate(
        &dir.path().join("logo.png"),
        &green.split_whitespace().collect::<Vec<_>>(),
    );
    let triangle = "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>\
                    <path d='M0 0 L9 0 L4 8 Z'/></svg>";
    std::fs::write(dir.path().join("logo.svg"), triangle).unwrap();
    std::fs::write(dir.path().join("notes.txt"), "rien").unwrap();

    let engine = open(ffmpeg, dir.path());
    let media = engine
        .import_media(Path::new("logo.png"), Origin::Mcp)
        .await
        .unwrap();

    let order = |element: serde_json::Value| SceneOrder {
        scene: json!({ "duration": 1, "children": [element] }),
        theme: None,
        start: None,
        form: None,
    };
    let picture = |name: &str| order(json!({ "type": "image", "file": name, "width": 0.8 }));

    for name in ["logo.png", &media.id.to_string(), &media.file_name()] {
        let (sheet, _) = engine
            .preview_scene(&picture(name), vec![0.5])
            .await
            .unwrap();
        let sheet = tiny_skia::Pixmap::decode_png(&sheet).unwrap();
        let centre = sheet.pixel(sheet.width() / 2, sheet.height() / 2).unwrap();
        assert!(centre.green() > 240 && centre.red() < 15, "{centre:?}");
    }

    for (name, reason) in [
        ("absent.png", "introuvable"),
        ("../secret.png", "introuvable"),
        ("C:/Windows/secret.png", "introuvable"),
        ("notes.txt", "n'est pas une image"),
    ] {
        let refused = engine.preview_scene(&picture(name), vec![0.5]).await;
        let message = refused.unwrap_err().to_string();
        assert!(message.contains(reason), "{name} : {message}");
    }

    // Un dessin SVG en volume, si cette machine sait le dessiner.
    let logo = order(json!({ "type": "extrude", "svg": "logo.svg" }));
    if let Err(error) = engine.preview_scene(&logo, vec![0.5]).await {
        assert!(error.to_string().contains("en volume"), "{error}");
    }
    let wrong = order(json!({ "type": "extrude", "svg": "notes.txt" }));
    let refused = engine.preview_scene(&wrong, vec![0.5]).await.unwrap_err();
    assert!(refused.to_string().contains("dessin SVG"), "{refused}");
}
