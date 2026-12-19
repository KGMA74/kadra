mod motion;
mod presets;

use serde_json::{json, Value};

use super::*;

fn scene(value: Value) -> Scene {
    let mut scene = Scene::read(value).unwrap();
    scene.settle(Voice::default()).unwrap();
    scene
}

fn refused(value: Value) -> String {
    Scene::read(value).unwrap_err().to_string()
}

/// Seul élément d'une scène.
fn element(value: Value) -> Element {
    match scene(json!({ "children": [value] })).root.shape {
        Shape::Group { mut children, .. } => children.remove(0),
        _ => panic!("la racine est un groupe"),
    }
}

fn frames(scene: &Scene, width: u32, height: u32, fps: u32) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    render_frames(scene, width, height, fps, |frame| {
        frames.push(frame.to_vec());
        true
    })
    .unwrap();
    frames
}

/// Une machine sans carte graphique, comme celle des tests automatiques, peut ne pas dessiner
/// en volume : les tests qui regardent l'image s'arrêtent là.
fn draws_solids() -> bool {
    let able = solid::gpu::Gpu::shared().is_ok();
    if !able {
        eprintln!("pas de dessin en volume ici : test ignoré");
    }
    able
}

/// `logo.png` : un rectangle vert deux fois plus large que haut.
fn add_logo(scene: &mut Scene) {
    let mut logo = tiny_skia::Pixmap::new(64, 32).unwrap();
    logo.fill(tiny_skia::Color::from_rgba8(0, 200, 0, 255));
    let photo = std::sync::Arc::new(Photo::new(logo));
    scene.files.pictures.insert("logo.png".into(), photo);
}

fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

#[test]
fn colors() {
    assert_eq!(parse_color("#ff8000").unwrap(), [255, 128, 0, 255]);
    assert_eq!(parse_color("#f80").unwrap(), [255, 136, 0, 255]);
    assert_eq!(parse_color("#00000080").unwrap(), [0, 0, 0, 128]);
    assert!(parse_color("rouge").is_err());
    assert!(parse_color("#12345").is_err());
}

#[test]
fn elements_enter_animate_and_leave() {
    let title = element(json!({
        "type": "text", "text": "Bonjour", "start": 1, "end": 3,
        "enter": "slide_up", "exit": "fade", "transition": 0.5,
        "animate": [{ "property": "scale", "keyframes": [
            { "time": 1, "value": 1 }, { "time": 3, "value": 2, "easing": "linear" }
        ]}]
    }));

    assert!(title.pose(0.9).is_none());
    assert!(title.pose(3.0).is_none());

    let entering = title.pose(1.0).unwrap();
    assert_eq!(entering.opacity, 0.0);
    assert!((entering.y - 0.58).abs() < 1e-6);

    let settled = title.pose(2.0).unwrap();
    assert_eq!((settled.y, settled.opacity, settled.scale), (0.5, 1.0, 1.5));

    let leaving = title.pose(2.75).unwrap();
    assert!((leaving.opacity - 0.5).abs() < 1e-6);
}

#[test]
fn counters_count_and_pops_overshoot() {
    let counter = element(json!({
        "type": "counter", "from": 0, "to": 100, "count": 2, "enter": "pop"
    }));

    assert_eq!(counter.pose(0.0).unwrap().progress, 0.0);
    assert_eq!(counter.pose(1.0).unwrap().progress, 0.5);
    assert_eq!(counter.pose(5.0).unwrap().progress, 1.0);
    assert!(counter.pose(0.35).unwrap().scale > 1.0);
}

