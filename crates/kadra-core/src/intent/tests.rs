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
