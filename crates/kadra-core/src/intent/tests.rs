use super::*;
use crate::{
    command::{History, Origin},
    model::tests::sample,
};

fn run(project: &mut Project, json: serde_json::Value) -> Result<Option<Uuid>> {
    let intent: EditIntent = serde_json::from_value(json).unwrap();
    let (command, id) = intent.into_command(project)?;
    History::default().execute(project, command, Origin::Ui)?;

    Ok(id)
}

#[test]
fn add_clip_defaults_to_end_of_matching_track() {
    let mut p = sample();
    let media = p.media[1].id;

    let id = run(
        &mut p,
        serde_json::json!({"type": "add_clip", "media_id": media}),
    )
    .unwrap()
    .unwrap();
    let (track, clip) = p.clip(id).unwrap();
    assert_eq!(track.name, "Voix");
    assert_eq!((clip.start, clip.duration()), (6.5, 8.0));
}

#[test]
fn text_patch_keeps_other_fields() {
    let mut p = sample();
    let id = p.tracks[0].clips[0].id;

    run(
        &mut p,
        serde_json::json!({"type": "update_text", "clip_id": id, "y": 0.2}),
    )
    .unwrap();
    let style = p.clip(id).unwrap().1.text.clone().unwrap();
    assert_eq!((style.content.as_str(), style.y), ("Bonjour", 0.2));
}

#[test]
fn trim_keeps_unspecified_points() {
    let mut p = sample();
    let id = p.tracks[1].clips[0].id;

    run(
        &mut p,
        serde_json::json!({"type": "trim_clip", "clip_id": id, "out_point": 5.0}),
    )
    .unwrap();
    let c = p.clip(id).unwrap().1;
    assert_eq!((c.start, c.in_point, c.out_point), (0.0, 2.0, 5.0));
}

