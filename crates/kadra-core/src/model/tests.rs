use super::*;

pub fn media(name: &str, duration: f64, video: bool) -> MediaItem {
    MediaItem {
        id: Uuid::new_v4(),
        path: PathBuf::from("media").join(name),
        duration,
        width: if video { 1080 } else { 0 },
        height: if video { 1920 } else { 0 },
        fps: if video { 30.0 } else { 0.0 },
        has_audio: true,
        still: false,
        transparent: false,
        cleaned_from: None,
        scene: None,
        proxy_path: None,
        thumbnail_path: None,
    }
}

pub fn clip(media_id: Uuid, start: f64, in_point: f64, out_point: f64) -> Clip {
    Clip::of_media(media_id, start, in_point, out_point)
}

/// Ajoute une image fixe au projet.
pub fn still(p: &mut Project) -> Uuid {
    let item = MediaItem {
        still: true,
        transparent: false,
        cleaned_from: None,
        has_audio: false,
        ..media("photo.jpg", 4.0, true)
    };

    let id = item.id;
    p.media.push(item);
    id
}

#[test]
fn old_files_get_default_speed_and_framing() {
    let mut json = serde_json::to_value(sample()).unwrap();
    let clip = json["tracks"][1]["clips"][0].as_object_mut().unwrap();
    clip.remove("speed").unwrap();
    clip.remove("framing").unwrap();
    let p: Project = serde_json::from_value(json).unwrap();
    assert_eq!(p.tracks[1].clips[0].speed, 1.0);
    assert_eq!(p.tracks[1].clips[0].framing, Framing::default());
}

#[test]
fn speed_changes_duration_and_source_time() {
    let mut c = clip(Uuid::nil(), 1.0, 2.0, 6.0);
    c.speed = 2.0;
    c.framing.zoom_end = 2.0;
    assert_eq!((c.duration(), c.end()), (2.0, 3.0));
    assert_eq!((c.source_at(2.0), c.time_of(4.0)), (4.0, 2.0));
    let (left, right) = (c.before(2.0), c.after(2.0));
    assert_eq!((left.end(), left.out_point), (2.0, 4.0));
    assert_eq!((right.in_point, right.end()), (4.0, 3.0));
    assert_eq!((left.framing.zoom_end, right.framing.zoom), (1.5, 1.5));
}

#[test]
fn rejects_bad_speed_and_framing_but_stretches_stills() {
    for change in [
        (|c: &mut Clip| c.speed = 0.0) as fn(&mut Clip),
        |c| c.speed = f64::NAN,
        |c| c.framing.zoom = 0.5,
        |c| c.framing.x = 1.5,
    ] {
        let mut p = sample();
        change(&mut p.tracks[1].clips[0]);
        assert!(p.validate().is_err());
    }

    let mut p = sample();
    let id = still(&mut p);
    p.tracks[1].clips.push(clip(id, 8.0, 0.0, 30.0));
    p.validate().unwrap();
}

pub fn text_clip(content: &str, start: f64, duration: f64) -> Clip {
    let style = TextStyle {
        content: content.into(),
        ..TextStyle::default()
    };

    Clip::text(start, duration, style)
}

/// Texte / Vidéo (2 clips) / Voix / Musique.
pub fn sample() -> Project {
    let mut p = Project::new("Test");
    let video = media("scene.mp4", 20.0, true);
    let voice = media("voix.wav", 8.0, false);
    let music = media("musique.mp3", 60.0, false);
    p.tracks[0].clips = vec![text_clip("Bonjour", 1.0, 2.0)];
    p.tracks[1].clips = vec![
        clip(video.id, 0.0, 2.0, 6.0),
        clip(video.id, 4.0, 10.0, 14.0),
    ];

    p.tracks[2].clips = vec![clip(voice.id, 0.5, 0.0, 6.0)];
    p.tracks[3].clips = vec![clip(music.id, 0.0, 0.0, 8.0)];
    p.media = vec![video, voice, music];
    p
}

