use serde_json::json;

use super::*;
use crate::{
    model::{
        tests::{clip, media, text_clip},
        Clip, TrackKind, TrackRole,
    },
    render::mix::Masked,
    scene::Voice,
};

/// Un montage sans reproche : accroche à 0,2 s, coupes toutes les 2,5 s, fondus courts.
fn clean() -> Project {
    let mut p = Project::new("Propre");
    let video = media("rush.mp4", 30.0, true);

    let mut hook = text_clip("Le secret", 0.2, 2.5);
    if let Some(style) = hook.text.as_mut() {
        style.y = 0.3;
    }
    p.tracks[0].clips = vec![hook];

    p.tracks[1].clips = (0..3)
        .map(|i| {
            let i = f64::from(i);
            let mut c = clip(video.id, i * 2.5, i * 5.0, i * 5.0 + 2.5);
            c.fade_in = 0.02;
            c.fade_out = 0.02;
            c
        })
        .collect();

    p.media = vec![video];
    p
}

fn review(p: &Project, scenes: &[PlacedScene], words: &[Word], measures: &Measures) -> Report {
    check(&Inputs {
        project: p,
        limits: &Limits::default(),
        scenes,
        words,
        measures,
    })
}

fn codes(p: &Project) -> Vec<IssueCode> {
    codes_of(&review(p, &[], &[], &Measures::default()))
}

fn codes_of(report: &Report) -> Vec<IssueCode> {
    report
        .errors
        .iter()
        .chain(&report.warnings)
        .map(|i| i.code)
        .collect()
}

fn placed(value: serde_json::Value, start: f64, end: f64) -> PlacedScene {
    let mut scene = Scene::with_theme(value.clone(), None).unwrap();
    scene
        .settle(Voice {
            words: &[],
            start: Some(start),
        })
        .unwrap();

    PlacedScene {
        clip_id: Uuid::new_v4(),
        start,
        end,
        name: "test".into(),
        scene,
        value: crate::scene::unfolded(&value),
    }
}

fn style(p: &mut Project) -> &mut crate::model::TextStyle {
    p.tracks[0].clips[0].text.as_mut().unwrap()
}

#[test]
fn a_clean_edit_scores_100() {
    let report = review(&clean(), &[], &[], &Measures::default());
    assert_eq!(codes_of(&report), []);
    assert_eq!(report.score, 100);
    assert_eq!(
        report.unverified,
        ["source_motion", "mix", "loudness", "rendered_backdrops"]
    );
}

#[test]
fn entrances_and_emphasis() {
    let p = clean();
    let calm = placed(
        json!({ "children": [
            { "type": "text", "text": "Un", "size": 80, "anim": "pop" },
            { "type": "text", "text": "Deux", "size": 80, "anim": ["fade_in", "pulse"] }
        ]}),
        0.0,
        2.0,
    );
    let busy = placed(
        json!({ "children": [
            { "type": "text", "text": "Un", "size": 80, "anim": ["pop", "rotate_in", "float"] },
            { "type": "stamp", "text": "NON", "anim": "stamp" }
        ]}),
        0.0,
        2.0,
    );

    let codes = |s: PlacedScene| codes_of(&review(&p, &[s], &[], &Measures::default()));
    assert_eq!(codes(calm), []);
    let busy = codes(busy);
    assert!(busy.contains(&IssueCode::TooManyEntrances), "{busy:?}");
    assert!(busy.contains(&IssueCode::TooManyEmphasis), "{busy:?}");

    let leaving = placed(
        json!({ "children": [{ "type": "text", "text": "Un", "size": 80, "at": 0.5, "until": 1.5,
            "anim": ["fade_in", { "type": "fade_out", "at": 1 }, "wipe_out"] }] }),
        0.0,
        2.0,
    );
    assert_eq!(codes(leaving), [IssueCode::TooManyEntrances]);
}