#[test]
fn named_animations_move_elements() {
    let chip = element(json!({
        "type": "chip", "text": "a", "at": 1,
        "anim": { "slide_in": { "from": "left", "distance": 250 } }
    }));
    let start = chip.pose(1.0).unwrap();
    assert_eq!((start.dx, start.opacity), (-250.0, 0.0));
    let end = chip.pose(1.4).unwrap();
    assert_eq!((end.dx, end.opacity), (0.0, 1.0));

    // Une liste, un réglage commun, et la secousse en raccourci.
    let card = element(json!({
        "type": "card", "rotation": -5, "speed": 1.5,
        "anim": ["pop", "rotate_in"], "shake": { "t0": 2 }
    }));
    assert_eq!(card.pose(0.0).unwrap().rotation, -25.0);
    assert_eq!(card.pose(1.0).unwrap().rotation, -5.0);
    assert!((card.pose(0.0).unwrap().scale - 0.55).abs() < 1e-6);
    assert_eq!(card.pose(1.0).unwrap().dx, 0.0);
    assert!(card.pose(2.03).unwrap().dx > 5.0);

    let stamp = element(json!({ "type": "stamp", "text": "NON", "anim": "stamp" }));
    assert!((stamp.pose(0.0).unwrap().scale - 1.7).abs() < 1e-6);
    assert!((stamp.pose(1.0).unwrap().scale - 1.0).abs() < 1e-6);

    // Sans animation choisie, un élément qui arrive en route apparaît en fondu.
    let soft = element(json!({ "type": "chip", "text": "a", "at": 1 }));
    assert_eq!(soft.pose(1.0).unwrap().opacity, 0.0);
}

#[test]
fn scenes_are_checked() {
    assert!(Scene::read(json!({
        "duration": 3, "background": "#101828", "background_to": "#000",
        "elements": [{ "type": "circle", "radius": 0.2, "stroke": 0.02, "enter": "draw" }]
    }))
    .is_ok());

    refused(json!({ "duration": 90 }));
    refused(json!({ "elements": [{ "type": "text", "text": "a", "font": "Comic" }] }));
    refused(json!({ "elements": [
        { "type": "rect", "width": 1, "height": 1, "color": "bleu" }
    ]}));

    let error = refused(json!({ "children": [{ "type": "chip", "text": "a", "colour": "bad" }] }));
    assert!(
        error.contains("colour") && error.contains("color"),
        "{error}"
    );
    let error = refused(json!({ "children": [{ "type": "puce", "text": "a" }] }));
    assert!(error.contains("badge"), "{error}");
    let error = refused(json!({ "children": [{ "type": "text", "text": "a", "anim": "zoom" }] }));
    assert!(error.contains("slide_in"), "{error}");
    refused(json!({ "children": [{ "text": "a" }] }));

    let mut nested = json!({ "type": "circle", "radius": 0.1 });
    for _ in 0..40 {
        nested = json!({ "children": [nested] });
    }
    refused(nested);
}

#[test]
fn draws_backgrounds_shapes_and_text() {
    let scene = scene(json!({
        "duration": 1,
        "background": "#000000",
        "background_to": "#0000ff",
        "elements": [
            { "type": "rect", "x": 0.25, "y": 0.25, "width": 0.2, "height": 0.2, "color": "#ff0000" },
            { "type": "circle", "x": 0.75, "y": 0.25, "radius": 0.1, "color": "#00ff00", "start": 0.5 },
            { "type": "counter", "from": 0, "to": 88, "y": 0.7, "count": 0.01, "font": "Archivo Black" },
        ]
    }));
    let frames = frames(&scene, 200, 200, 4);

    assert_eq!(frames.len(), 4);
    assert_eq!(frames[0].len(), 200 * 200 * 4);

    // Le rectangle, puis le cercle qui n'arrive qu'à 0,5 s.
    assert_eq!(pixel(&frames[0], 200, 50, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&frames[0], 200, 150, 50)[1], 0);
    assert_eq!(pixel(&frames[2], 200, 150, 50), [0, 255, 0, 255]);

    // Le dégradé descend vers le bleu.
    assert!(pixel(&frames[0], 200, 5, 195)[2] > 240);
    assert!(pixel(&frames[0], 200, 5, 5)[2] < 15);

    // Le compteur écrit quelque chose de blanc autour de son centre.
    let white = (40..160)
        .flat_map(|x| (120..160).map(move |y| (x, y)))
        .filter(|(x, y)| pixel(&frames[3], 200, *x, *y)[0] > 200)
        .count();
    assert!(white > 100, "{white}");
}

