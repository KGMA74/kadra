use super::*;
use crate::model::{
    tests::{clip, media, sample, still, text_clip},
    Fit, Publish, TransitionKind,
};

/// apply change l'état, undo le restaure, redo le rétablit.
fn check(mut project: Project, command: impl EditCommand + 'static) -> Project {
    let before = project.clone();
    let mut history = History::default();
    history
        .execute(&mut project, Box::new(command), Origin::Ui)
        .unwrap();

    let after = project.clone();
    assert_ne!(after, before, "la commande doit changer le projet");
    history.undo(&mut project).unwrap();
    assert_eq!(project, before, "undo doit restaurer l'état initial");
    history.redo(&mut project).unwrap();
    assert_eq!(project, after, "redo doit rétablir l'état");
    after
}

fn check_refused(mut project: Project, command: impl EditCommand + 'static) -> Error {
    let before = project.clone();
    let mut history = History::default();
    let error = history
        .execute(&mut project, Box::new(command), Origin::Ui)
        .unwrap_err();

    assert_eq!(project, before, "un refus ne doit rien modifier");
    assert!(history.undo_label().is_none());
    error
}

#[test]
fn add_clip() {
    let p = sample();
    let (track, media) = (p.tracks[1].id, p.media[0].id);
    let after = check(p, AddClip::new(track, clip(media, 8.0, 0.0, 2.0)));
    assert_eq!(after.tracks[1].clips.len(), 3);
}

#[test]
fn remove_media_takes_its_clips_away() {
    let p = sample();
    let id = p.media[0].id;
    let after = check(p, RemoveMedia::new(id));
    assert!(after.tracks[1].clips.is_empty());
    assert!(after.media(id).is_err());
}

#[test]
fn remove_media_respects_locked_tracks() {
    let mut p = sample();
    p.tracks[1].locked = true;
    let id = p.media[0].id;
    check_refused(p, RemoveMedia::new(id));
}

#[test]
fn tracks_come_and_go() {
    let p = sample();
    let text = p.tracks[0].id;
    let sounds = Track::new(TrackKind::Audio, TrackRole::Main, "Bruitages");
    let after = check(p.clone(), AddTrack::new(sounds, 99));
    assert_eq!(after.tracks[4].name, "Bruitages");

    let after = check(p.clone(), RemoveTrack::new(text));
    assert!(after.track(text).is_err());

    let after = check(p.clone(), MoveTrack::new(text, 2));
    assert_eq!(after.tracks[2].id, text);

    let mut locked = p;
    locked.tracks[0].locked = true;
    check_refused(locked, RemoveTrack::new(text));
}

#[test]
fn a_role_must_suit_its_track() {
    let p = sample();
    let id = p.tracks[1].id;
    let settings = TrackSettings {
        role: TrackRole::Music,
        ..TrackSettings::of(&p.tracks[1])
    };

    check_refused(p, SetTrack::new(id, settings));
}

#[test]
fn project_settings() {
    let p = sample();
    let settings = ProjectSettings {
        fps: 60,
        width: 1080,
        height: 1080,
        ..ProjectSettings::of(&p)
    };

    let after = check(p.clone(), SetProject::new(settings.clone()));
    assert_eq!((after.fps, after.height), (60, 1080));

    let odd = ProjectSettings {
        width: 1081,
        ..settings
    };

    check_refused(p, SetProject::new(odd));
}

#[test]
fn replace_media() {
    let mut p = sample();
    let from = p.media[0].id;
    let copy = media("propre.mp4", 20.0, true);
    let to = copy.id;
    p.media.push(copy);
    let after = check(p, ReplaceMedia::new(from, to));
    assert!(after.tracks[1].clips.iter().all(|c| c.media_id == Some(to)));
    assert_ne!(after.tracks[2].clips[0].media_id, Some(to));
}

#[test]
fn replace_media_in_a_locked_track() {
    let mut p = sample();
    let from = p.media[0].id;
    p.tracks[1].locked = true;
    let error = check_refused(p, ReplaceMedia::new(from, Uuid::new_v4()));
    assert!(matches!(error, Error::TrackLocked(_)));
}

#[test]
fn add_clip_keeps_order() {
    let mut p = sample();
    p.tracks[1].clips.remove(0);
    let (track, media) = (p.tracks[1].id, p.media[0].id);
    let after = check(p, AddClip::new(track, clip(media, 0.0, 0.0, 2.0)));
    assert_eq!(after.tracks[1].clips[0].start, 0.0);
}