#[test]
fn fonts_and_accents() {
    let mut p = clean();
    p.tracks[0].clips.push(text_clip("Deux", 3.0, 1.0));
    p.tracks[0].clips[1].text.as_mut().unwrap().y = 0.3;
    assert_eq!(codes(&p), []);

    p.tracks[0].clips[0].text.as_mut().unwrap().font = "Poppins-Bold".into();
    p.tracks[0].clips[1].text.as_mut().unwrap().font = "Montserrat-Black".into();
    assert!(!codes(&p).contains(&IssueCode::TooManyFonts));
    let mut third = text_clip("Trois", 4.5, 1.0);
    third.text.as_mut().unwrap().y = 0.3;
    p.tracks[0].clips.push(third);
    assert!(codes(&p).contains(&IssueCode::TooManyFonts));

    let mut p = clean();
    for (i, color) in ["#FF0000", "#00C000", "#2050FF"].iter().enumerate() {
        let mut text = text_clip("Mot", 3.0 + i as f64, 1.0);
        let s = text.text.as_mut().unwrap();
        s.color = (*color).into();
        s.y = 0.3;
        p.tracks[0].clips.push(text);
    }
    assert!(codes(&p).contains(&IssueCode::TooManyAccents));
    p.tracks[0].clips.pop();
    assert!(!codes(&p).contains(&IssueCode::TooManyAccents));
}

#[test]
fn small_or_low_text() {
    let mut p = clean();
    style(&mut p).size = 36.0;
    assert_eq!(codes(&p), [IssueCode::TextTooSmall]);

    // 16 lettres à 84 px tiennent avant les boutons de droite ; les astérisques ne comptent
    // pas, ils ne s'affichent pas.
    let mut p = clean();
    style(&mut p).size = 84.0;
    style(&mut p).content = "Lu dans *10 ans* ?".into();
    assert!(!codes(&p).contains(&IssueCode::OutsideSafeZone));
    style(&mut p).content = "Lu dans dix ans, ou plus".into();
    assert!(codes(&p).contains(&IssueCode::OutsideSafeZone));

    let mut p = clean();
    style(&mut p).y = 0.88;
    assert_eq!(codes(&p), [IssueCode::OutsideSafeZone]);

    // En 16:9, pas de boutons d'application par-dessus.
    (p.width, p.height) = (1920, 1080);
    assert!(!codes(&p).contains(&IssueCode::OutsideSafeZone));
    let mut p = clean();
    style(&mut p).y = 0.88;

    let scene = placed(
        json!({ "children": [
            { "type": "text", "text": "Lien", "size": 30, "y": 0.9, "anim": "fade_in" }
        ]}),
        0.0,
        2.0,
    );
    let found = codes_of(&review(&clean(), &[scene], &[], &Measures::default()));
    assert!(found.contains(&IssueCode::TextTooSmall), "{found:?}");
    assert!(found.contains(&IssueCode::OutsideSafeZone), "{found:?}");

    // Une taille de 2 ou moins est une fraction de la largeur, comme au dessin :
    // 0,1 × 1080 = 108 px suffit, 0,03 × 1080 = 32 px non.
    let sized = |size: f64| {
        let scene = json!({ "children": [{ "type": "text", "text": "Lien", "size": size }] });
        codes_of(&review(
            &clean(),
            &[placed(scene, 0.0, 2.0)],
            &[],
            &Measures::default(),
        ))
    };
    assert!(!sized(0.1).contains(&IssueCode::TextTooSmall));
    assert!(sized(0.03).contains(&IssueCode::TextTooSmall));
}

#[test]
fn contrast_against_the_picture() {
    let mut p = clean();
    style(&mut p).outline = 0.0;
    let id = p.tracks[0].clips[0].id;

    let measures = |luminance: f64| Measures {
        behind: HashMap::from([(id, luminance)]),
        ..Measures::default()
    };

    let bright = review(&p, &[], &[], &measures(0.85));
    assert_eq!(codes_of(&bright), [IssueCode::LowContrast]);
    assert_eq!(codes_of(&review(&p, &[], &[], &measures(0.02))), []);

    // Un contour noir suffit, quel que soit le fond.
    style(&mut p).outline = 6.0;
    assert_eq!(codes_of(&review(&p, &[], &[], &measures(0.85))), []);
}

#[test]
fn texts_on_top_of_each_other() {
    let mut p = clean();
    p.tracks.insert(
        0,
        crate::model::Track::new(TrackKind::Text, TrackRole::Captions, "Sous-titres"),
    );
    let mut caption = text_clip("Au même endroit", 1.0, 1.0);
    caption.text.as_mut().unwrap().y = 0.3;
    p.tracks[0].clips = vec![caption];
    assert!(codes(&p).contains(&IssueCode::TextOverlap));

    p.tracks[0].clips[0].text.as_mut().unwrap().y = 0.65;
    assert!(!codes(&p).contains(&IssueCode::TextOverlap));

    let scene = placed(
        json!({ "children": [{ "type": "text", "text": "Titre", "y": 0.66, "anim": "pop" }] }),
        0.5,
        2.0,
    );
    let found = codes_of(&review(&p, &[scene], &[], &Measures::default()));
    assert!(found.contains(&IssueCode::TextOverlap), "{found:?}");
}