#[test]
fn a_transparent_scene_fades_out_whole() {
    let scene = scene(json!({
        "duration": 1, "fade_out": 0.5,
        "children": [
            { "type": "rect", "width": 0.5, "height": 0.5, "color": "#ff0000" },
            { "type": "rect", "width": 0.2, "height": 0.2, "color": "#0000ff" }
        ]
    }));
    assert!(scene.is_transparent());

    let frames = frames(&scene, 100, 100, 4);
    assert_eq!(pixel(&frames[0], 100, 2, 2), [0, 0, 0, 0]);
    assert_eq!(pixel(&frames[2], 100, 50, 50), [0, 0, 255, 255]);

    // À mi-chemin du fondu : le bleu ne laisse pas voir le rouge qu'il cache, et la couleur
    // reste entière puisque l'alpha n'y est pas mêlé.
    let [r, _, b, a] = pixel(&frames[3], 100, 50, 50);
    assert!(
        r == 0 && b >= 254 && (126..=129).contains(&a),
        "{r} {b} {a}"
    );
}

#[test]
fn stacks_and_grids_arrange_their_children() {
    let square =
        |color: &str| json!({ "type": "rect", "width": 100, "height": 100, "color": color });
    let drawn = |group: Value| {
        let mut scene = json!({ "duration": 0.5, "fade_out": 0, "children": [group] });
        scene["background"] = json!("#000000");
        frames(&self::scene(scene), 1080, 1920, 2).remove(0)
    };

    // `y` est le centre du premier.
    let stack = drawn(json!({
        "layout": "stack", "gap": 50, "y": 0.25,
        "children": [square("#ff0000"), square("#00ff00")]
    }));
    assert_eq!(pixel(&stack, 1080, 540, 480)[0], 255);
    assert_eq!(pixel(&stack, 1080, 540, 555)[..3], [0, 0, 0]);
    assert_eq!(pixel(&stack, 1080, 540, 630)[1], 255);

    // Sans `y`, le bloc est centré.
    let grid = drawn(json!({
        "layout": "grid", "cols": 2, "gap": 40,
        "children": [square("#ff0000"), square("#00ff00"), square("#0000ff")]
    }));
    assert_eq!(pixel(&grid, 1080, 470, 890)[0], 255);
    assert_eq!(pixel(&grid, 1080, 610, 890)[1], 255);
    assert_eq!(pixel(&grid, 1080, 470, 1030)[2], 255);
    assert_eq!(pixel(&grid, 1080, 610, 1030)[..3], [0, 0, 0]);
}

#[test]
fn the_last_option_chosen_wins() {
    let option = |selected: Value| json!({ "type": "option", "name": "a", "selected": selected });
    let shot = |t: f32| {
        let scene = scene(json!({
            "duration": 5, "theme": { "colors": { "accent": "#00ff00" } },
            "children": [{ "type": "phone", "screens": [
                { "content": [option(json!(true)), option(json!(2))] }
            ]}]
        }));
        contact_sheet(&scene, 540, 960, &[t]).unwrap()
    };

    // Vert de la bordure, en haut de chaque option.
    let green = |png: &[u8], y: u32| {
        let image = tiny_skia::Pixmap::decode_png(png).unwrap();
        (y - 8..y + 8).any(|y| {
            let p = image.pixel(270, y).unwrap();
            p.green() > 200 && p.red() < 60
        })
    };
    let top = (1920.0 - SCREEN_TALL) / 4.0 + 50.0;
    let (first, second) = (top as u32 + 1, (top + 60.0) as u32 + 1);

    assert!(green(&shot(1.0), first) && !green(&shot(1.0), second));
    assert!(!green(&shot(3.0), first) && green(&shot(3.0), second));
}

const SCREEN_TALL: f32 = 1112.0;