#[test]
fn add_clip_refuses_overlap() {
    let p = sample();
    let (track, media) = (p.tracks[1].id, p.media[0].id);
    check_refused(p, AddClip::new(track, clip(media, 1.0, 0.0, 2.0)));
}

#[test]
fn add_text() {
    let p = sample();
    let track = p.tracks[0].id;
    check(p, AddText::new(track, text_clip("Salut", 5.0, 1.0)));
}

#[test]
fn remove_clip() {
    let p = sample();
    let id = p.tracks[1].clips[0].id;
    let after = check(p, RemoveClip::new(id, false));
    assert_eq!(after.tracks[1].clips[0].start, 4.0);
}

#[test]
fn remove_clip_ripple() {
    let p = sample();
    let id = p.tracks[1].clips[0].id;
    let after = check(p, RemoveClip::new(id, true));
    assert_eq!(after.tracks[1].clips[0].start, 0.0);
    assert_eq!(after.tracks[3].clips[0].start, 0.0);
}

#[test]
fn move_clip_same_track() {
    let p = sample();
    let id = p.tracks[1].clips[0].id;
    let after = check(p, MoveClip::new(id, None, 9.0));
    assert_eq!(after.tracks[1].clips[1].id, id);
}

#[test]
fn move_clip_other_track() {
    let p = sample();
    let (id, to) = (p.tracks[2].clips[0].id, p.tracks[3].id);
    let after = check(p, MoveClip::new(id, Some(to), 8.0));
    assert!(after.tracks[2].clips.is_empty());
    assert_eq!(after.tracks[3].clips.len(), 2);
}

#[test]
fn move_clip_refuses_incompatible_track_and_negative_start() {
    let p = sample();
    let (id, to) = (p.tracks[2].clips[0].id, p.tracks[1].id);
    check_refused(p.clone(), MoveClip::new(id, Some(to), 20.0));
    check_refused(p.clone(), MoveClip::new(id, None, -1.0));
    check_refused(p, MoveClip::new(id, None, f64::NAN));
}

#[test]
fn trim_clip_fits_fades() {
    let mut p = sample();
    p.tracks[1].clips[0].fade_in = 1.0;
    p.tracks[1].clips[0].fade_out = 1.0;
    let id = p.tracks[1].clips[0].id;
    let after = check(p, TrimClip::new(id, 1.0, 3.0, 4.0));
    let c = &after.tracks[1].clips[0];
    assert_eq!((c.start, c.duration()), (1.0, 1.0));
    assert_eq!((c.fade_in, c.fade_out), (0.5, 0.5));
}

#[test]
fn trim_text_rebases_in_point() {
    let p = sample();
    let id = p.tracks[0].clips[0].id;
    let after = check(p, TrimClip::new(id, 0.5, -0.5, 2.0));
    let c = &after.tracks[0].clips[0];
    assert_eq!((c.start, c.in_point, c.out_point), (0.5, 0.0, 2.5));
}

#[test]
fn trim_refuses_past_media_end() {
    let p = sample();
    let id = p.tracks[1].clips[1].id;
    check_refused(p, TrimClip::new(id, 4.0, 10.0, 21.0));
}

#[test]
fn split_clip() {
    let mut p = sample();
    p.tracks[1].clips[0].fade_in = 0.5;
    p.tracks[1].clips[0].fade_out = 0.5;
    let id = p.tracks[1].clips[0].id;
    let right = Uuid::new_v4();
    let after = check(p, SplitClip::new(id, 1.5, right));
    let [l, r] = [&after.tracks[1].clips[0], &after.tracks[1].clips[1]];
    assert_eq!((l.in_point, l.out_point, l.end()), (2.0, 3.5, 1.5));

    assert_eq!(
        (r.id, r.start, r.in_point, r.out_point),
        (right, 1.5, 3.5, 6.0)
    );

    assert_eq!((l.fade_in, l.fade_out), (0.5, 0.0));
    assert_eq!((r.fade_in, r.fade_out), (0.0, 0.5));
}

#[test]
fn split_text() {
    let p = sample();
    let id = p.tracks[0].clips[0].id;
    let after = check(p, SplitClip::new(id, 1.5, Uuid::new_v4()));
    let r = &after.tracks[0].clips[1];
    assert_eq!((r.start, r.in_point, r.out_point), (1.5, 0.0, 1.5));
}