#[test]
fn pace_of_the_edit() {
    // Un seul plan de 7,5 s sur une image fixe.
    let mut p = clean();
    p.media[0].still = true;
    let mut long = p.tracks[1].clips[0].clone();
    long.out_point = long.in_point + 7.5;
    p.tracks[1].clips = vec![long];
    assert!(codes(&p).contains(&IssueCode::StaticShot));

    // Un zoom lent l'anime.
    p.tracks[1].clips[0].framing.zoom_end = 1.04;
    assert!(!codes(&p).contains(&IssueCode::StaticShot));

    // Le push-in de la finition aussi, sur une piste principale.
    p.tracks[1].clips[0].framing.zoom_end = 1.0;
    p.finish = Some(crate::model::Finish::default());
    assert_eq!(p.tracks[1].role, crate::model::TrackRole::Main);
    assert!(!codes(&p).contains(&IssueCode::StaticShot));
    p.finish.as_mut().unwrap().push_in = false;
    assert!(codes(&p).contains(&IssueCode::StaticShot));

    // Des clés de volume ne font rien bouger à l'image ; une clé d'échelle, si.
    let key = |property, time| crate::model::Keyframe {
        property,
        time,
        value: 1.0,
        easing: Default::default(),
    };
    use crate::model::Property::{Scale, Volume};
    p.tracks[1].clips[0].keyframes = vec![key(Volume, 0.0), key(Volume, 7.0)];
    assert!(codes(&p).contains(&IssueCode::StaticShot));
    p.tracks[1].clips[0].keyframes = vec![key(Scale, 0.0), key(Scale, 7.0)];
    assert!(!codes(&p).contains(&IssueCode::StaticShot));

    let mut p = clean();
    p.tracks[0].clips[0].start = 2.0;
    assert_eq!(codes(&p), [IssueCode::SlowHook]);
}

#[test]
fn camera_moves_and_typing_count_as_movement() {
    // Plan fixe de 10 s sous une scène, comme le calcul de vps-k3s-wireguard.
    let mut p = clean();
    p.media[0].still = true;
    let mut long = p.tracks[1].clips[0].clone();
    long.out_point = long.in_point + 10.0;
    p.tracks[1].clips = vec![long];

    let scene = |camera: serde_json::Value, enter: &str| {
        placed(
            json!({ "duration": 10, "children": [
                { "type": "scene3d", "camera": camera, "children": [
                    { "type": "box", "width": 280, "height": 240 }
                ]},
                { "type": "text", "text": "$ ping vps", "size": 48, "enter": enter,
                  "transition": 0.5 }
            ]}),
            0.0,
            10.0,
        )
    };
    let still = |s: PlacedScene| {
        codes_of(&review(&p, &[s], &[], &Measures::default())).contains(&IssueCode::StaticShot)
    };

    assert!(still(scene(json!({ "pitch": 16 }), "fade")));

    let orbit = json!({ "moves": [{ "type": "orbit", "at": 0, "duration": 10, "yaw": 10 }] });
    assert!(!still(scene(orbit, "fade")));

    // Une orbite sans amplitude ne bouge pas.
    let empty = json!({ "moves": [{ "type": "orbit", "at": 0, "duration": 10 }] });
    assert!(still(scene(empty, "fade")));

    let spin = json!({ "moves": [{ "type": "orbit", "at": 0, "speed": 2 }] });
    assert!(!still(scene(spin, "fade")));

    // Un texte qui s'écrit pendant 8 s anime le plan.
    let typed = placed(
        json!({ "duration": 10, "children": [
            { "type": "text", "text": "$ curl -sfL https://get.k3s.io", "size": 48,
              "enter": "type", "transition": 8 }
        ]}),
        0.0,
        10.0,
    );
    assert!(!still(typed));
}