#[test]
fn every_listed_element_can_be_drawn() {
    let catalogue = catalogue();
    let primitives = catalogue["primitives"].as_object().unwrap();

    for (name, _) in primitives {
        let mut element = json!({ "type": name });
        let settings: &[(&str, Value)] = match name.as_str() {
            "group" => &[("children", json!([{ "type": "chip", "text": "a" }]))],
            "text" | "chip" | "button" | "stamp" | "success" | "extrude_text" | "coin" => {
                &[("text", json!("Bonjour"))]
            }
            "counter" => &[("from", json!(0)), ("to", json!(10))],
            "rect" => &[("width", json!(0.2)), ("height", json!(0.2))],
            "circle" => &[("radius", json!(0.2))],
            "badge" => &[("number", json!(1)), ("label", json!("Un"))],
            "phone" | "phone3d" => &[("screens", json!([{ "content": [{ "type": "card" }] }]))],
            "scene3d" => &[("children", json!([{ "type": "card3d" }]))],
            "field" => &[("label", json!("Nom")), ("value", json!("Awa"))],
            "option" => &[("name", json!("Awa"))],
            "image" => &[("file", json!("logo.png"))],
            "lathe" => &[("profile", json!([[0, -100], [80, 0], [0, 100]]))],
            "sweep" => &[("path", json!([[-200, 0, 0], [200, 0, 0]]))],
            "extrude" => &[("path", json!("M0 0 L100 0 L50 80 Z"))],
            "mesh" => &[
                (
                    "positions",
                    json!([[-100, 100, 0], [100, 100, 0], [0, -100, 0]]),
                ),
                ("indices", json!([[0, 1, 2]])),
            ],
            "object" => &[("children", json!([{ "type": "sphere" }]))],
            "list_row" => &[("title", json!("Awa"))],
            "panel" => &[("title", json!("Solde")), ("value", json!("10 €"))],
            _ => &[],
        };
        for (key, value) in settings {
            element[*key] = value.clone();
        }

        let mut scene = scene(json!({ "duration": 1, "children": [element] }));
        add_logo(&mut scene);
        if scene.root.children().any(Element::is_solid) && !draws_solids() {
            continue;
        }
        let drawn = frames(&scene, 108, 192, 2).remove(1);
        let painted = drawn.chunks(4).filter(|p| p[3] > 15).count();
        assert!(painted > 10, "{name} : {painted}");
    }
}

/// Sept scènes d'une vraie vidéo, écrites comme Claude les écrirait.
#[test]
fn the_example_scenes_can_be_drawn() {
    let examples: Value = serde_json::from_str(include_str!("examples.json")).unwrap();
    let theme = read_theme(examples["theme"].clone()).unwrap();
    let said = "Un Deux Trois cartes frais jours Orange Moov bien Netflix Spotify AliExpress \
                Amazon Canva ChatGPT pubs";
    let words: Vec<crate::transcribe::Word> = said
        .split_whitespace()
        .enumerate()
        .map(|(i, word)| crate::transcribe::Word {
            start: i as f64 * 0.5,
            end: i as f64 * 0.5 + 0.4,
            text: word.into(),
        })
        .collect();
    let voice = Voice {
        words: &words,
        start: Some(0.0),
    };

    for example in examples["scenes"].as_array().unwrap() {
        let name = &example["id"];
        let mut scene = Scene::with_theme(example.clone(), Some(theme.clone())).unwrap();
        scene.settle(voice).unwrap();
        scene.validate().unwrap();

        let times = [0.2, scene.length() - 0.5];
        let canvas = contact_sheet(&scene, 108, 192, &times).unwrap();
        assert!(canvas.len() > 1000, "{name}");

        // Claude les prend pour modèles : une entrée par élément, une emphase par scène.
        let elements = scene.root.tree();
        let count = |e: &Element, role| e.anim.iter().filter(|a| a.kind.role() == role).count();
        for element in &elements {
            assert!(count(element, AnimRole::Entrance) <= 1, "{name}");
        }

        let emphasis: usize = elements.iter().map(|e| count(e, AnimRole::Emphasis)).sum();
        assert!(emphasis <= 1, "{name} : {emphasis} emphases");

        // Rien sous 42 px : lisible sur un téléphone.
        let mut sizes = Vec::new();
        collect_sizes(example, &mut sizes);
        assert!(sizes.iter().all(|s| *s >= 42.0), "{name} : {sizes:?}");
    }
}