#[test]
fn from_json_refuses_unknown_types_and_fields() {
    use serde_json::json;
    let id = Uuid::new_v4();
    let ok = json!({"type": "update_text", "clip_id": id, "color": "#FF0000"});
    assert!(EditIntent::from_json(ok).is_ok());
    for bad in [
        json!({"type": "update_text", "clip_id": id, "colour": "#FF0000"}),
        json!({"type": "explode"}),
        json!({"clip_id": id}),
        json!([1]),
    ] {
        assert!(EditIntent::from_json(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn only_video_tracks_hide_their_pictures() {
    use serde_json::json;
    let mut p = sample();
    let before = p.clone();
    let video = p.tracks[1].id;
    let text = p.tracks[0].id;

    let hide = json!({"type": "set_track", "track_id": video, "hidden": true});
    let (batch, _) = build_batch(&p, vec![hide], None).unwrap();
    let mut history = History::default();
    history
        .execute(&mut p, Box::new(batch), Origin::Ui)
        .unwrap();

    assert!(p.tracks[1].hidden && !p.tracks[1].muted);
    assert_eq!(p.muted_tracks().len(), 1);
    history.undo(&mut p).unwrap();
    assert_eq!(p, before);

    let bad = json!({"type": "set_track", "track_id": text, "hidden": true});
    assert!(build_batch(&p, vec![bad], None).is_err());
}

#[test]
fn batch_references_clips_created_by_earlier_actions() {
    use serde_json::json;
    let mut p = sample();
    let before = p.clone();
    let clip = p.tracks[1].clips[0].id;
    let actions = vec![
        json!({"type": "split_clip", "clip_id": clip, "at": 2.0}),
        json!({"type": "remove_clip", "clip_id": "$0", "ripple": true}),
        json!({"type": "set_track", "track_id": p.tracks[3].id, "muted": true}),
    ];

    let (batch, ids) = build_batch(&p, actions, None).unwrap();
    assert!(ids[0].is_some() && ids[1].is_none());
    let mut history = History::default();
    let label = history
        .execute(&mut p, Box::new(batch), Origin::Mcp)
        .unwrap();

    assert_eq!(label, "3 modifications");
    assert_eq!(p.tracks[1].clips.len(), 2);
    assert_eq!(p.tracks[1].clips[1].start, 2.0);
    assert!(p.tracks[3].muted);
    history.undo(&mut p).unwrap();
    assert_eq!(p, before);

    let bad = vec![json!({"type": "remove_clip", "clip_id": "$4"})];
    let error = build_batch(&p, bad, None).err().unwrap().to_string();
    assert!(error.starts_with("action 0"), "{error}");
    assert!(build_batch(&p, vec![], None).is_err());
}

#[test]
fn batch_keeps_markers_and_script() {
    use serde_json::json;
    let mut p = sample();
    let before = p.clone();
    let actions = vec![
        json!({"type": "add_marker", "time": 1.0, "name": "Un"}),
        json!({
            "type": "add_marker",
            "time": 2.0,
            "end": 2.5,
            "name": "Pause",
            "reason": "Deliberate breath.",
            "accepts": ["dead_time"]
        }),
        json!({"type": "set_script", "script": "Texte lu."}),
    ];

    let (batch, _) = build_batch(&p, actions, None).unwrap();
    let mut history = History::default();
    history
        .execute(&mut p, Box::new(batch), Origin::Mcp)
        .unwrap();

    let names: Vec<_> = p.markers.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Un", "Pause"]);
    assert_eq!(p.markers[1].end, Some(2.5));
    assert_eq!(p.script, "Texte lu.");

    history.undo(&mut p).unwrap();
    assert_eq!(p, before);
}

#[test]
fn zoom_alone_is_constant() {
    use serde_json::json;
    let mut p = sample();
    let id = p.tracks[1].clips[0].id;

    let mut zooms = |patch: serde_json::Value| {
        let mut intent = json!({"type": "set_framing", "clip_id": id});
        let object = intent.as_object_mut().unwrap();
        object.extend(patch.as_object().unwrap().clone());
        run(&mut p, intent).unwrap();
        let f = p.clip(id).unwrap().1.framing;

        (f.zoom, f.zoom_end)
    };

    assert_eq!(zooms(json!({"zoom": 2.0})), (2.0, 2.0));
    assert_eq!(zooms(json!({"zoom_end": 1.0})), (2.0, 1.0));
    assert_eq!(zooms(json!({"fit": "blur"})), (2.0, 1.0));
    assert_eq!(zooms(json!({"zoom": 1.5})), (1.5, 1.5));
}

#[test]
fn motion_goes_through_commands() {
    use serde_json::json;
    let mut p = sample();
    let id = p.tracks[1].clips[0].id;
    let voice = p.tracks[2].clips[0].id;
    let before = p.clone();

    let mut go = |json| run(&mut p, json);
    go(json!({"type": "set_transform", "clip_id": id, "scale": 0.5})).unwrap();
    go(json!({"type": "set_transform", "clip_id": id, "x": 0.2})).unwrap();
    go(json!({"type": "set_effects", "clip_id": id, "saturation": 0.0})).unwrap();
    go(json!({
        "type": "set_keyframes", "clip_id": id, "property": "opacity",
        "keyframes": [{"time": 0.0, "value": 0.0}, {"time": 1.0, "value": 1.0, "easing": "linear"}]
    }))
    .unwrap();

    for refused in [
        json!({"type": "set_transform", "clip_id": voice, "x": 0.2}),
        json!({"type": "set_effects", "clip_id": voice, "blur": 0.2}),
        json!({
            "type": "set_keyframes", "clip_id": voice, "property": "x",
            "keyframes": [{"time": 0.0, "value": 0.0}]
        }),
        json!({"type": "set_transform", "clip_id": id, "scale": 0.0}),
    ] {
        assert!(go(refused).is_err());
    }

    let clip = p.clip(id).unwrap().1;
    assert_eq!((clip.transform.x, clip.transform.scale), (0.2, 0.5));
    assert_eq!((clip.effects.saturation, clip.keyframes.len()), (0.0, 2));

    run(
        &mut p,
        json!({"type": "set_keyframes", "clip_id": id, "property": "opacity", "keyframes": []}),
    )
    .unwrap();
    assert!(p.clip(id).unwrap().1.keyframes.is_empty());
    assert_ne!(p, before);
}

#[test]
fn update_text_on_video_is_refused() {
    let mut p = sample();
    let id = p.tracks[1].clips[0].id;

    assert!(run(
        &mut p,
        serde_json::json!({"type": "update_text", "clip_id": id})
    )
    .is_err());
}

#[test]
fn replace_range_fits_the_passage() {
    use serde_json::json;
    let start = sample();
    let long = start.media[0].id;
    let range = |fit: &str, in_point: f64| {
        json!({"type": "replace_range", "start": 3.0, "end": 5.0, "media_id": long,
               "fit": fit, "in_point": in_point})
    };

    // Le passage chevauche les deux clips vidéo.
    let mut p = start.clone();
    let id = run(&mut p, range("trim", 0.0)).unwrap().unwrap();
    let spans = |p: &Project, track: usize| -> Vec<(f64, f64)> {
        p.tracks[track]
            .clips
            .iter()
            .map(|c| (c.start, c.end()))
            .collect()
    };
    assert_eq!(spans(&p, 1), [(0.0, 3.0), (3.0, 5.0), (5.0, 8.0)]);
    assert_eq!(p.tracks[1].clips[1].id, id);
    assert_eq!(p.tracks[1].clips[2].in_point, 11.0);
    assert_eq!(p.tracks[2], start.tracks[2]);

    // Étiré : toute la fin du fichier en deux secondes.
    let mut p = start.clone();
    run(&mut p, range("stretch", 14.0)).unwrap();
    assert_eq!(spans(&p, 1), [(0.0, 3.0), (3.0, 5.0), (5.0, 8.0)]);
    assert_eq!(p.tracks[1].clips[1].speed, 3.0);

    // Trop court pour remplir, trop long pour être étiré.
    assert!(run(&mut p, range("trim", 19.0)).is_err());
    assert!(run(&mut p, range("stretch", 0.0)).is_err());
    assert!(run(&mut p, range("trim", 20.0)).is_err());
}

#[test]
fn replace_range_shifts_what_follows() {
    use serde_json::json;
    let mut p = sample();
    let media = p.media[0].id;
    for time in [0.0, 4.5, 5.0, 7.0] {
        run(&mut p, json!({"type": "add_marker", "time": time})).unwrap();
    }
    let before = p.clone();
    let times = |p: &Project| -> Vec<f64> { p.markers.iter().map(|m| m.time).collect() };
    let mut history = History::default();

    // Trois secondes au lieu de deux : la suite recule d'une seconde, pas la musique.
    let mut go = |p: &mut Project, in_point: f64| {
        let intent = json!({"type": "replace_range", "start": 3.0, "end": 5.0, "fit": "ripple",
                            "media_id": media, "in_point": in_point});
        let (command, _) = EditIntent::from_json(intent)
            .unwrap()
            .into_command(p)
            .unwrap();
        history.execute(p, command, Origin::Mcp).unwrap();
        let after = p.clone();

        history.undo(p).unwrap();
        assert_eq!(*p, before);
        history.redo(p).unwrap();
        assert_eq!(*p, after);
        history.undo(p).unwrap();

        after
    };

    let longer = go(&mut p, 17.0);
    assert_eq!(longer.tracks[1].end(), 9.0);
    let voice = &longer.tracks[2].clips;
    assert_eq!(
        (voice[0].end(), voice[1].start, voice[1].end()),
        (5.0, 6.0, 7.5)
    );
    assert_eq!(longer.tracks[3], before.tracks[3]);
    assert_eq!(times(&longer), [0.0, 4.5, 6.0, 8.0]);

    // Une seule seconde : la voix perd ce qui dépasse.
    let shorter = go(&mut p, 19.0);
    assert_eq!(shorter.tracks[1].end(), 7.0);
    assert_eq!(shorter.tracks[2].end(), 5.5);
    assert_eq!(times(&shorter), [0.0, 4.0, 4.0, 6.0]);
}

#[test]
fn replace_range_ends_the_music_with_the_edit() {
    use serde_json::json;
    let mut start = sample();
    let media = start.media[0].id;
    let end = start.tracks[1].end();

    // Une musique qui finit avec le montage.
    let music = &mut start.tracks[3];
    music.clips.truncate(1);
    let clip = &mut music.clips[0];
    (clip.start, clip.in_point, clip.out_point, clip.fade_out) = (0.0, 0.0, end, 0.0);

    let after = |trim: Option<bool>, in_point: f64| {
        let mut p = start.clone();
        let intent = json!({"type": "replace_range", "start": 3.0, "end": 5.0, "fit": "ripple",
                            "media_id": media, "in_point": in_point, "trim_music": trim});
        run(&mut p, intent).unwrap();
        p
    };

    // Une seconde de moins : la musique suit, en fondu.
    let shorter = after(None, 19.0);
    let music = &shorter.tracks[3].clips[0];
    assert_eq!((music.end(), music.fade_out), (end - 1.0, 1.5));
    assert_eq!(shorter.duration(), end - 1.0);
    assert_eq!(after(Some(false), 19.0).tracks[3], start.tracks[3]);

    // Une seconde de plus : rien à couper.
    assert_eq!(after(Some(true), 17.0).tracks[3], start.tracks[3]);

    // Une musique qui dépassait n'est raccourcie que sur demande.
    start.tracks[3].clips[0].out_point = end + 4.0;
    let after = |trim: Option<bool>| {
        let mut p = start.clone();
        let intent = json!({"type": "replace_range", "start": 3.0, "end": 5.0, "fit": "ripple",
                            "media_id": media, "in_point": 19.0, "trim_music": trim});
        run(&mut p, intent).unwrap();
        p.tracks[3].end()
    };
    assert_eq!((after(None), after(Some(true))), (end + 4.0, end - 1.0));
}

#[test]
fn replace_range_tells_what_it_touched() {
    use crate::touched::{compare, ClipChange};
    use serde_json::json;

    let mut start = sample();
    let media = start.media[0].id;
    let sound = start.media[1].id;
    run(
        &mut start,
        json!({"type": "add_track", "kind": "audio", "name": "Bruitages"}),
    )
    .unwrap();
    let effects = start
        .tracks
        .iter()
        .find(|t| t.name == "Bruitages")
        .unwrap()
        .id;

    // Dans le passage, dans la partie perdue, à cheval sur elle, puis après.
    for (at, length) in [(3.1, 0.2), (4.2, 0.2), (4.5, 1.0), (7.0, 0.5)] {
        run(
            &mut start,
            json!({"type": "add_clip", "media_id": sound, "track_id": effects,
                               "start": at, "in_point": 0.0, "out_point": length}),
        )
        .unwrap();
    }

    let mut after = start.clone();
    let intent = json!({"type": "replace_range", "start": 3.0, "end": 5.0, "fit": "ripple",
                        "media_id": media, "in_point": 19.0});
    let inserted = run(&mut after, intent).unwrap();
    let touched = compare(&start, &after, (3.0, 5.0), inserted);

    let changes: Vec<ClipChange> = touched
        .clips
        .iter()
        .filter(|c| c.track == "Bruitages")
        .map(|c| c.change)
        .collect();
    assert_eq!(
        changes,
        [ClipChange::Kept, ClipChange::Cut, ClipChange::Removed]
    );
    assert!(touched.moved >= 1);
    assert!(touched.clips.iter().all(|c| Some(c.clip_id) != inserted));
}

#[test]
fn replace_media_keeps_the_place() {
    use serde_json::json;
    let mut p = sample();
    let clip = p.tracks[1].clips[1].id;
    let mut short = crate::model::tests::media("court.mp4", 3.0, true);
    short.has_audio = false;
    let id = short.id;
    p.media.push(short);

    let swap = json!({"type": "replace_media", "clip_id": clip, "media_id": id});
    run(&mut p, swap).unwrap();
    let c = p.clip(clip).unwrap().1;
    assert_eq!((c.media_id, c.start, c.duration()), (Some(id), 4.0, 3.0));

    let text = p.tracks[0].clips[0].id;
    let refused = json!({"type": "replace_media", "clip_id": text, "media_id": id});
    assert!(run(&mut p, refused).is_err());
}

#[test]
fn markers_follow_cuts() {
    use serde_json::json;
    let mut p = sample();
    run(
        &mut p,
        json!({"type": "add_marker", "time": 6.0, "name": "Fin"}),
    )
    .unwrap();
    run(&mut p, json!({"type": "add_marker", "time": 2.0})).unwrap();
    assert_eq!(p.markers[0].name, "Scène 2");

    let before = p.clone();
    let cut = json!({"type": "cut_ranges", "ranges": [{"start": 1.0, "end": 3.0}]});
    let (command, _) = EditIntent::from_json(cut)
        .unwrap()
        .into_command(&p)
        .unwrap();
    let mut history = History::default();
    history.execute(&mut p, command, Origin::Ui).unwrap();
    assert_eq!((p.markers[0].time, p.markers[1].time), (1.0, 4.0));
    history.undo(&mut p).unwrap();
    assert_eq!(p, before);

    let id = p.markers[1].id;
    run(
        &mut p,
        json!({"type": "update_marker", "marker_id": id, "time": 0.5}),
    )
    .unwrap();
    assert_eq!(p.markers[0].name, "Fin");
    for bad in [
        json!({"type": "update_marker", "marker_id": id, "name": " "}),
        json!({"type": "add_marker", "time": -1.0}),
        json!({"type": "remove_marker", "marker_id": Uuid::new_v4()}),
    ] {
        assert!(run(&mut p, bad).is_err());
    }
    run(&mut p, json!({"type": "remove_marker", "marker_id": id})).unwrap();
    assert_eq!(p.markers.len(), 1);
}

#[test]
fn colours_may_omit_the_hash_and_captions_stay_in_time() {
    use serde_json::json;
    let mut p = sample();
    let id = p.tracks[0].clips[0].id;
    let text = |p: &Project| p.clip(id).unwrap().1.text.clone().unwrap();

    run(
        &mut p,
        json!({"type": "update_text", "clip_id": id, "color": "ffcc00", "background": "00000080"}),
    )
    .unwrap();
    assert_eq!(text(&p).color, "#ffcc00");
    assert_eq!(text(&p).background.as_deref(), Some("#00000080"));
    let bad = json!({"type": "update_text", "clip_id": id, "color": "rouge"});
    assert!(run(&mut p, bad).is_err());

    // « mauva monnaie » dit en deux mots, corrigé en trois puis en un.
    let clip = &mut p.tracks[0].clips[0];
    clip.text = Some(TextStyle {
        content: "avec mauva monnaie".into(),
        word_times: vec![0.0, 0.5, 1.0],
        ..TextStyle::default()
    });
    let fix = |content: &str| json!({"type": "update_text", "clip_id": id, "content": content});
    run(&mut p, fix("avec Moov Money")).unwrap();
    assert_eq!(text(&p).word_times, [0.0, 0.5, 1.0]);

    run(&mut p, fix("avec Moov Money aussi")).unwrap();
    let times = text(&p).word_times;
    assert_eq!((times.len(), times[0], times[2]), (4, 0.0, 1.0));
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(times.iter().all(|t| *t <= 2.0));
}

#[test]
fn batch_names_the_action_that_breaks_the_edit() {
    use serde_json::json;
    let p = sample();
    let (first, second) = (p.tracks[1].clips[0].id, p.tracks[1].clips[1].id);

    // Le chevauchement naît à l'action 1, et l'action 2 n'y change rien.
    let actions = vec![
        json!({"type": "set_audio", "clip_id": first, "volume_db": -3.0}),
        json!({"type": "move_clip", "clip_id": second, "start": 1.0}),
        json!({"type": "set_audio", "clip_id": "$0", "volume_db": -6.0}),
    ];
    let error = build_batch(&p, actions, None).err().unwrap().to_string();
    assert!(error.starts_with("action 1 :"), "{error}");

    let wrong = vec![json!({"type": "split_clip", "clip_id": first, "time": 1.0})];
    let error = build_batch(&p, wrong, None).err().unwrap().to_string();
    assert!(error.contains("possibles : clip_id, at"), "{error}");

    // Une piste créée sert aux actions suivantes.
    let actions = vec![
        json!({"type": "add_track", "kind": "text", "name": "Titres"}),
        json!({"type": "add_text", "track_id": "$0", "content": "Salut", "start": 0.0, "duration": 1.0}),
    ];
    let (batch, ids) = build_batch(&p, actions, None).unwrap();
    let mut p = p;
    History::default()
        .execute(&mut p, Box::new(batch), Origin::Mcp)
        .unwrap();
    assert_eq!(p.clip(ids[1].unwrap()).unwrap().0.name, "Titres");
}

#[test]
fn audio_edges_are_independent() {
    let mut p = sample();
    let id = p.tracks[1].clips[0].id;
    run(
        &mut p,
        serde_json::json!({
            "type": "set_audio",
            "clip_id": id,
            "audio_fade_in": "disabled",
            "audio_fade_out": { "manual": 0.15 }
        }),
    )
    .unwrap();
    let clip = p.clip(id).unwrap().1;
    assert_eq!(clip.audio_edges(&p), [(true, 0.0), (true, 0.15)]);
    assert_eq!((clip.fade_in, clip.fade_out), (0.0, 0.0));
}

#[test]
fn release_is_a_project_setting() {
    let mut p = sample();
    run(
        &mut p,
        serde_json::json!({
            "type": "set_project",
            "duck_release_ms": 1500
        }),
    )
    .unwrap();
    assert_eq!(p.duck_release_ms, Some(1500));
}

#[test]
fn marker_range_edits() {
    use serde_json::json;
    let mut p = sample();
    run(
        &mut p,
        json!({
            "type":"add_marker",
            "time":2,
            "end":6,
            "reason":"Pause",
            "accepts":["static_shot"]
        }),
    )
    .unwrap();
    let before = p.clone();
    let media = p.media[0].id;
    let mut check = |edit, expected| {
        let (command, _) = EditIntent::from_json(edit)
            .unwrap()
            .into_command(&p)
            .unwrap();
        let mut history = History::default();
        history.execute(&mut p, command, Origin::Mcp).unwrap();
        assert_eq!(
            p.markers.first().map(|m| (m.time, m.end.unwrap())),
            expected
        );
        history.undo(&mut p).unwrap();
        assert_eq!(p, before);
    };
    for (start, end, expected) in [(0, 1, Some((1., 5.))), (3, 5, Some((2., 4.))), (1, 7, None)] {
        check(
            json!({
                "type":"cut_ranges",
                "ranges":[{
                    "start":start,
                    "end":end
                }]
            }),
            expected,
        );
    }
    check(
        json!({
            "type":"replace_range",
            "start":3,
            "end":5,
            "fit":"ripple",
            "media_id":media,
            "in_point":17
        }),
        Some((2., 7.)),
    );
}

#[test]
fn marker_compatibility() {
    use serde_json::json;
    let mut p = sample();
    let old = json!({
        "id":Uuid::new_v4(),
        "time":1.0,
        "name":"Plan"
    });
    let marker: Marker = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(marker).unwrap(), old);
    assert!(run(
        &mut p,
        json!({
            "type":"add_marker",
            "time":1,
            "end":2,
            "reason":"Test",
            "accepts":["loudness_off"]
        })
    )
    .is_err());
}