#[test]
fn split_refuses_outside_or_at_edge() {
    let p = sample();
    let id = p.tracks[1].clips[0].id;

    for at in [0.0, 4.0, 12.0, f64::NAN] {
        check_refused(p.clone(), SplitClip::new(id, at, Uuid::new_v4()));
    }
}

#[test]
fn update_text() {
    let p = sample();
    let id = p.tracks[0].clips[0].id;

    let style = TextStyle {
        content: "Nouveau".into(),
        ..TextStyle::default()
    };

    check(p.clone(), UpdateText::new(id, style.clone()));
    // Un clip vidéo n'accepte pas de texte.
    let video = p.tracks[1].clips[0].id;
    check_refused(p, UpdateText::new(video, style));
}

#[test]
fn set_audio() {
    let p = sample();
    let id = p.tracks[3].clips[0].id;
    check(p.clone(), SetAudio::new(id, -12.0, 0.5, 1.0, [None; 2]));
    check_refused(p, SetAudio::new(id, 40.0, 0.0, 0.0, [None; 2]));
}

#[test]
fn set_framing() {
    let p = sample();
    let framing = Framing {
        fit: Fit::Blur,
        zoom_end: 1.5,
        ..Framing::default()
    };

    check(p.clone(), SetFraming::new(p.tracks[1].clips[0].id, framing));
    check_refused(p.clone(), SetFraming::new(p.tracks[2].clips[0].id, framing));

    let too_far = Framing {
        zoom: 50.0,
        ..framing
    };

    check_refused(p.clone(), SetFraming::new(p.tracks[1].clips[0].id, too_far));
}

#[test]
fn set_transition_shrinks_with_its_clip() {
    let p = sample();
    let id = p.tracks[1].clips[1].id;

    let transition = Some(Transition {
        kind: TransitionKind::SlideLeft,
        duration: 1.0,
    });

    let after = check(p.clone(), SetTransition::new(id, transition));
    let after = check(after, TrimClip::new(id, 4.0, 10.0, 10.5));
    let kept = after.tracks[1].clips[1].transition.unwrap();
    assert_eq!(kept.duration, 0.5);
    let after = check(after, SetTransition::new(id, None));
    assert!(after.tracks[1].clips[1].transition.is_none());

    check_refused(
        p.clone(),
        SetTransition::new(p.tracks[0].clips[0].id, transition),
    );
}

#[test]
fn set_speed() {
    let p = sample();
    let id = p.tracks[1].clips[0].id;

    let spans = |p: &Project| -> Vec<(f64, f64)> {
        let clips = &p.tracks[1].clips;
        clips.iter().map(|c| (c.start, c.end())).collect()
    };

    let after = check(p.clone(), SetSpeed::new(id, 2.0, true));
    assert_eq!(spans(&after), [(0.0, 2.0), (2.0, 6.0)]);
    let after = check(p.clone(), SetSpeed::new(id, 2.0, false));
    assert_eq!(spans(&after), [(0.0, 2.0), (4.0, 8.0)]);
    let after = check(p.clone(), SetSpeed::new(id, 0.5, true));
    assert_eq!(spans(&after), [(0.0, 8.0), (8.0, 12.0)]);
    // Sans décaler la suite, le ralenti la recouvrirait.
    check_refused(p.clone(), SetSpeed::new(id, 0.5, false));
    for speed in [0.0, 10.0, f64::NAN] {
        check_refused(p.clone(), SetSpeed::new(id, speed, true));
    }

    check_refused(p.clone(), SetSpeed::new(p.tracks[0].clips[0].id, 2.0, true));
}

#[test]
fn still_stretches_on_both_sides() {
    let mut p = sample();
    let image = still(&mut p);
    p.tracks[1].clips = vec![clip(image, 5.0, 0.0, 4.0)];
    let id = p.tracks[1].clips[0].id;
    let after = check(p, TrimClip::new(id, 1.0, -4.0, 20.0));
    let c = &after.tracks[1].clips[0];
    assert_eq!((c.start, c.in_point, c.end()), (1.0, 0.0, 25.0));
}

#[test]
fn import_media() {
    let p = sample();
    let duplicate = p.media[0].clone();
    check(p.clone(), ImportMedia::new(media("new.mp4", 3.0, true)));
    check_refused(p, ImportMedia::new(duplicate));
}