#[test]
fn elements_turn_in_space() {
    let card = element(json!({
        "type": "card", "transform3d": { "rotate_x": 5, "back": { "type": "card_back", "cvv": true } },
        "anim": [
            { "type": "swing_in", "from": -50, "duration": 0.6 },
            { "type": "flip", "at": 1, "duration": 0.9 }
        ]
    }));
    let space = |t: f32| card.pose(t).unwrap().space.unwrap();
    assert_eq!((space(0.0).x, space(0.0).y), (5.0, -50.0));
    assert!(space(0.9).y.abs() < 1e-3);
    // Dépasse un peu le demi-tour, puis s'y pose.
    assert!((1..18).any(|i| space(1.0 + i as f32 / 20.0).y > 185.0));
    assert!((space(2.0).y - 180.0).abs() < 1e-3 && space(2.0).is_turned());

    // Sans mouvement ni réglage dans l'espace, l'élément reste à plat.
    assert!(element(json!({ "type": "card" }))
        .pose(1.0)
        .unwrap()
        .space
        .is_none());

    // Le regard suit le point.
    let phone = element(json!({
        "type": "phone", "screens": [],
        "anim": { "follow_pointer": { "target": [{ "time": 0, "x": 0.5, "y": 0.5 },
                                                 { "time": 2, "x": 1, "y": 0 }] } }
    }));
    let looking = phone.pose(3.0).unwrap().space.unwrap();
    assert_eq!((looking.x, looking.y), (18.0, 18.0));
}

#[test]
fn a_flipped_card_shows_its_back() {
    let scene = scene(json!({
        "duration": 2, "fade_out": 0,
        "children": [{
            "type": "card", "color": "#ff0000",
            "transform3d": { "shadow": { "opacity": 0 }, "shine": false,
                             "back": { "type": "card_back", "color": "#0000ff", "cvv": "123" } },
            "anim": { "flip": { "duration": 1, "easing": "linear" } }
        }]
    }));
    let frames = frames(&scene, 270, 480, 4);

    // Bas de la carte : la couleur de la face visible, sans transparence.
    let seen = |frame: &[u8]| pixel(frame, 270, 135, 288);
    assert!(seen(&frames[0])[0] > 150 && seen(&frames[0])[3] == 255);
    assert!(seen(&frames[5])[2] > 150 && seen(&frames[5])[0] < 60);

    // Le cryptogramme est à droite, donc pas en miroir : case blanche de ce côté seulement.
    let white = |x: u32| pixel(&frames[5], 270, x, 240)[0] > 250;
    assert!((200..225).any(white) && !(45..70).any(white));

    // De chant, elle disparaît presque.
    let covered = |frame: &[u8]| frame.chunks(4).filter(|p| p[3] > 60).count();
    assert!(covered(&frames[2]) * 10 < covered(&frames[0]));
}

#[test]
fn solids_are_written_like_flat_elements() {
    let card = element(json!({
        "type": "card3d", "brand": "Kadra", "color": "#ff0000", "thickness": 20
    }));
    let Shape::Solid {
        body,
        thickness,
        front,
        back,
        ..
    } = &card.shape
    else {
        panic!("une carte en volume");
    };
    assert_eq!((*body, *thickness), (Body::Card, Some(20.0)));
    assert!(matches!(&front.shape, Shape::Card { brand: Some(brand), .. } if brand == "Kadra"));
    assert_eq!(front.color.as_deref(), Some("#ff0000"));
    // Sans dos donné, la carte a le sien.
    let back = back.as_ref().unwrap();
    assert!(matches!(back.shape, Shape::CardBack { .. }));

    // Un nombre frappé sur une pièce s'écrit aussi sans guillemets.
    let coin = element(json!({ "type": "coin", "text": 50 }));
    let Shape::Solid { front, .. } = &coin.shape else {
        panic!("une pièce");
    };
    assert!(matches!(&front.shape, Shape::CoinFace { text, .. } if text == "50"));

    let flat = json!({ "children": [{ "type": "scene3d", "children": [{ "type": "card" }] }] });
    assert!(refused(flat).contains("ne contiennent que des objets en volume"));
    let empty = json!({ "children": [{ "type": "extrude_text", "text": " " }] });
    assert!(refused(empty).contains("ne peut pas être vide"));
}

