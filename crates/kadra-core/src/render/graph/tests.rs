use super::*;
use crate::model::{
    tests::{clip, sample, still, text_clip},
    Animation, Easing, Fit, Framing, Keyframe, Property, Transition, TransitionKind,
};

#[test]
fn full_timeline() {
    let plan = timeline(&sample(), (1080, 1920)).unwrap();
    assert_eq!(plan.duration, 8.0);
    assert!(plan.files[0].1.contains("Bonjour"));
    assert_eq!(plan.inputs.len(), 4);
    insta::assert_snapshot!(plan.graph);
}

#[test]
fn fades_volume_and_landscape_output() {
    let mut p = sample();
    for track in &mut p.tracks {
        track.clips[0].fade_in = 0.5;
        track.clips[0].fade_out = 0.25;
        track.clips[0].volume_db = -6.0;
    }

    if let Some(text) = p.tracks[0].clips[0].text.as_mut() {
        text.background = Some("#000000AA".into());
    }

    insta::assert_snapshot!(timeline(&p, (1920, 1080)).unwrap().graph);
}

#[test]
fn video_only_gets_silence() {
    let mut p = sample();
    p.media.iter_mut().for_each(|m| m.has_audio = false);
    p.tracks[0].clips.clear();
    p.tracks[2].clips.clear();
    p.tracks[3].clips.clear();
    insta::assert_snapshot!(timeline(&p, (1080, 1920)).unwrap().graph);
}

#[test]
fn sound_alone_is_measured_then_amplified() {
    let plan = sound(&sample()).unwrap().unwrap();
    // Deux clips vidéo, la voix et la musique.
    assert_eq!(plan.inputs.len(), 4);
    assert!(!plan.graph.contains("overlay"));
    assert!(plan.graph.ends_with("loudnorm=print_format=json[aout]"));

    let plan = timeline_with_gain(&sample(), (1080, 1920), Some(3.5)).unwrap();
    // Limité suréchantillonné, pour tenir la crête vraie sous −1 dBTP.
    assert!(plan.graph.contains(
        "volume=3.50dB,aresample=192000,alimiter=limit=0.75:level=false,aresample=48000[aout]"
    ));

    let mut silent = sample();
    silent.tracks.iter_mut().for_each(|t| t.muted = true);
    assert!(sound(&silent).unwrap().is_none());
}

#[test]
fn muted_tracks() {
    let mut p = sample();
    p.tracks.iter_mut().for_each(|t| t.muted = true);
    let plan = timeline(&p, (1080, 1920)).unwrap();
    // L'image des pistes vidéo reste ; texte et son disparaissent.
    assert_eq!(plan.inputs.len(), 2);
    assert!(!plan.graph.contains("ass="));
    assert!(plan.graph.contains("anullsrc"));
}

#[test]
fn hidden_video_tracks_keep_their_sound() {
    let mut p = sample();
    p.tracks
        .iter_mut()
        .filter(|t| t.kind == TrackKind::Video)
        .for_each(|t| t.hidden = true);

    let shown = timeline(&sample(), (1080, 1920)).unwrap();
    let plan = timeline(&p, (1080, 1920)).unwrap();

    // Plus aucune image posée sur le fond, mais tous les sons restent.
    assert!(shown.graph.contains("overlay"));
    assert!(!plan.graph.contains("overlay"));
    assert_eq!(plan.inputs.len(), shown.inputs.len());
    assert_eq!(
        plan.graph.matches("amix").count(),
        shown.graph.matches("amix").count()
    );

    let still = frame(&p, 1.0, (1080, 1920)).unwrap();
    assert!(still.inputs.is_empty());
}

#[test]
fn text_content_never_reaches_the_graph() {
    let mut p = sample();
    let evil = "':textfile=/etc/passwd,[v1]nullsink; %{pts}";
    p.tracks[0].clips = vec![text_clip(evil, 0.0, 1.0)];
    let plan = timeline(&p, (1080, 1920)).unwrap();
    assert!(!plan.graph.contains("passwd"));
    assert!(plan.files[0].1.contains("passwd"));
}