#[test]
fn set_track() {
    let p = sample();
    let id = p.tracks[0].id;
    let settings = TrackSettings {
        name: "Fond".into(),
        role: TrackRole::Main,
        muted: true,
        locked: true,
        hidden: false,
        duck_db: Some(6.0),
    };

    let after = check(p, SetTrack::new(id, settings));
    assert!(after.tracks[0].muted && after.tracks[0].locked);
    assert_eq!(after.tracks[0].duck_db, Some(6.0));
}

#[test]
fn cut_ranges_closes_gaps_on_every_track_but_music() {
    let p = sample();
    let after = check(p, CutRanges::new(vec![(5.0, 5.5), (1.5, 2.5)]));

    let spans = |i: usize| -> Vec<(f64, f64)> {
        let clips = &after.tracks[i].clips;
        clips.iter().map(|c| (c.start, c.end())).collect()
    };

    // Un texte est écourté, pas haché.
    assert_eq!(spans(0), [(1.0, 2.0)]);
    assert_eq!(spans(1), [(0.0, 1.5), (1.5, 3.0), (3.0, 4.0), (4.0, 6.5)]);
    assert_eq!(spans(2), [(0.5, 1.5), (1.5, 4.0), (4.0, 5.0)]);
    // La musique finissait avec le montage : écourtée, pas hachée.
    assert_eq!(spans(3), [(0.0, 6.5)]);
    // Le morceau de droite reprend la source après le passage coupé.
    assert_eq!(after.tracks[1].clips[1].in_point, 4.5);
}

#[test]
fn script_is_written_and_restored() {
    let mut p = sample();
    p.script = "Avant".into();
    let after = check(p, SetScript::new("Bonjour à tous".into()));
    assert_eq!(after.script, "Bonjour à tous");

    let mut p = sample();
    let mut long = SetScript::new("a".repeat(20_001));
    assert!(long.apply(&mut p).is_err());
}

#[test]
fn publish_info_is_written_and_restored() {
    let publish = Publish {
        destination: Some("web".into()),
        title: "Trois astuces".into(),
        description: "La troisième change tout.".into(),
        hashtags: vec!["cuisine".into()],
        link: "https://exemple.com".into(),
    };
    let after = check(sample(), SetPublish::new(publish.clone()));
    assert_eq!(after.publish, publish);

    let too_long = Publish {
        title: "a".repeat(101),
        ..Publish::default()
    };
    assert!(SetPublish::new(too_long).apply(&mut sample()).is_err());

    let spaced = Publish {
        link: "https://exemple.com bonjour".into(),
        ..Publish::default()
    };
    assert!(SetPublish::new(spaced).apply(&mut sample()).is_err());
}

#[test]
fn hashtags_are_cleaned() {
    let publish = Publish {
        hashtags: vec!["#Cuisine  #astuce".into(), "cuisine".into(), " ".into()],
        ..Publish::default()
    }
    .normalized();

    assert_eq!(publish.hashtags, ["Cuisine", "astuce"]);
}

#[test]
fn cut_captions_lose_the_words_that_are_gone() {
    let mut p = sample();
    let caption = &mut p.tracks[0].clips[0];
    (caption.start, caption.out_point) = (1.0, 4.0);
    let text = caption.text.as_mut().unwrap();
    text.content = "Alors euh *la clé* publique".into();
    text.word_times = vec![0.0, 1.0, 1.6, 2.0, 3.0];

    let after = check(p.clone(), CutRanges::new(vec![(2.0, 2.6)]));
    let cut = &after.tracks[0].clips[0];
    let text = cut.text.as_ref().unwrap();
    assert_eq!(text.content, "Alors *la* *clé* publique");
    assert_eq!((cut.start, cut.out_point), (1.0, 3.4));
    let rounded: Vec<f64> = text.word_times.iter().map(|t| (t * 10.0).round()).collect();
    assert_eq!(rounded, [0.0, 10.0, 14.0, 24.0]);

    // Plus aucun mot : le sous-titre disparaît.
    let after = check(p, CutRanges::new(vec![(0.9, 4.2)]));
    assert!(after.tracks[0].clips.is_empty());
}