#[test]
fn a_solid_keeps_its_colors_and_turns() {
    if !draws_solids() {
        return;
    }
    let scene = scene(json!({
        "duration": 2, "fade_out": 0,
        "children": [{
            "type": "card3d", "color": "#ff0000",
            "transform3d": { "shadow": { "opacity": 0 },
                             "back": { "type": "card_back", "color": "#0000ff", "cvv": "123" } },
            "anim": { "flip": { "duration": 1, "easing": "linear" } }
        }]
    }));
    let frames = frames(&scene, 270, 480, 4);

    let seen = |frame: &[u8]| pixel(frame, 270, 135, 288);
    assert!(seen(&frames[0])[0] > 130 && seen(&frames[0])[3] == 255);
    assert!(seen(&frames[5])[2] > 130 && seen(&frames[5])[0] < 80);

    // Le dos se lit à l'endroit : à droite la case blanche du cryptogramme, à gauche la
    // signature, un peu plus sombre.
    let lightest = |columns: std::ops::Range<u32>| {
        columns
            .map(|x| pixel(&frames[5], 270, x, 240)[0])
            .max()
            .unwrap()
    };
    let (signature, code) = (lightest(45..70), lightest(200..225));
    assert!(code > signature + 5, "{signature} {code}");

    // De chant, il reste la tranche.
    let covered = |frame: &[u8]| frame.chunks(4).filter(|p| p[3] > 60).count();
    let edge = covered(&frames[2]);
    assert!(edge > 60 && edge * 8 < covered(&frames[0]), "{edge}");
}

#[test]
fn the_nearest_solid_hides_the_others() {
    if !draws_solids() {
        return;
    }
    let plane = |color: &str, z: i32| {
        json!({ "type": "plane", "width": 500, "height": 500, "color": color,
                "transform3d": { "z": z } })
    };
    let center = |children: Value| {
        let scene = scene(json!({
            "duration": 1, "fade_out": 0,
            "children": [{ "type": "scene3d", "ground": false, "children": children }]
        }));
        pixel(&frames(&scene, 270, 480, 2)[0], 270, 135, 240)
    };

    for children in [
        json!([plane("#00ff00", 300), plane("#ff0000", -300)]),
        json!([plane("#ff0000", -300), plane("#00ff00", 300)]),
    ] {
        let [red, green, _, alpha] = center(children);
        assert!(green > 200 && red < 60 && alpha == 255, "{red} {green}");
    }
}

#[test]
fn solids_cast_shadows_on_the_ground() {
    if !draws_solids() {
        return;
    }
    let dark = |ground: Value| {
        let scene = scene(json!({
            "duration": 1, "fade_out": 0, "background": "#ffffff",
            "children": [{
                "type": "scene3d", "camera": { "pitch": 20 }, "ground": ground,
                "children": [{ "type": "plane", "width": 500, "height": 400, "color": "#ffffff" }]
            }]
        }));
        let frame = frames(&scene, 270, 480, 2).remove(0);
        // Sous l'objet, là où rien d'autre n'est dessiné.
        (330..430)
            .flat_map(|y| (60..210).map(move |x| (x, y)))
            .filter(|(x, y)| pixel(&frame, 270, *x, *y)[0] < 235)
            .count()
    };

    assert_eq!(dark(json!(false)), 0);
    assert!(dark(json!({ "y": 0.75 })) > 200);
}

/// Planche d'essai : `KADRA_SCENE=scene.json KADRA_SHEET=planche.png KADRA_TIMES=0,1.5
/// cargo test -p kadra-core --release draws_a_sheet -- --ignored --nocapture`.
#[test]
#[ignore = "pour regarder une scène et mesurer son temps de dessin"]
fn draws_a_sheet() {
    let file = std::path::PathBuf::from(std::env::var("KADRA_SCENE").unwrap());
    let json = std::fs::read_to_string(&file).unwrap();
    let mut scene = scene(serde_json::from_str(&json).unwrap());
    for name in scene.wanted().pictures {
        let photo = Photo::read(&std::fs::read(file.with_file_name(&name)).unwrap()).unwrap();
        scene.files.pictures.insert(name, photo.into());
    }
    let times: Vec<f32> = std::env::var("KADRA_TIMES")
        .unwrap_or_else(|_| "0.5,1.5,2.5".into())
        .split(',')
        .map(|t| t.trim().parse().unwrap())
        .collect();

    let sheet = contact_sheet(&scene, 540, 960, &times).unwrap();
    std::fs::write(std::env::var("KADRA_SHEET").unwrap(), sheet).unwrap();

    for fps in [30, 60] {
        let start = std::time::Instant::now();
        let mut count = 0;
        render_frames(&scene, 1080, 1920, fps, |_| {
            count += 1;
            true
        })
        .unwrap();
        let spent = start.elapsed().as_secs_f32();
        println!(
            "{fps} i/s : {count} images en {spent:.2} s, {:.2} s par seconde de vidéo",
            spent / scene.length()
        );
    }
}