#[test]
fn text_goes_behind_the_tracks_above_it() {
    let mut p = sample();
    let mut above = Track::new(TrackKind::Video, crate::model::TrackRole::Main, "Images");
    above.clips = vec![clip(p.media[0].id, 1.0, 0.0, 2.0)];
    p.tracks.insert(0, above);

    let graph = timeline(&p, (1080, 1920)).unwrap().graph;
    let text = graph.find("ass=f=subs0.ass").unwrap();
    let image = graph.rfind("overlay=").unwrap();
    assert!(text < image, "{graph}");
}

#[test]
fn single_frame() {
    let plan = frame(&sample(), 1.5, (540, 960)).unwrap();
    assert_eq!(plan.inputs.len(), 1);
    assert!((plan.inputs[0].seek - 3.5).abs() < 1e-9);
    insta::assert_snapshot!(plan.graph);
}

#[test]
fn single_frame_at_cut_uses_next_clip() {
    let plan = frame(&sample(), 4.0, (1080, 1920)).unwrap();
    assert_eq!(plan.inputs[0].seek, 10.0);
    assert!(frame(&sample(), f64::NAN, (1080, 1920)).is_err());
}

#[test]
fn framing_and_speed() {
    let mut p = sample();
    let image = still(&mut p);

    let [a, b] = &mut p.tracks[1].clips[..] else {
        panic!("deux clips attendus")
    };

    a.framing = Framing {
        fit: Fit::Contain,
        zoom: 1.5,
        zoom_end: 1.5,
        x: 0.25,
        y: 0.5,
    };

    a.speed = 2.0;
    b.framing = Framing {
        fit: Fit::Blur,
        ..Framing::default()
    };

    let mut photo = clip(image, 8.0, 0.0, 3.0);
    photo.framing.zoom = 1.4;
    photo.framing.y = 0.2;
    p.tracks[1].clips.push(photo);
    p.tracks[2].clips[0].speed = 4.0;
    p.validate().unwrap();
    let plan = timeline(&p, (1080, 1920)).unwrap();
    // L'entrée lit toute la source, quelle que soit la vitesse.
    assert!(plan.inputs.iter().any(|i| i.duration == 6.0));
    insta::assert_snapshot!(plan.graph);
    let halfway = frame(&p, 9.5, (540, 960)).unwrap();

    assert!(
        halfway.graph.contains("scale=1294:2300"),
        "{}",
        halfway.graph
    );
}

#[test]
fn transitions_and_animated_text() {
    let mut p = sample();
    let media = p.media[0].id;
    p.tracks[1].clips.push(clip(media, 8.0, 0.0, 2.0));
    p.tracks[1].clips.push(clip(media, 10.0, 5.0, 7.0));
    for (index, kind) in [
        TransitionKind::Crossfade,
        TransitionKind::SlideUp,
        TransitionKind::Flash,
    ]
    .into_iter()
    .enumerate()
    {
        let duration = 0.5;
        p.tracks[1].clips[index + 1].transition = Some(Transition { kind, duration });
    }

    if let Some(text) = p.tracks[0].clips[0].text.as_mut() {
        text.animation = Animation::Pop;
    }

    p.validate().unwrap();
    let plan = timeline(&p, (1080, 1920)).unwrap();
    assert!(plan.files[0].1.contains("Bonjour"));
    // Le premier clip se prolonge sous le fondu du deuxième.
    assert!(plan
        .inputs
        .iter()
        .any(|i| (i.seek, i.duration) == (2.0, 4.5)));

    insta::assert_snapshot!(plan.graph);

    let middle = frame(&p, 4.2, (1080, 1920)).unwrap();
    assert_eq!(middle.inputs.len(), 2);
    assert!(middle.graph.contains("colorchannelmixer=aa=0.4000"));
    let text = frame(&p, 1.5, (1080, 1920)).unwrap();
    assert!(text.graph.contains("setpts=PTS+1.500000/TB,ass="));
}