#[test]
fn cut_ranges_drops_whole_clips_and_keeps_long_music() {
    let mut p = sample();
    p.tracks[3].clips[0].out_point = 30.0;
    let after = check(p, CutRanges::new(vec![(0.0, 4.0)]));
    assert_eq!(after.tracks[1].clips.len(), 1);
    assert_eq!(after.tracks[1].clips[0].start, 0.0);
    assert!(after.tracks[0].clips.is_empty());
    assert_eq!(after.tracks[3].clips[0].end(), 30.0);
}

#[test]
fn cut_ranges_refuses_bad_input_and_locked_tracks() {
    for bad in [
        vec![],
        vec![(2.0, 1.0)],
        vec![(f64::NAN, 1.0)],
        vec![(-1.0, 1.0)],
        vec![(20.0, 21.0)],
    ] {
        check_refused(sample(), CutRanges::new(bad));
    }

    let mut p = sample();
    p.tracks[2].locked = true;
    check_refused(p, CutRanges::new(vec![(1.0, 2.0)]));
}

#[test]
fn set_captions_creates_then_replaces_its_track() {
    let p = sample();
    let first = vec![text_clip("Un", 0.0, 1.0), text_clip("Deux", 1.0, 1.0)];
    let after = check(p, SetCaptions::new(first));
    assert_eq!(after.tracks.len(), 5);
    assert_eq!(after.tracks[1].role, TrackRole::Captions);
    let after = check(after, SetCaptions::new(vec![text_clip("Trois", 0.0, 1.0)]));
    assert_eq!((after.tracks.len(), after.tracks[1].clips.len()), (5, 1));
    let mut locked = after;
    locked.tracks[1].locked = true;
    check_refused(locked, SetCaptions::new(vec![]));
}

#[test]
fn batch_is_one_step_and_all_or_nothing() {
    let p = sample();
    let (video, music) = (p.tracks[1].clips[0].id, p.tracks[3].clips[0].id);

    let commands = |db: f64| -> Vec<Box<dyn EditCommand>> {
        vec![
            Box::new(RemoveClip::new(video, true)),
            Box::new(SetAudio::new(music, db, 0.0, 0.0, [None; 2])),
        ]
    };

    check(p.clone(), Batch::new("Groupe".into(), commands(-6.0)));
    check_refused(p.clone(), Batch::new("Groupe".into(), commands(99.0)));
    let mut broken = commands(-6.0);
    broken.push(Box::new(RemoveClip::new(video, false)));
    check_refused(p, Batch::new("Groupe".into(), broken));
}

#[test]
fn locked_track_refuses_edits_but_can_be_unlocked() {
    let mut p = sample();
    p.tracks[1].locked = true;
    let id = p.tracks[1].clips[0].id;
    let error = check_refused(p.clone(), RemoveClip::new(id, false));
    assert!(matches!(error, Error::TrackLocked(_)));
    let track = p.tracks[1].id;
    let settings = TrackSettings {
        locked: false,
        ..TrackSettings::of(p.track(track).unwrap())
    };

    check(p, SetTrack::new(track, settings));
}

#[test]
fn new_command_clears_redo() {
    let mut p = sample();
    let mut h = History::default();
    let id = p.tracks[3].clips[0].id;

    let set = |h: &mut History, p: &mut Project, db| {
        h.execute(
            p,
            Box::new(SetAudio::new(id, db, 0.0, 0.0, [None; 2])),
            Origin::Ui,
        )
        .unwrap()
    };

    set(&mut h, &mut p, -1.0);
    h.undo(&mut p).unwrap();
    set(&mut h, &mut p, -2.0);
    assert!(matches!(h.redo(&mut p), Err(Error::NothingToRedo)));
}

#[test]
fn undo_mcp_stops_at_user_edit() {
    let mut p = sample();
    let mut h = History::default();
    let id = p.tracks[3].clips[0].id;
    let mut expected = p.clone();
    for (db, origin) in [
        (-1.0, Origin::Mcp),
        (-2.0, Origin::Ui),
        (-3.0, Origin::Mcp),
        (-4.0, Origin::Mcp),
    ] {
        h.execute(
            &mut p,
            Box::new(SetAudio::new(id, db, 0.0, 0.0, [None; 2])),
            origin,
        )
        .unwrap();

        if db == -2.0 {
            expected = p.clone();
        }
    }

    assert_eq!(h.undo_mcp(&mut p).unwrap(), 2);
    assert_eq!(p, expected);
    assert_eq!(h.mcp_count(), 1);
}
