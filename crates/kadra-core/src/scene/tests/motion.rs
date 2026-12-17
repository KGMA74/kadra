//! Courbes, entrées, sorties, décalage des piles et flou de mouvement.

use serde_json::{json, Value};

use super::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn text(anim: Value) -> Element {
    element(json!({ "type": "text", "text": "Hi", "anim": anim }))
}

#[test]
fn entrances_take_350_ms_on_the_material_curve() {
    let fade = text(json!("fade_in"));
    let opacity = |e: &Element, t: f32| e.pose(t).unwrap().opacity;

    assert!(opacity(&fade, 0.0) < 0.01);
    // L'entrée part vite : bien plus de la moitié à un tiers du temps.
    assert!(opacity(&fade, 0.12) > 0.75, "{}", opacity(&fade, 0.12));
    assert!(close(opacity(&fade, 0.35), 1.0));

    let linear = text(json!({ "type": "fade_in", "easing": "linear" }));
    let bezier = text(json!({ "type": "fade_in", "easing": { "cubic_bezier": [0, 0, 1, 1] } }));
    assert!(close(opacity(&linear, 0.175), 0.5));
    assert!(close(opacity(&bezier, 0.175), 0.5));

    // Un ressort fait dépasser le « pop ».
    let spring = text(json!({ "type": "pop", "easing": "spring", "duration": 1 }));
    let biggest = (0..100)
        .map(|i| spring.pose(i as f32 / 100.0).unwrap().scale)
        .fold(0.0, f32::max);
    assert!(biggest > 1.02, "{biggest}");

    let wrong = refused(json!({ "children": [{ "type": "text", "text": "a",
        "anim": { "type": "fade_in", "easing": { "cubic_bezier": [2, 0, 0, 1] } } }] }));
    assert!(wrong.contains("x1"), "{wrong}");
}

#[test]
fn named_exits_leave_at_their_time() {
    let fade = text(json!({ "type": "fade_out", "at": 2 }));
    let opacity = |t: f32| fade.pose(t).unwrap().opacity;
    assert!(close(opacity(1.9), 1.0));
    assert!(opacity(2.1) > 0.5 && opacity(2.1) < 1.0);
    assert!(opacity(2.25) < 0.01);

    // Sans `at`, elle finit au départ de l'élément.
    let slide = element(
        json!({ "type": "text", "text": "Bye", "until": 3, "anim": { "type": "slide_out", "from": "down" } }),
    );
    assert!(close(slide.pose(2.7).unwrap().dy, 0.0));
    assert!(slide.pose(2.99).unwrap().dy > 50.0);

    let wipe = text(json!({ "type": "wipe_out", "at": 1, "from": "right", "easing": "linear" }));
    let (side, part) = wipe.pose(1.125).unwrap().wipe.unwrap();
    assert_eq!(side, Side::Right);
    assert!(close(part, 0.5));
    assert!(
        text(json!({ "type": "scale_out", "at": 1 }))
            .pose(1.3)
            .unwrap()
            .opacity
            < 0.01
    );

    // Une sortie sans instant ni `until` ne partirait jamais.
    let lost =
        refused(json!({ "children": [{ "type": "text", "text": "a", "anim": "scale_out" }] }));
    assert!(lost.contains("until"), "{lost}");

    // Le temps de sortir compte dans la durée de la scène.
    let late = scene(json!({ "children": [{ "type": "text", "text": "a",
        "anim": { "type": "fade_out", "at": 4, "duration": 1 } }] }));
    assert!(late.length() >= 5.0, "{}", late.length());
}

#[test]
fn a_wipe_hides_the_element_behind_its_edge() {
    let scene = scene(json!({ "duration": 1, "children": [{ "type": "rect",
        "width": 400, "height": 400, "color": "#ff0000",
        "anim": { "type": "wipe_out", "at": 0, "duration": 1, "easing": "linear" } }] }));
    let shown = frames(&scene, 108, 192, 2);

    // À mi-course, la moitié gauche est effacée.
    assert_eq!(pixel(&shown[1], 108, 40, 96)[3], 0);
    assert_eq!(pixel(&shown[1], 108, 68, 96), [255, 0, 0, 255]);
    assert_eq!(pixel(&shown[0], 108, 40, 96), [255, 0, 0, 255]);
}