#[test]
fn movement_effects_and_masks() {
    let mut p = sample();
    let [a, b] = &mut p.tracks[1].clips[..] else {
        panic!("deux clips attendus")
    };

    a.transform.rotation = 12.0;
    a.transform.opacity = 0.5;
    a.effects.saturation = 0.0;
    a.effects.blur = 0.5;

    let key = |time, value| Keyframe {
        property: Property::X,
        time,
        value,
        easing: Easing::Ease,
    };

    b.set_keys(Property::X, vec![key(0.0, -0.5), key(1.0, 0.25)]);
    b.set_keys(Property::Scale, vec![key(0.5, 1.0), key(2.0, 0.3)]);
    b.set_keys(Property::Opacity, vec![key(0.0, 0.0), key(1.0, 1.0)]);
    b.set_keys(Property::Volume, vec![key(0.0, -20.0), key(1.0, 0.0)]);
    b.framing.fit = Fit::Overlay;
    b.fade_out = 0.5;
    b.transition = Some(Transition {
        kind: TransitionKind::Circle,
        duration: 0.5,
    });

    p.validate().unwrap();
    let plan = timeline(&p, (1080, 1920)).unwrap();
    insta::assert_snapshot!(plan.graph);

    let opacity = &plan
        .files
        .iter()
        .find(|(name, _)| name == "o0.txt")
        .unwrap()
        .1;
    assert_eq!(opacity.lines().count(), 120);
    assert!(opacity.contains("\n0.483333 colorchannelmixer@o0 aa 0.5000;\n"));

    let middle = frame(&p, 4.1, (1080, 1920)).unwrap().graph;
    assert!(middle.contains("xfade=transition=circleopen:duration=1.000000:offset=-0.200000"));
}

#[test]
fn contact_sheet() {
    let plan = sheet(&sample().media[0], &[0.5, 1.5, 2.5]);
    assert_eq!(plan.files[2], ("t2.txt".into(), "2.5s".into()));
    insta::assert_snapshot!(plan.graph);
}

#[test]
fn empty_timeline_is_an_error() {
    assert!(timeline(&Project::new("vide"), (1080, 1920)).is_err());
}

#[test]
fn ffmpeg_follows_the_new_keyframe_curves() {
    use crate::model::{Easing, Keyframe, Property};

    let key = |time, value, easing| Keyframe {
        property: Property::X,
        time,
        value,
        easing,
    };
    let expo = super::motion::expression(
        &[
            key(0.0, 0.0, Easing::ExpoOut),
            key(1.0, 1.0, Easing::Linear),
        ],
        "t",
    );
    assert!(expo.contains("pow(2,-10*"), "{expo}");

    // Une courbe de Bézier devient 12 morceaux droits, qui passent par ses points.
    let bezier = super::motion::expression(
        &[
            key(
                0.0,
                0.0,
                Easing::Bezier(crate::easing::EMPHASIZED_DECELERATE),
            ),
            key(1.2, 1.0, Easing::Linear),
        ],
        "t",
    );
    assert_eq!(bezier.matches("gte(t,").count(), 13, "{bezier}");
    assert!(
        bezier.contains("gte(t,0.100000)*lt(t,0.200000)"),
        "{bezier}"
    );
}