#[test]
fn pictures_keep_their_proportions() {
    let mut logo = scene(json!({ "duration": 1, "children": [
        { "type": "image", "file": "logo.png", "width": 0.5 }
    ] }));
    assert!(logo.wanted().pictures.contains("logo.png"));
    let missing = render_frames(&logo, 108, 192, 1, |_| true).unwrap_err();
    assert!(missing.to_string().contains("logo.png"));

    add_logo(&mut logo);
    let frame = frames(&logo, 108, 192, 1).remove(0);
    assert_eq!(pixel(&frame, 108, 54, 96), [0, 200, 0, 255]);
    // 54 pixels de large, 27 de haut.
    assert_eq!(pixel(&frame, 108, 29, 96)[3], 255);
    assert_eq!(pixel(&frame, 108, 54, 85)[3], 255);
    assert_eq!(pixel(&frame, 108, 54, 79)[3], 0);

    // Coupée, elle remplit sa boîte.
    let mut square = scene(json!({ "duration": 1, "children": [
        { "type": "image", "file": "logo.png", "width": 0.5, "height": 0.5, "fit": "cover" }
    ] }));
    add_logo(&mut square);
    let frame = frames(&square, 108, 192, 1).remove(0);
    assert_eq!(pixel(&frame, 108, 54, 75)[3], 255);
    assert_eq!(pixel(&frame, 108, 24, 96)[3], 0);
}

#[test]
fn free_shapes_are_read() {
    let mesh = element(json!({
        "type": "mesh", "positions": [[0, 0, 0], [90, 0, 0], [0, 90, 0]], "indices": [[0, 1, 2]],
        "finish": "metal", "color": "#ff0000"
    }));
    let Shape::Form { form, finish, .. } = &mesh.shape else {
        panic!("une forme libre");
    };
    assert_eq!(*finish, Material::Metal);
    assert!(matches!(form, Form::Mesh { indices, .. } if *indices == [0, 1, 2]));
    assert_eq!(mesh.color.as_deref(), Some("#ff0000"));

    let wrong = |value: Value| refused(json!({ "children": [value] }));
    assert!(wrong(json!({ "type": "sphere", "width": 3 })).contains("width"));
    assert!(wrong(json!({ "type": "box", "finish": "bois" })).contains("bois"));
    assert!(
        wrong(json!({ "type": "object", "children": [{ "type": "text", "text": "a" }] }))
            .contains("sphere")
    );

    let block = json!({ "type": "box", "anim": "draw_along" });
    assert!(wrong(block).contains("draw_along"));
    let lost = json!({ "type": "sphere", "anim": "follow_path" });
    assert!(wrong(lost).contains("path"));

    // Le temps de se construire compte dans la durée.
    let path = json!([[-200, 0, 0], [200, 0, 0]]);
    let bridge = scene(json!({ "children": [{ "type": "sweep", "path": path,
        "anim": { "type": "draw_along", "delay": 1, "duration": 4 } }] }));
    assert!(bridge.length() >= 5.0, "{}", bridge.length());
}