#[test]
fn sample_is_valid() {
    sample().validate().unwrap();
    assert_eq!(sample().duration(), 8.0);
}

#[test]
fn words_keep_their_lines_and_times() {
    let mut style = TextStyle {
        content: "Un  deux\ntrois".into(),
        ..TextStyle::default()
    };

    let words = style.words();
    let joined: String = words.iter().map(|w| w.separator() + &w.text).collect();
    assert_eq!(joined, "Un deux\\Ntrois");
    assert_eq!(style.word_starts(14.0), [0.0, 3.0, 8.0]);
    style.word_times = vec![0.0, 1.0, 2.0];
    assert_eq!(style.word_starts(14.0), [0.0, 1.0, 2.0]);
    let mut c = Clip::text(5.0, 3.0, style);
    c = c.after(6.5);
    let text = c.text.unwrap();
    assert_eq!(text.word_times, [0.0, 0.0, 0.5]);
}

#[test]
fn stars_mark_words() {
    let marks = |content: &str| -> Vec<(String, bool)> {
        let style = TextStyle {
            content: content.into(),
            ..TextStyle::default()
        };

        let words = style.words();
        words.into_iter().map(|w| (w.text, w.marked)).collect()
    };

    let expected = |words: &[(&str, bool)]| -> Vec<(String, bool)> {
        words.iter().map(|(w, m)| ((*w).to_owned(), *m)).collect()
    };

    assert_eq!(
        marks("un *gros secret*, oui"),
        expected(&[
            ("un", false),
            ("gros", true),
            ("secret,", true),
            ("oui", false)
        ])
    );

    // Rien à colorer : le texte garde ses astérisques.
    let plain = expected(&[("2", false), ("*", false), ("3", false), ("*", false)]);
    assert_eq!(marks("2 * 3 *"), plain);
    assert_eq!(marks("**"), expected(&[("**", false)]));
}

#[test]
fn rejects_unknown_font() {
    let mut p = sample();
    let text = p.tracks[0].clips[0].text.as_mut().unwrap();
    text.font = "Bebas Neue".into();
    p.validate().unwrap();

    let text = p.tracks[0].clips[0].text.as_mut().unwrap();
    text.font = "Comic,Sans".into();
    assert!(p.validate().is_err());
}

#[test]
fn rejects_bad_transitions() {
    let transition = |duration| {
        Some(Transition {
            kind: TransitionKind::Crossfade,
            duration,
        })
    };

    let mut p = sample();
    p.tracks[1].clips[1].transition = transition(0.5);
    p.validate().unwrap();

    for duration in [0.0, 3.0, f64::NAN] {
        p.tracks[1].clips[1].transition = transition(duration);
        assert!(p.validate().is_err());
    }

    let mut p = sample();
    p.tracks[2].clips[0].transition = transition(0.5);
    assert!(p.validate().is_err());
}

#[test]
fn rejects_overlap() {
    let mut p = sample();
    p.tracks[1].clips[1].start = 3.5;
    assert!(p.validate().is_err());
}

#[test]
fn rejects_out_of_media_and_nan() {
    let mut p = sample();
    p.tracks[2].clips[0].out_point = 8.5;
    assert!(p.validate().is_err());
    let mut p = sample();
    p.tracks[2].clips[0].start = f64::NAN;
    assert!(p.validate().is_err());
}

#[test]
fn rejects_audio_on_video_track_and_bad_color() {
    let mut p = sample();
    let voice = p.media[1].id;
    p.tracks[1].clips = vec![clip(voice, 0.0, 0.0, 1.0)];
    assert!(p.validate().is_err());

    let mut p = sample();
    if let Some(t) = p.tracks[0].clips[0].text.as_mut() {
        t.color = "red:textfile=/etc/passwd".into();
    }

    assert!(p.validate().is_err());
}

#[test]
fn rejects_media_path_outside_project() {
    let mut p = sample();
    p.media[0].path = PathBuf::from("../secret.mp4");
    assert!(p.validate().is_err());
}