#[test]
fn stacks_and_grids_stagger_their_entrances() {
    let scene = scene(json!({ "children": [
        { "type": "group", "layout": "stack", "at": 1, "children": [
            { "type": "text", "text": "One", "anim": "slide_in" },
            { "type": "text", "text": "Two", "anim": "slide_in" },
            { "type": "text", "text": "Still" },
            { "type": "text", "text": "Three", "anim": "fade_in" },
            { "type": "text", "text": "On cue", "anim": "fade_in", "at": 3 },
        ] },
        { "type": "group", "layout": "grid", "stagger": 0.2, "children": [
            { "type": "text", "text": "A", "anim": "pop" },
            { "type": "text", "text": "B", "anim": "pop" },
        ] },
        { "type": "group", "layout": "stack", "stagger": 0, "children": [
            { "type": "text", "text": "Together", "anim": "pop" },
            { "type": "text", "text": "Again", "anim": "pop" },
        ] },
        { "type": "group", "children": [
            { "type": "text", "text": "Free", "anim": "pop", "y": 0.2 },
            { "type": "text", "text": "Also free", "anim": "pop", "y": 0.8 },
        ] },
    ] }));

    let starts: Vec<String> = scene
        .root
        .tree()
        .into_iter()
        .filter_map(|e| match &e.shape {
            Shape::Text { text, .. } => Some(format!("{text}: {:.2}", e.start())),
            _ => None,
        })
        .collect();
    insta::assert_snapshot!(starts.join("\n"));
}

/// Un carré blanc traverse l'image en une seconde.
fn crossing(blur: bool) -> Scene {
    scene(
        json!({ "duration": 1, "motion_blur": blur, "background": "#000000", "children": [{
        "type": "rect", "width": 200, "height": 200, "color": "#ffffff",
        "animate": [{ "property": "x", "keyframes": [
            { "time": 0, "value": 0.1, "easing": "linear" }, { "time": 1, "value": 0.9 }
        ] }]
    }] }),
    )
}

#[test]
fn fast_moves_are_blurred_unless_asked_not_to() {
    // Pixels ni noirs ni blancs : les bords filés.
    let greys = |frame: &[u8]| {
        frame
            .chunks_exact(4)
            .filter(|p| p[0] > 25 && p[0] < 230)
            .count()
    };

    let sharp = frames(&crossing(false), 216, 384, 10);
    let soft = frames(&crossing(true), 216, 384, 10);
    assert!(
        greys(&soft[5]) > greys(&sharp[5]) * 2 + 20,
        "{} contre {}",
        greys(&soft[5]),
        greys(&sharp[5])
    );

    // Ce qui ne bouge pas reste net, et la même image d'une fois sur l'autre.
    let still = scene(json!({ "duration": 1, "background": "#000000",
        "children": [{ "type": "rect", "width": 200, "height": 200, "color": "#ffffff" }] }));
    let still = frames(&still, 216, 384, 10);
    assert_eq!(still[3], still[7]);
}

/// Le flou coûte au plus 30 % de temps de dessin sur les scènes d'exemple.
#[test]
#[ignore = "mesure de temps, à lancer à la main en --release"]
fn motion_blur_costs_at_most_30_percent() {
    let examples: Value = serde_json::from_str(include_str!("../examples.json")).unwrap();
    let theme = read_theme(examples["theme"].clone()).unwrap();

    let time = |blur: bool| {
        let started = std::time::Instant::now();
        for example in examples["scenes"].as_array().unwrap() {
            let mut value = example.clone();
            value["motion_blur"] = json!(blur);
            let Ok(mut scene) = Scene::with_theme(value, Some(theme.clone())) else {
                continue;
            };
            if scene.settle(Voice::default()).is_ok() && scene.wanted() == Wanted::default() {
                render_frames(&scene, 540, 960, 30, |_| true).unwrap();
            }
        }
        started.elapsed().as_secs_f64()
    };

    time(false);
    let (sharp, soft) = (time(false), time(true));
    eprintln!("sans flou {sharp:.2} s, avec {soft:.2} s");
    assert!(soft <= sharp * 1.3, "{soft:.2} s contre {sharp:.2} s");
}
