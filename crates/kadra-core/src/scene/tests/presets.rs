//! Gabarits : chacun se déplie, tient dans les zones sûres en 9:16 comme en 16:9.

use serde_json::{json, Value};

use super::*;

/// Un exemple de chaque gabarit, avec des textes de longueur ordinaire.
fn samples() -> Vec<(&'static str, Value)> {
    vec![
        (
            "title_reveal",
            json!({ "type": "title_reveal",
            "title": "Three habits of calm editors", "subtitle": "Learned the hard way" }),
        ),
        (
            "lower_third",
            json!({ "type": "lower_third", "name": "Awa Traoré",
            "role": "Motion designer" }),
        ),
        (
            "stat_counter",
            json!({ "type": "stat_counter", "value": 87, "suffix": " %",
            "label": "watch to the end" }),
        ),
        (
            "list_build",
            json!({ "type": "list_build", "title": "Before you post",
            "items": ["Cut the silences", "Check the sound", { "text": "Add captions", "at": 1.2 }] }),
        ),
        (
            "quote_card",
            json!({ "type": "quote_card",
            "quote": "Simplicity is the ultimate sophistication.", "author": "Leonardo da Vinci" }),
        ),
        (
            "compare",
            json!({ "type": "compare",
            "left": { "title": "Before", "items": ["12 hours a week", "Manual cuts"] },
            "right": { "title": "After", "items": ["2 hours a week", "Claude edits"] } }),
        ),
        (
            "cta_end",
            json!({ "type": "cta_end", "text": "Follow for part two",
            "button": "Follow", "handle": "@kadra" }),
        ),
    ]
}

fn preset_scene(preset: &Value) -> Scene {
    scene(json!({ "background": "#101014", "children": [preset] }))
}

/// L'image une fois tout entré, en caractères : `#` plein, `+` à moitié, `.` vide.
fn layout(scene: &Scene, width: u32, height: u32) -> (String, Vec<u8>) {
    let shown = frames(scene, width, height, 2);
    let frame = shown[shown.len().min(6) - 1].clone();
    let (cell_w, cell_h) = (4, 6);

    let mut art = String::new();
    for row in 0..height / cell_h {
        for col in 0..width / cell_w {
            let mut sum = 0u32;
            for y in row * cell_h..(row + 1) * cell_h {
                for x in col * cell_w..(col + 1) * cell_w {
                    // Écart au fond : tout ce qui est dessiné dessus.
                    let p = pixel(&frame, width, x, y);
                    sum += u32::from(p[0].abs_diff(0x10).max(p[1].abs_diff(0x10)));
                }
            }
            let mean = sum / (cell_w * cell_h);
            art.push(match mean {
                m if m > 96 => '#',
                m if m > 24 => '+',
                _ => '.',
            });
        }
        art.push('\n');
    }
    (art, frame)
}

#[test]
fn presets_unfold_into_simple_elements() {
    for (name, preset) in samples() {
        let scene = preset_scene(&preset);
        let tree = scene.root.tree();
        assert!(tree.len() > 2, "{name}");
        assert!(
            tree.iter().all(|e| {
                let anims = e
                    .anim
                    .iter()
                    .filter(|a| a.kind.role() == AnimRole::Entrance);
                anims.count() + usize::from(e.enter.is_some()) <= 1
            }),
            "{name} : une seule entrée par élément"
        );

        let unfolded = unfolded(&json!({ "children": [preset] }));
        assert_eq!(unfolded["children"][0]["type"], "group", "{name}");
    }

    // Ce que l'auteur donne au gabarit reste sur le groupe.
    let placed = element(json!({ "type": "title_reveal", "title": "Hi", "at": 2, "y": 0.3 }));
    assert_eq!((placed.start(), placed.y), (2.0, Some(0.3)));

    assert!(refused(json!({ "children": [{ "type": "title_reveal" }] })).contains("title"));
    let wrong = refused(json!({ "children": [{ "type": "lower_third", "name": "A", "size": 3 }] }));
    assert!(wrong.contains("size") && wrong.contains("role"), "{wrong}");
    assert!(
        refused(json!({ "children": [{ "type": "stat_counter", "value": "lots" }] }))
            .contains("value")
    );

    let catalogue = catalogue();
    assert_eq!(catalogue["presets"].as_object().unwrap().len(), 7);
    assert!(catalogue["presets"]["compare"]["settings"]["left"].is_string());
}

#[test]
fn presets_fit_the_safe_zones_in_both_formats() {
    let mut all = String::new();

    for (name, preset) in samples() {
        let scene = preset_scene(&preset);

        for (width, height) in [(108u32, 192u32), (192, 108)] {
            let (art, frame) = layout(&scene, width, height);
            all.push_str(&format!("{name} {width}x{height}\n{art}\n"));

            // Rien dans le bas de l'image, ni contre le bord droit en vertical.
            for y in 0..height {
                for x in 0..width {
                    let p = pixel(&frame, width, x, y);
                    if p[0].abs_diff(0x10) < 40 && p[1].abs_diff(0x10) < 40 {
                        continue;
                    }
                    let (fx, fy) = (x as f32 / width as f32, y as f32 / height as f32);
                    assert!(
                        fy < 0.82,
                        "{name} {width}x{height} : dessiné en bas, à {fy:.2}"
                    );
                    if height > width {
                        assert!(fx < 0.9, "{name} : contre le bord droit, à {fx:.2}");
                    }
                }
            }
        }
    }

    insta::assert_snapshot!(all);
}
