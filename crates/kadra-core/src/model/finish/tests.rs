use super::*;
use crate::model::{
    tests::{clip, media},
    SceneRecipe, Track, Transition, TransitionKind,
};

#[test]
fn a_punch_rises_in_120_ms_and_falls_in_300() {
    let finish = Finish {
        punches: vec![10.0],
        ..Finish::default()
    };
    let at = |t: f64| (finish.punch_at(t) * 1000.0).round() / 1000.0;

    assert_eq!(
        (at(9.9), at(10.0), at(10.06), at(10.12)),
        (0.0, 0.0, 0.05, 0.1)
    );
    assert_eq!((at(10.27), at(10.42), at(11.0)), (0.05, 0.0, 0.0));
}

#[test]
fn the_finish_is_checked_and_read_with_defaults() {
    assert!(Finish::default().validate().is_ok());
    let grainy = Finish {
        grain: 0.5,
        ..Finish::default()
    };
    assert!(grainy.validate().unwrap_err().to_string().contains("grain"));

    let read: Finish = serde_json::from_value(serde_json::json!({ "grain": 0 })).unwrap();
    assert_eq!((read.grain, read.vignette, read.push_in), (0.0, 0.15, true));
    assert!(serde_json::from_value::<Finish>(serde_json::json!({ "blur": 1 })).is_err());

    // Un projet d'avant la finition s'ouvre sans elle.
    let mut old = serde_json::to_value(Project::new("Ancien")).unwrap();
    old.as_object_mut().unwrap().remove("finish");
    let old: Project = serde_json::from_value(old).unwrap();
    assert_eq!(old.finish, None);
}

#[test]
fn whooshes_go_on_transitions_and_scene_entrances() {
    let mut p = Project::new("Coupes");
    let video = media("rush.mp4", 60.0, true);
    let mut scene = media("titre.mp4", 3.0, true);
    let recipe: SceneRecipe =
        serde_json::from_value(serde_json::json!({ "name": "Titre", "scene": {} })).unwrap();
    scene.scene = Some(recipe);

    let mut shots: Vec<_> = (0..4)
        .map(|i| clip(video.id, 3.0 * f64::from(i), 0.0, 3.0))
        .collect();
    let slide = Transition {
        kind: TransitionKind::SlideLeft,
        duration: 0.3,
    };
    shots[1].transition = Some(slide);
    shots[3].transition = Some(slide);
    p.tracks[1].clips = shots;

    // Une scène à 3,2 s : trop près de la transition de 3 s pour un second whoosh.
    p.tracks.insert(
        0,
        Track::new(TrackKind::Video, Default::default(), "Scènes"),
    );
    p.tracks[0].clips = vec![clip(scene.id, 3.2, 0.0, 3.0), clip(scene.id, 7.0, 0.0, 3.0)];
    p.media = vec![video, scene];

    assert_eq!(whoosh_times(&p), [3.0, 7.0, 9.0]);

    p.tracks[0].hidden = true;
    assert_eq!(whoosh_times(&p), [3.0, 9.0]);
}