#[test]
fn the_finish_pushes_in_punches_and_grades() {
    use crate::model::Finish;

    let mut p = sample();
    let without = timeline(&p, (1080, 1920)).unwrap().graph;
    assert!(!without.contains("vignette") && !without.contains("noise"));

    p.finish = Some(Finish {
        punch_words: vec!["bonjour".into()],
        punches: vec![1.0],
        ..Finish::default()
    });
    let with = timeline(&p, (1080, 1920)).unwrap().graph;
    // Les images filmées seules : le texte, posé ensuite, garde son contraste.
    let grade = with
        .find("vignette=angle=0.4712,noise=alls=3:allf=t[")
        .unwrap();
    assert!(grade < with.find("ass=f=").unwrap(), "{with}");
    assert_eq!(with.matches("vignette").count(), 1);
    insta::assert_snapshot!("without_finish", without);
    insta::assert_snapshot!("with_finish", with);

    // Une seule image : le grossissement de cet instant, en nombre.
    let frame = frame(&p, 1.12, (1080, 1920)).unwrap().graph;
    assert!(
        frame.contains("vignette") && frame.contains("scale=w="),
        "{frame}"
    );

    // Sans push-in ni mot : seuls le grain et le vignettage restent.
    p.finish = Some(Finish {
        push_in: false,
        ..Finish::default()
    });
    let graded = timeline(&p, (1080, 1920)).unwrap().graph;
    assert_eq!(
        graded.matches("eval=frame").count(),
        without.matches("eval=frame").count()
    );
}

#[test]
fn audio_modes_leave_picture_alone() {
    use crate::model::AudioFade::*;
    let mut p = sample();
    p.tracks[1].clips.truncate(1);
    for (mode, expected) in [
        (Automatic, Some("0.020000")),
        (Disabled, None),
        (Manual(0.12), Some("0.120000")),
    ] {
        let c = &mut p.tracks[1].clips[0];
        c.audio_fade_in = Some(mode);
        c.audio_fade_out = Some(mode);
        let graph = timeline(&p, (1080, 1920)).unwrap().graph;
        let sound = graph
            .split(';')
            .find(|part| part.contains("atrim=end=4.000000"))
            .unwrap();
        let first = sound.split("afade=t=in:st=0:d=").nth(1);
        if let Some(d) = expected {
            assert!(first.unwrap().starts_with(d));
            assert!(sound.contains(&format!(
                "afade=t=out:st={:.6}:d={d}",
                4.0 - d.parse::<f64>().unwrap()
            )));
        } else {
            assert!(!sound.contains("afade="));
        }
        assert!(!graph.contains(",fade=t="));
    }
}

#[test]
fn legacy_clips_keep_shared_fades() {
    let mut value = serde_json::to_value(sample()).unwrap();
    value.as_object_mut().unwrap().remove("duck_release_ms");
    for track in value["tracks"].as_array_mut().unwrap() {
        for c in track["clips"].as_array_mut().unwrap() {
            c.as_object_mut().unwrap().remove("audio_fade_in");
            c.as_object_mut().unwrap().remove("audio_fade_out");
        }
    }
    let p: Project = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&p).unwrap(), value);
    let graph = timeline(&p, (1080, 1920)).unwrap().graph;
    assert!(!graph.contains("afade="));
    assert!(graph.contains("release=400"));
}

/// Le début du cosinus est au maximum, juste après 100 ms de silence.
#[test]
fn automatic_fade_removes_the_first_sample_jump() {
    use crate::model::AudioFade;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
    let Some(exe) = crate::ffmpeg::find_tool(&dir, "ffmpeg") else {
        return;
    };
    let jump = |mode| {
        let mut p = sample();
        p.tracks[1].clips[0].audio_fade_in = Some(mode);
        let mut builder = Builder::new(&p);
        let label = builder.audio(&p.tracks[1].clips[0], 0, (3, 123));
        let output = std::process::Command::new(&exe)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=0.5*cos(880*PI*t):s=48000:d=4",
            ])
            .args([
                "-filter_complex",
                &builder.chains[0],
                "-map",
                &format!("[{label}]"),
            ])
            .args(["-ac", "1", "-f", "f32le", "-"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let at = |i: usize| f32::from_le_bytes(output.stdout[i * 4..i * 4 + 4].try_into().unwrap());
        (at(4800) - at(4799)).abs()
    };
    assert!((jump(AudioFade::Disabled) - 0.5).abs() < 0.001);
    assert_eq!(jump(AudioFade::Automatic), 0.0);
}