#[test]
fn dead_time_in_the_voice() {
    let p = clean();
    let word = |text: &str, start: f64, end: f64| Word {
        start,
        end,
        text: text.into(),
    };

    // La pause tombe sur la coupe de 2,5 s : quelque chose se passe.
    let covered = [word("un", 1.0, 1.5), word("deux", 2.6, 3.0)];
    assert_eq!(
        codes_of(&review(&p, &[], &covered, &Measures::default())),
        []
    );

    let empty = [word("un", 3.0, 3.2), word("deux", 4.2, 4.5)];
    let found = codes_of(&review(&p, &[], &empty, &Measures::default()));
    assert_eq!(found, [IssueCode::DeadTime]);
}

#[test]
fn loudness_of_the_export() {
    let p = clean();
    let measured = |lufs: f64, peak: f64| Measures {
        loudness: Some(Loudness {
            integrated_lufs: lufs,
            range_lu: 5.0,
            true_peak_db: peak,
        }),
        ..Measures::default()
    };

    let found = |m: Measures| codes_of(&review(&p, &[], &[], &m));
    assert_eq!(found(measured(-20.0, -8.0)), []);
    assert_eq!(found(measured(-50.0, -30.0)), [IssueCode::LoudnessOff]);
    assert_eq!(found(measured(-20.0, -1.0)), [IssueCode::LoudnessOff]);
}

#[test]
fn music_over_the_voice() {
    let p = clean();
    let mix = |masked: Vec<Masked>| Measures {
        mix: Some(MixReport {
            step: 0.5,
            voice_db: Vec::new(),
            music_db: Vec::new(),
            effects_db: Vec::new(),
            while_speaking: None,
            masked,
        }),
        ..Measures::default()
    };

    assert_eq!(codes_of(&review(&p, &[], &[], &mix(Vec::new()))), []);
    let masked = Masked {
        start: 1.0,
        end: 2.0,
        margin_db: 4.0,
    };
    let report = review(&p, &[], &[], &mix(vec![masked]));
    assert_eq!(codes_of(&report), [IssueCode::VoiceMasked]);
    assert_eq!(report.warnings[0].at, Some((1.0, 2.0)));
}

#[test]
fn cuts_without_fades() {
    let mut p = clean();
    p.tracks[1].clips[1].fade_in = 0.0;
    p.tracks[1].clips[1].audio_fade_in = None;
    let report = review(&p, &[], &[], &Measures::default());
    assert_eq!(codes_of(&report), [IssueCode::AbruptCut]);
    assert_eq!(report.score, 96);

    // Le clip suivant reprend la source là où le précédent s'arrête : pas de coupure.
    let mut p = clean();
    let first: &Clip = &p.tracks[1].clips[0];
    let mut next = first.clone();
    next.id = Uuid::new_v4();
    next.start = first.end();
    next.in_point = first.out_point;
    next.out_point = first.out_point + 2.0;
    next.fade_in = 0.0;
    p.tracks[1].clips[0].fade_out = 0.0;
    p.tracks[1].clips[1] = next;
    p.tracks[1].clips.truncate(2);
    assert!(!codes(&p).contains(&IssueCode::AbruptCut));
}

#[test]
fn the_score_counts_a_repeated_issue_three_times() {
    let issue = || Issue::new(IssueCode::TextTooSmall, "");
    let report = Report::new(vec![issue(), issue(), issue(), issue(), issue()]);
    assert_eq!(report.score, 100 - 12);
    assert_eq!(report.warnings.len(), 5);
}

#[test]
fn colors_and_contrast() {
    use text::{family, luminance, ratio};

    assert_eq!(family("Poppins-Bold"), family("Poppins-Medium"));
    assert_ne!(family("Poppins-Bold"), family("Arial"));

    let white = luminance("#FFFFFF").unwrap();
    let black = luminance("#000000").unwrap();
    assert!((ratio(white, black) - 21.0).abs() < 0.01);
    assert!((ratio(luminance("#767676").unwrap(), white) - 4.54).abs() < 0.01);

    // Sur un fond clair, seul le texte dans sa couleur compte, pas le blanc du thème.
    let light = |color: &str| {
        let scene = json!({ "background": "#F4F6FB", "children": [
            { "type": "text", "text": "Bientôt", "size": 90, "y": 0.4, "color": color }
        ]});
        codes_of(&review(
            &clean(),
            &[placed(scene, 0.0, 2.0)],
            &[],
            &Measures::default(),
        ))
    };
    assert!(!light("#0F2456").contains(&IssueCode::LowContrast));
    assert!(light("#FFFFFF").contains(&IssueCode::LowContrast));
}