#[test]
fn a_path_is_built_and_followed() {
    if !draws_solids() {
        return;
    }
    let path = json!([[-400, 0, 0], [400, 0, 0]]);
    let scene = scene(
        json!({ "duration": 3, "children": [{ "type": "scene3d", "children": [
        { "type": "sweep", "path": path, "radius": 20, "color": "#ff0000",
          "anim": { "type": "draw_along", "duration": 2, "easing": "linear" } },
        { "type": "sphere", "radius": 40, "finish": "light", "color": "#00ff00",
          "anim": { "type": "follow_path", "path": path, "duration": 2, "easing": "linear" } }
    ] }] }),
    );

    let shown = frames(&scene, 108, 192, 1);
    // Au départ, seuls le point et son halo ; à mi-chemin, une moitié du tube ; à la fin, tout.
    assert_eq!(pixel(&shown[0], 108, 14, 96), [0, 255, 0, 255]);
    assert_eq!(pixel(&shown[0], 108, 34, 96)[0], 0);
    assert!(pixel(&shown[0], 108, 21, 96)[1] > 20);
    assert_eq!(pixel(&shown[1], 108, 54, 96), [0, 255, 0, 255]);
    assert!(pixel(&shown[1], 108, 34, 96)[0] > 120);
    assert_eq!(pixel(&shown[1], 108, 74, 96)[0], 0);
    assert!(pixel(&shown[2], 108, 74, 96)[0] > 120);
}

#[test]
fn parts_move_with_their_object() {
    if !draws_solids() {
        return;
    }
    // Deux boules de part et d'autre : un demi-tour les échange.
    let ball = |x: i32, color: &str| {
        json!({ "type": "sphere", "radius": 60, "color": color, "finish": "light",
                "position": [x, 0, 0] })
    };
    let seen = |angle: i32| {
        let scene = scene(json!({ "duration": 1, "children": [{ "type": "object",
            "transform3d": { "rotate_y": angle },
            "children": [ball(-250, "#ff0000"), ball(250, "#0000ff")] }] }));
        let frame = frames(&scene, 108, 192, 1).remove(0);
        [29, 79].map(|x| {
            let [red, _, blue, _] = pixel(&frame, 108, x, 96);
            (red > 200, blue > 200)
        })
    };
    assert_eq!(seen(0), [(true, false), (false, true)]);
    assert_eq!(seen(180), [(false, true), (true, false)]);
}

/// Tailles de texte données dans une description.
fn collect_sizes(value: &Value, sizes: &mut Vec<f64>) {
    match value {
        Value::Object(object) => {
            if let Some(size) = object.get("size").and_then(Value::as_f64) {
                sizes.push(size);
            }
            object.values().for_each(|v| collect_sizes(v, sizes));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_sizes(v, sizes)),
        _ => {}
    }
}

fn plaque(width: u32, text: &str) -> Scene {
    scene(json!({
        "duration": 1,
        "children": [
            {
                "type": "rect",
                "width": width,
                "height": 180,
                "color": "#000000"
            },
            {
                "type": "text",
                "text": text,
                "size": 40,
                "color": "#ffffff"
            }
        ]
    }))
}

const PHRASE: &str = "initié depuis la maison · reste ouvert";

#[test]
fn narrow_plate_needs_two_lines() {
    assert_eq!(overflows(&plaque(640, PHRASE), 1080, 1080).len(), 1);
    let lines = PHRASE.replace(" · ", "\n");
    assert!(overflows(&plaque(640, &lines), 1080, 1080).is_empty());
}

#[test]
fn wide_plate_matches_pixels() {
    let scene = plaque(820, PHRASE);
    let frame = &frames(&scene, 1080, 1080, 2)[1];
    let whites = (0..1080)
        .filter(|x| {
            (480..600).any(|y| {
                let i = (y * 1080 + x) * 4;
                frame[i] > 245 && frame[i + 3] > 245
            })
        })
        .collect::<Vec<usize>>();
    let span = whites.last().unwrap() - whites.first().unwrap() + 1;
    assert!(span > 640, "{span}");
    assert_eq!(
        !overflows(&scene, 1080, 1080).is_empty(),
        span > 820,
        "{span}"
    );
}

#[test]
fn plane_respects_text_scale_and_left_margin() {
    let check = |scale| {
        let s = scene(json!({
            "children": [{
                "type": "plane",
                "width": 820,
                "height": 180,
                "children": [{
                    "type": "text",
                    "text": PHRASE,
                    "size": 40,
                    "align": "left",
                    "x": 0.25,
                    "scale": scale
                }]
            }]
        }));
        overflows(&s, 1080, 1080)
    };
    assert_eq!(check(1.0).len(), 1);
    assert!(check(0.5).is_empty());
}