/// Le projet des tests : texte, deux plans coupés net, voix et musique.
#[test]
fn report_of_the_sample_project() {
    let p = crate::model::tests::sample();
    let mut report = review(&p, &[], &[], &Measures::default());

    // Les identifiants changent à chaque essai.
    for issue in report.errors.iter_mut().chain(&mut report.warnings) {
        issue.target = issue.target.take().map(|_| "clip".into());
    }

    insta::assert_snapshot!(serde_json::to_string_pretty(&report).unwrap());
}

#[test]
fn a_project_made_of_presets_has_no_errors() {
    let presets = [
        json!({ "type": "title_reveal", "title": "Three habits", "subtitle": "Learned the hard way" }),
        json!({ "type": "lower_third", "name": "Awa Traoré", "role": "Motion designer" }),
        json!({ "type": "stat_counter", "value": 87, "suffix": " %", "label": "watch to the end" }),
        json!({ "type": "list_build", "title": "Before you post", "items": ["Cut", "Check"] }),
        json!({ "type": "quote_card", "quote": "Less, but better.", "author": "Dieter Rams" }),
        json!({ "type": "compare", "left": { "title": "Before", "items": ["12 h"] },
                "right": { "title": "After", "items": ["2 h"] } }),
        json!({ "type": "cta_end", "text": "Follow for more", "button": "Follow" }),
    ];
    let scenes: Vec<PlacedScene> = presets
        .into_iter()
        .enumerate()
        .map(|(i, preset)| {
            let start = 3.0 * i as f64;
            placed(json!({ "children": [preset] }), start, start + 3.0)
        })
        .collect();

    // Jugés dépliés : leurs textes ont une taille, et aucune n'est sous 42 px.
    assert!(scenes[0].value["children"][0]["children"][0]["size"].is_number());

    let report = review(&clean(), &scenes, &[], &Measures::default());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
}

#[test]
fn whooshes_follow_the_cuts() {
    use crate::model::{finish::SFX_TRACK, Finish, Track, Transition, TransitionKind};

    let mut p = clean();
    p.tracks[1].clips[1].transition = Some(Transition {
        kind: TransitionKind::Crossfade,
        duration: 0.3,
    });
    assert!(!codes(&p).contains(&IssueCode::WhooshOff), "sans finition");

    p.finish = Some(Finish::default());
    assert!(codes(&p).contains(&IssueCode::WhooshOff));

    // Le whoosh culmine sur la coupe de 2,5 s.
    let sound = media("whoosh.wav", 1.0, true);
    let mut sfx = Track::new(TrackKind::Audio, TrackRole::Main, SFX_TRACK);
    sfx.clips = vec![clip(sound.id, 2.0, 0.0, 1.0)];
    p.tracks.push(sfx);
    p.media.push(sound);
    assert!(!codes(&p).contains(&IssueCode::WhooshOff));

    // La coupe bouge : le whoosh ne suit plus.
    p.tracks[1].clips[1].start = 2.0;
    p.tracks[1].clips[0].out_point = 2.0;
    assert!(codes(&p).contains(&IssueCode::WhooshOff));
}

#[test]
fn automatic_cut_needs_no_warning() {
    let mut p = clean();
    p.tracks[1].clips[1].fade_in = 0.0;
    assert!(!codes(&p).contains(&IssueCode::AbruptCut));
}

#[test]
fn overflow_blocks_scene() {
    let p = clean();
    let s = placed(
        json!({
            "children": [
                {
                    "type": "rect",
                    "width": 640,
                    "height": 180
                },
                {
                    "type": "text",
                    "text": "initié depuis la maison · reste ouvert",
                    "size": 40
                }
            ]
        }),
        0.0,
        2.0,
    );
    let report = review(&p, &[s], &[], &Measures::default());
    assert!(report
        .errors
        .iter()
        .any(|i| i.code == IssueCode::SceneTextOverflow));
}

#[test]
fn destination_overrides_orientation() {
    let mut p = clean();
    style(&mut p).content = "A".into();
    style(&mut p).x = 0.91;
    style(&mut p).y = 0.9;
    for (w, h, expected) in [(1080, 1920, true), (1920, 1080, false), (1080, 1080, false)] {
        (p.width, p.height) = (w, h);
        assert_eq!(codes(&p).contains(&IssueCode::OutsideSafeZone), expected);
    }
    p.publish.destination = Some("shorts".into());
    assert!(codes(&p).contains(&IssueCode::OutsideSafeZone));
    p.height = 1920;
    p.publish.destination = Some("web".into());
    assert!(codes(&p).is_empty());
    style(&mut p).x = 1.0;
    let report = review(&p, &[], &[], &Measures::default());
    assert_eq!(report.errors[0].code, IssueCode::TextOutsideFrame);
}

#[test]
fn measured_text_crosses_landscape_frame() {
    let mut p = clean();
    (p.width, p.height) = (1920, 1080);
    style(&mut p).font = "Inter".into();
    style(&mut p).x = 0.98;
    assert_eq!(codes(&p), [IssueCode::TextOutsideFrame]);
}

#[test]
fn packed_text_meets_caption() {
    for layout in ["stack", "grid", "row"] {
        let mut p = clean();
        let scene = placed(
            json!({
                "children": [{
                    "layout": layout,
                    "y": 0.3,
                    "children": [{
                        "type": "text",
                        "text": "Titre",
                        "size": 60
                    }]
                }]
            }),
            0.0,
            2.0,
        );
        let overlaps = |p: &Project| {
            codes_of(&review(
                p,
                std::slice::from_ref(&scene),
                &[],
                &Measures::default(),
            ))
            .contains(&IssueCode::TextOverlap)
        };
        assert!(overlaps(&p), "{layout}");
        p.tracks[0].clips[0].text.as_mut().unwrap().y = 0.7;
        assert!(!overlaps(&p), "{layout}");
    }
}

#[test]
fn intentional_middle() {
    let mut report = Report::new(vec![
        Issue::new(IssueCode::StaticShot, "Still").during(0., 6.)
    ]);
    report.apply_intentions(&[crate::model::Marker {
        id: uuid::Uuid::new_v4(),
        time: 1.,
        end: Some(5.),
        name: "Plan".into(),
        reason: Some("Pause".into()),
        accepts: vec![IssueCode::StaticShot],
    }]);
    assert_eq!(report.intentional[0].at, Some((1., 5.)));
    assert_eq!(report.warnings[0].at, Some((0., 1.)));
    assert_eq!(report.warnings[1].at, Some((5., 6.)));
}

#[test]
fn source_motion_trim_speed() {
    let mut p = clean();
    p.tracks[1].clips.truncate(1);
    let mut samples = vec![Motion::Moving; 80];
    samples[20..52].fill(Motion::Still);
    let m = Measures {
        motion: HashMap::from([(p.media[0].id, samples)]),
        ..Default::default()
    };
    let fixed = |p: &Project| codes_of(&review(p, &[], &[], &m)).contains(&IssueCode::StaticShot);
    let clip = &mut p.tracks[1].clips[0];
    clip.in_point = 5.;
    clip.out_point = 13.;
    clip.speed = 2.;
    assert!(fixed(&p));
    p.tracks[1].clips[0].speed = 3.;
    assert!(!fixed(&p));
    let clip = &mut p.tracks[1].clips[0];
    clip.speed = 1.;
    clip.in_point = 13.;
    clip.out_point = 20.;
    assert!(!fixed(&p));
}

#[test]
fn cut_checks_the_retained_side() {
    let mut p = clean();
    let clip = &mut p.tracks[1].clips[1];
    clip.fade_in = 0.0;
    clip.audio_fade_in = None;
    let key = (clip.media_id.unwrap(), clip.in_point.to_bits());
    let mut measures = Measures::default();
    assert!(review(&p, &[], &[], &measures)
        .unverified
        .contains(&"audio_edges"));
    let quiet = sound::Level { rms: 0., peak: 0. };
    let tone = sound::Level {
        rms: 0.28,
        peak: 0.4,
    };
    measures.edges.insert(key, [tone, quiet]);
    assert!(codes_of(&review(&p, &[], &[], &measures)).is_empty());
    measures.edges.insert(key, [quiet, tone]);
    assert_eq!(
        codes_of(&review(&p, &[], &[], &measures)),
        [IssueCode::AbruptCut]
    );
}
