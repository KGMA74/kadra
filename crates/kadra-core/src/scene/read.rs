//! Lecture d'une scène écrite en JSON par Claude : raccourcis acceptés, clés vérifiées.
//!
//! Une clé inconnue est refusée avec la liste de celles qui existent : ignorée, elle
//! donnerait une image fausse sans explication.

use serde_json::{json, Map, Value};

use super::{Anim, Background, Element, Scene, Theme, FADE_OUT, MAX_DEPTH};
use crate::{Error, Result};

/// Élément que Claude peut composer : nom, rôle, puis chaque réglage et ce qu'il fait.
type Primitive = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const SCENE: &[(&str, &str)] = &[
    (
        "duration",
        "seconds, 0.5 to 60; default: 2.5 s after the last thing that appears",
    ),
    (
        "background",
        "\"transparent\" (default, laid over the edit), \"theme\", \"#rrggbb\", or {type: \
         linear, top, bottom} / {type: radial, center, top, bottom, corner}",
    ),
    (
        "background_to",
        "bottom colour: makes `background` a vertical gradient",
    ),
    (
        "fade_out",
        "seconds during which everything fades at the end; default 0.22 when transparent, \
         else 0. Use 0 for the last scene",
    ),
    ("layout", "free (default), stack or grid: see group"),
    ("gap", "see group"),
    ("row_gap", "see group"),
    ("cols", "see group"),
    ("x", "see group"),
    ("y", "see group"),
    ("children", "the elements, drawn in order (also: elements)"),
];

const COMMON: &[(&str, &str)] = &[
    (
        "x",
        "centre, fraction of the frame, default 0.5; in a stack or grid, 0.5 is its own place",
    ),
    ("y", "same, from the top"),
    ("color", "a theme colour name or #rrggbb"),
    ("scale", "default 1"),
    ("rotation", "degrees, counterclockwise"),
    ("opacity", "0 to 1"),
    (
        "at",
        "when it appears: seconds from the start of the scene, or {word, offset}: when the \
         voice says this word (offset -0.1 recommended; needs start). Several words work too",
    ),
    ("until", "when it disappears, same format"),
    ("delay", "seconds added to at"),
    (
        "anim",
        "a name, {name: {settings}} or {type: name, settings}, or a list of them: see anims",
    ),
    ("speed", "default speed of its anims"),
    ("shake", "{t0}: shorthand for the shake anim"),
    (
        "enter",
        "simple entrance: fade, pop, slide_up, slide_down, slide_left, slide_right, draw, type",
    ),
    ("exit", "same, before until"),
    ("transition", "seconds of enter and exit, default 0.5"),
    (
        "animate",
        "keyframes: [{property: x|y|scale|rotation|opacity|progress, keyframes: [{time, \
         value, easing: linear|ease|hold}]}]",
    ),
    (
        "transform3d",
        "lays the element on a plane in perspective: {rotate_x (positive: top goes away), \
         rotate_y (positive: right goes away), rotate_z (clockwise), perspective: 1200 (small = \
         strong), z, back: element seen from behind, e.g. {type: card_back}, shadow: {opacity \
         0.45, blur 30, offset_y 24, follow_tilt true}, shine: moving gloss, default on a card}. \
         The 3D anims work without it",
    ),
];

const ANIMS: &[(&str, &str)] = &[
    ("fade_in", "appears"),
    ("pop", "grows with a small bounce"),
    (
        "slide_in",
        "from: left|right|up|down, distance: pixels (250)",
    ),
    (
        "shake",
        "a short jolt around `at` (scene time), distance: pixels (14)",
    ),
    ("float", "floats up and down forever"),
    ("pulse", "its size beats forever"),
    ("stamp", "falls and lands like a rubber stamp"),
    ("rotate_in", "arrives tilted"),
    ("draw_line", "a line or bar grows"),
    (
        "swing_in",
        "3D: arrives turned and straightens up; from: degrees (-60), duration (0.6)",
    ),
    (
        "flip",
        "3D: half turn showing transform3d.back; axis: y|x, duration (0.9), amount: degrees (180), \
         easing: back|ease|linear. Two flips come back to the front",
    ),
    (
        "tilt",
        "3D: sways gently forever as if held in a hand; amount: degrees (8)",
    ),
    ("orbit", "3D: turns forever; speed: degrees per second (60)"),
    (
        "push_in",
        "3D: comes towards the camera; from_z (-600), to_z (0), duration (0.8)",
    ),
    (
        "follow_pointer",
        "3D: faces a point; target: {x, y} or [{time, x, y}], amount: degrees (18)",
    ),
];

const ANIM_SETTINGS: &str = "every anim takes at, delay (seconds) and speed";

const PRIMITIVES: &[Primitive] = &[
    (
        "group",
        "container; type may be left out when there are children",
        &[
            (
                "layout",
                "free: each child at its own x, y. stack: one under the other, centred. grid: \
                 cols columns. For stack and grid, y is the centre of the first row; without y \
                 the whole block is centred",
            ),
            ("gap", "between children, default 40"),
            (
                "row_gap",
                "grid only, between rows, default: gap, 66 at most",
            ),
            ("cols", "grid only, default 2"),
            ("children", "elements or other groups"),
        ],
    ),
    (
        "text",
        "title or caption",
        &[
            ("text", "\\n starts a new line"),
            ("size", "default 0.08"),
            ("bold", "default true"),
            ("font", "another of Kadra's fonts"),
            ("align", "left, center, right: which side sits on x"),
        ],
    ),
    (
        "counter",
        "number rolling from `from` to `to`",
        &[
            ("from", "number"),
            ("to", "number"),
            ("decimals", "0 to 6"),
            ("prefix", "e.g. $"),
            ("suffix", "e.g. \" %\""),
            ("size", "default 0.2"),
            ("font", "another of Kadra's fonts"),
            ("count", "seconds, default 1.5"),
        ],
    ),
    (
        "rect",
        "rectangle, bar of a chart, progress bar",
        &[
            ("width", "size"),
            ("height", "size"),
            ("radius", "corners"),
            ("stroke", "outline only, this thick"),
            ("grow", "up or right: how it draws"),
        ],
    ),
    (
        "circle",
        "disc, or ring with stroke",
        &[("radius", "size"), ("stroke", "thickness of the ring")],
    ),
    (
        "line",
        "decorative centred line, or a segment from (x, y) to (x2, y2)",
        &[
            ("width", "its length; with x2 and y2, its thickness"),
            ("thickness", "default 8 px"),
            ("x2", "end of a segment"),
            ("y2", "end of a segment"),
        ],
    ),
    (
        "chip",
        "pill with a status",
        &[
            ("text", "short"),
            ("ok", "true: green tick, false: red cross, absent: none"),
            ("size", "letters, default 46"),
        ],
    ),
    (
        "badge",
        "numbered step; the next badge at the same place replaces it",
        &[("number", "in the disc"), ("label", "short")],
    ),
    (
        "button",
        "pill button; in a phone, full width at the bottom of the screen",
        &[
            ("text", "short"),
            ("text_color", "colour"),
            ("size", "letters, default 56"),
            (
                "then",
                "what it becomes: a text, or {text, color, after: seconds after it appears}",
            ),
        ],
    ),
    (
        "card",
        "bank card",
        &[
            ("size", "large (780 wide), small (400) or a width"),
            ("brand", "default: the theme's brand"),
            ("number_last4", "default 1234"),
            ("expiry", "default 12/29"),
            ("currency", "top right, e.g. USD"),
            ("label", "bottom left, e.g. CARTE VIRTUELLE"),
        ],
    ),
    (
        "card_back",
        "back of a bank card, for transform3d.back",
        &[
            ("size", "default: the size of the front"),
            ("brand", "default: the theme's brand"),
            ("cvv", "true: hidden as dots, or a text"),
            ("label", "small line at the bottom"),
        ],
    ),
    (
        "stamp",
        "framed rubber stamp; use with the stamp anim",
        &[("text", "\\n allowed"), ("size", "letters, default 92")],
    ),
    (
        "phone",
        "phone with successive screens, 560 × 1140 at scale 1",
        &[
            (
                "screens",
                "[{title, from, until, content: [elements]}]: each screen replaces the one \
                 before at `from`. Content is stacked under the title; buttons go to the bottom",
            ),
            ("brand", "small name at the top right"),
        ],
    ),
    (
        "field",
        "form field; the fields of a screen fill one after the other",
        &[
            ("label", "above the field"),
            ("value", "typed in it"),
            (
                "filled",
                "true, false, or when it fills (same format as at)",
            ),
        ],
    ),
    (
        "option",
        "choice with a radio button; only the last one selected stays so",
        &[
            ("name", "text"),
            ("letter", "in the coloured square"),
            ("selected", "true, or when (same format as at)"),
        ],
    ),
    (
        "list_row",
        "line of a list: an operation, an item",
        &[
            ("title", "text"),
            ("subtitle", "small text under it"),
            ("amount", "on the right"),
            ("amount_color", "colour"),
            ("initial", "letter in a disc on the left"),
            (
                "then",
                "what the amount becomes: a text or {text, color, after}",
            ),
        ],
    ),
    (
        "panel",
        "a value that matters, e.g. a balance",
        &[
            ("title", "small"),
            ("value", "large"),
            ("pill", "{text, color} at the top right"),
            ("dark", "default: true with a pill"),
        ],
    ),
    (
        "success",
        "green box with a tick; give it `at`",
        &[("text", "bold"), ("subtext", "smaller")],
    ),
    (
        "card3d",
        "real 3D bank card with thickness, light and shadow; same settings as card. Turn it \
         with transform3d and the 3D anims. Its back is a card_back, or transform3d.back",
        &[
            ("size", "large (780 wide), small (400) or a width"),
            ("brand", "default: the theme's brand"),
            ("number_last4", "default 1234"),
            ("expiry", "default 12/29"),
            ("currency", "top right, e.g. USD"),
            ("label", "bottom left, e.g. CARTE VIRTUELLE"),
            ("thickness", "pixels, default 14 for a large card"),
            ("edge", "colour of the side"),
        ],
    ),
    (
        "phone3d",
        "real 3D phone; same settings as phone",
        &[
            ("screens", "see phone"),
            ("brand", "small name at the top right"),
            ("thickness", "pixels, default 52"),
            ("edge", "colour of the metal frame"),
        ],
    ),
    (
        "coin",
        "3D metal coin, gold unless given a color; spin it with the orbit or flip anims",
        &[
            ("text", "struck on it, 1 to 4 characters, e.g. €"),
            ("size", "diameter, default 340"),
            ("thickness", "pixels, default a tenth of the size"),
            ("edge", "colour of the side"),
        ],
    ),
    (
        "plane",
        "thin 3D board carrying flat elements: a panel, a screenshot of an interface",
        &[
            ("width", "default 700"),
            ("height", "default 440"),
            ("radius", "corners, default 28"),
            (
                "children",
                "flat elements; their x and y are fractions of the board",
            ),
            ("thickness", "pixels, default 14"),
            ("edge", "colour of the side"),
        ],
    ),
    (
        "extrude_text",
        "thick 3D letters, for a short title",
        &[
            ("text", "\\n starts a new line"),
            ("size", "default 0.12"),
            ("font", "another of Kadra's fonts"),
            (
                "depth",
                "thickness of the letters, default a fifth of the size",
            ),
            ("edge", "colour of the side, default: a darker one"),
        ],
    ),
    (
        "scene3d",
        "several 3D objects (card3d, phone3d, coin, plane, extrude_text, nothing else) seen by \
         the same camera, hiding each other and casting shadows on the same ground. Place them \
         with x, y and transform3d.z. A single object does not need it",
        &[
            (
                "camera",
                "{distance: 2000 (smaller: closer), yaw (positive: from the right), pitch \
                 (positive: from above), x, y: point looked at (0.5), moves: [{type: dolly, to: \
                 distance} | {type: orbit, yaw, pitch: degrees travelled, or speed: degrees per \
                 second forever} | {type: pan, x, y: fractions travelled}, each with at (same \
                 format as elements) and duration (1.5)]}",
            ),
            (
                "ground",
                "{y: 0.75, opacity: 0.45, blur: 26}: where shadows fall; false: none. Best with \
                 a pitch of 10 or more",
            ),
            ("children", "the objects"),
        ],
    ),
];

/// Les faces d'un objet en volume sont dessinées plus finement : il peut s'approcher.
const FACE_DETAIL: f32 = 1.5;

/// Ce que Claude peut mettre dans une scène.
pub fn catalogue() -> Value {
    let list = |settings: &[(&str, &str)]| -> Value {
        settings
            .iter()
            .map(|(name, role)| (name.to_string(), json!(role)))
            .collect::<Map<_, _>>()
            .into()
    };

    let primitives: Map<String, Value> = PRIMITIVES
        .iter()
        .map(|(name, role, settings)| {
            let mut entry = json!({ "role": role });
            entry["settings"] = list(settings);
            (name.to_string(), entry)
        })
        .collect();

    json!({
        "sizes": "2 or less: fraction of the frame width; above: pixels of a frame whose short \
                  side is 1080",
        "scene": list(SCENE),
        "every_element": list(COMMON),
        "anims": list(ANIMS),
        "anim_settings": ANIM_SETTINGS,
        "primitives": primitives,
        "theme": {
            "name": "saves the theme: give just this name next time",
            "brand": "written on cards and phones, default: name",
            "fonts": { "bold": "Poppins", "medium": "Poppins Medium" },
            "colors": "accent, text, on_accent, ink, muted, surface (phone screens), panel, \
                       bad, good, and any other name you want",
            "background": "same as the scene's",
            "card": "{from, to, chip}: colours, #rrggbb or [r, g, b]",
            "radius": "{card_ratio: 0.05, button: \"pill\" or pixels, panel: 24}"
        }
    })
}

/// Éléments qui apparaissent en fondu si rien d'autre n'est demandé.
const SOFT: [&str; 17] = [
    "card3d",
    "phone3d",
    "coin",
    "plane",
    "extrude_text",
    "card_back",
    "chip",
    "badge",
    "button",
    "card",
    "phone",
    "field",
    "option",
    "list_row",
    "panel",
    "success",
    "stamp",
];

impl Scene {
    /// Lit une scène. Le thème peut y être décrit, ou donné après par `with_theme`.
    pub fn read(value: Value) -> Result<Self> {
        Self::with_theme(value, None)
    }

    pub fn with_theme(value: Value, theme: Option<Theme>) -> Result<Self> {
        let Value::Object(mut scene) = value else {
            return Err(Error::invalid("une scène est un objet JSON"));
        };

        let own = scene.remove("theme");
        let theme = match (theme, own) {
            (Some(theme), _) => theme,
            (None, Some(own)) => read_theme(own)?,
            (None, None) => Theme::default(),
        };

        for (short, long) in [("elements", "children"), ("fade", "fade_out")] {
            if let Some(value) = scene.remove(short) {
                scene.entry(long).or_insert(value);
            }
        }
        let known = |key: &str| ["id", "name"].contains(&key) || is_listed(SCENE, key);
        check_keys(&scene, "la scène", known, || names(SCENE))?;

        let number = |key: &str| match scene.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match value.as_f64() {
                Some(number) => Ok(Some(number as f32)),
                None => Err(Error::invalid(format!("{key} est un nombre"))),
            },
        };
        let duration = number("duration")?;
        let fade_out = number("fade_out")?;
        let below = scene.remove("background_to");
        let background = read_background(scene.remove("background"), below, &theme)?;

        for key in ["id", "name", "duration", "fade_out"] {
            scene.remove(key);
        }
        scene.entry("children").or_insert_with(|| json!([]));

        let mut root = Value::Object(scene);
        tidy(&mut root, 0)?;

        let scene = Self {
            duration,
            fade_out: match background {
                Background::Transparent => fade_out.unwrap_or(FADE_OUT),
                _ => fade_out.unwrap_or(0.0),
            },
            background,
            theme,
            root: element(root)?,
        };
        scene.validate()?;

        Ok(scene)
    }
}

pub(crate) fn read_theme(mut value: Value) -> Result<Theme> {
    // Un fond peut n'être qu'une couleur.
    if let Some(background) = value.get_mut("background") {
        if let Some(color) = background.as_str() {
            *background = json!({ "type": "solid", "color": color });
        }
    }

    let theme: Theme = serde_json::from_value(value)
        .map_err(|error| Error::invalid(format!("thème illisible : {error}")))?;
    theme.validate()?;

    Ok(theme)
}

fn element(value: Value) -> Result<Element> {
    serde_json::from_value(value)
        .map_err(|error| Error::invalid(format!("scène illisible : {error}")))
}

fn read_background(value: Option<Value>, to: Option<Value>, theme: &Theme) -> Result<Background> {
    let text = |value: Value| match value {
        Value::String(text) => Ok(text),
        other => Err(Error::invalid(format!("couleur illisible : {other}"))),
    };

    let top = match value {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name),
        Some(other) => {
            return serde_json::from_value(other)
                .map_err(|error| Error::invalid(format!("fond illisible : {error}")))
        }
    };

    match (top.as_deref(), to) {
        (Some("theme"), _) => Ok(theme.background.clone()),
        (Some("transparent") | None, None) => Ok(Background::Transparent),
        (top, Some(bottom)) => Ok(Background::Linear {
            top: top.unwrap_or("#000000").into(),
            bottom: text(bottom)?,
        }),
        (Some(color), None) => Ok(Background::Solid {
            color: color.into(),
        }),
    }
}

/// Ramène les raccourcis à une seule écriture et vérifie les clés.
fn tidy(value: &mut Value, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::invalid("trop d'éléments les uns dans les autres"));
    }

    let Value::Object(fields) = value else {
        return Err(Error::invalid("chaque élément est un objet JSON"));
    };

    if !fields.contains_key("type") && fields.contains_key("children") {
        fields.insert("type".into(), json!("group"));
    }

    let kind = match fields.get("type") {
        Some(Value::String(kind)) => kind.clone(),
        _ => {
            return Err(Error::invalid(format!(
                "un élément n'a pas de type (possibles : {})",
                kinds()
            )))
        }
    };
    let Some((_, _, settings)) = PRIMITIVES.iter().find(|(name, ..)| *name == kind) else {
        return Err(Error::invalid(format!(
            "type d'élément inconnu : {kind} (possibles : {})",
            kinds()
        )));
    };

    for (old, new) in [("start", "at"), ("end", "until")] {
        if let Some(value) = fields.remove(old) {
            fields.entry(new).or_insert(value);
        }
    }

    let known = |key: &str| key == "type" || is_listed(settings, key) || is_listed(COMMON, key);
    check_keys(fields, &kind, known, || {
        format!("{}, {}", names(settings), names(COMMON))
    })?;

    tidy_anims(fields, &kind)?;
    thicken(fields, &kind);

    if let Some(Value::String(text)) = fields.get("then") {
        let text = text.clone();
        fields.insert("then".into(), json!({ "text": text }));
    }
    if let Some(Value::String(text)) = fields.get("pill") {
        let text = text.clone();
        fields.insert("pill".into(), json!({ "text": text }));
    }

    let inside = |list: Option<&mut Value>| match list {
        Some(Value::Array(children)) => children
            .iter_mut()
            .try_for_each(|child| tidy(child, depth + 1)),
        _ => Ok(()),
    };

    if let Some(back) = fields
        .get_mut("transform3d")
        .and_then(|look| look.get_mut("back"))
        .filter(|back| !back.is_null())
    {
        tidy(back, depth + 1)?;
    }

    inside(fields.get_mut("children"))?;
    for face in ["front", "back"] {
        match fields.get_mut(face) {
            Some(Value::Object(board)) if board.contains_key("children") => {
                inside(board.get_mut("children"))?;
            }
            Some(face) if !is_own(face) => tidy(face, depth + 1)?,
            _ => {}
        }
    }
    if let Some(Value::Array(screens)) = fields.get_mut("screens") {
        for screen in screens {
            inside(screen.get_mut("content"))?;
        }
    }

    Ok(())
}

/// Face que Claude ne peut pas écrire lui-même : il n'y a rien à y vérifier.
fn is_own(face: &Value) -> bool {
    matches!(face["type"].as_str(), Some("coin_face" | "board") | None)
}

/// Un objet en volume devient une forme épaisse et ses faces, dessinées à plat.
fn thicken(fields: &mut Map<String, Value>, kind: &str) {
    let mut face = |own: &str, keys: &[&str]| {
        let mut face = Map::new();
        face.insert("type".into(), json!(own));
        face.insert("scale".into(), json!(FACE_DETAIL));
        for key in keys {
            if let Some(value) = fields.remove(*key) {
                face.insert((*key).into(), value);
            }
        }
        if let Some(color) = fields.get("color") {
            face.insert("color".into(), color.clone());
        }
        face
    };

    let (body, front, back) = match kind {
        "card3d" => {
            let keys = [
                "size",
                "brand",
                "number_last4",
                "expiry",
                "currency",
                "label",
            ];
            let front = face("card", &keys);
            let mut back = Map::new();
            for key in ["size", "brand", "color", "scale"] {
                if let Some(value) = front.get(key) {
                    back.insert(key.into(), value.clone());
                }
            }
            back.insert("type".into(), json!("card_back"));
            back.insert("cvv".into(), json!(true));
            ("card", front, Some(back))
        }
        "phone3d" => ("phone", face("phone", &["screens", "brand"]), None),
        "coin" => {
            let mut front = face("coin_face", &["text", "size"]);
            let text = front.get("text").map_or(String::new(), |text| match text {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            });
            front.insert("text".into(), json!(text));
            front.entry("size").or_insert(json!(340.0));
            ("coin", front.clone(), Some(front))
        }
        "plane" => {
            let mut front = face("board", &["width", "height", "radius", "children"]);
            for (key, usual) in [("width", 700.0), ("height", 440.0), ("radius", 28.0)] {
                front.entry(key).or_insert(json!(usual));
            }
            front.entry("children").or_insert(json!([]));
            ("plane", front, None)
        }
        "scene3d" => {
            let ground = match fields.remove("ground") {
                None | Some(Value::Bool(true)) => json!({}),
                Some(Value::Bool(false)) => Value::Null,
                Some(ground) => ground,
            };
            fields.insert("ground".into(), ground);
            fields.entry("children").or_insert(json!([]));
            return;
        }
        _ => return,
    };

    let given = fields
        .get_mut("transform3d")
        .and_then(Value::as_object_mut)
        .and_then(|look| look.remove("back"))
        .filter(|back| !back.is_null());
    let back = given.or(back.map(Value::Object));

    fields.insert("type".into(), json!("solid"));
    fields.insert("body".into(), json!(body));
    fields.insert("front".into(), Value::Object(front));
    if let Some(back) = back {
        fields.insert("back".into(), back);
    }
}

/// `anim` devient une liste d'objets `{type, …}`.
fn tidy_anims(fields: &mut Map<String, Value>, kind: &str) -> Result<()> {
    let speed = fields.remove("speed");
    let shake = fields.remove("shake");
    let given = match fields.remove("anim") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(list)) => list,
        Some(one) => vec![one],
    };

    let mut anims = Vec::new();
    for anim in given {
        match anim {
            Value::String(name) => anims.push((name, Map::new())),
            Value::Object(mut settings) => match settings.remove("type") {
                Some(Value::String(name)) => anims.push((name, settings)),
                Some(_) => return Err(Error::invalid("une animation a un nom")),
                None => {
                    for (name, settings) in settings {
                        match settings {
                            Value::Object(settings) => anims.push((name, settings)),
                            Value::Null | Value::Bool(true) => anims.push((name, Map::new())),
                            _ => {
                                return Err(Error::invalid(format!(
                                    "les réglages de l'animation {name} sont un objet"
                                )))
                            }
                        }
                    }
                }
            },
            _ => return Err(Error::invalid("une animation a un nom")),
        }
    }

    match shake {
        Some(Value::Object(settings)) => anims.push(("shake".into(), settings)),
        Some(Value::Bool(true)) => anims.push(("shake".into(), Map::new())),
        Some(Value::Null | Value::Bool(false)) | None => {}
        Some(at) => anims.push((
            "shake".into(),
            [("at".to_owned(), at)].into_iter().collect(),
        )),
    }

    // Un mouvement sans fin ne fait pas entrer l'élément.
    const ENDLESS: [&str; 7] = [
        "shake",
        "float",
        "pulse",
        "tilt",
        "orbit",
        "flip",
        "follow_pointer",
    ];
    let late = fields.contains_key("at") || fields.contains_key("delay");
    let still = anims
        .iter()
        .all(|(name, _)| ENDLESS.contains(&name.as_str()))
        && !fields.contains_key("enter");
    if late && still && SOFT.contains(&kind) {
        let speed = [("speed".to_owned(), json!(4.5))].into_iter().collect();
        anims.push(("fade_in".into(), speed));
    }

    let list = anims
        .into_iter()
        .map(|(name, mut settings)| {
            if !is_listed(ANIMS, &name) && name != "type_fill" {
                return Err(Error::invalid(format!(
                    "animation inconnue : {name} (possibles : {})",
                    names(ANIMS)
                )));
            }

            if let Some(speed) = &speed {
                settings.entry("speed").or_insert_with(|| speed.clone());
            }
            settings.insert("type".into(), json!(name));

            let anim = Value::Object(settings);
            serde_json::from_value::<Anim>(anim.clone()).map_err(|error| {
                Error::invalid(format!("réglage de l'animation {name} illisible : {error}"))
            })?;
            Ok(anim)
        })
        .collect::<Result<Vec<_>>>()?;

    fields.insert("anim".into(), Value::Array(list));
    Ok(())
}

fn is_listed(list: &[(&str, &str)], key: &str) -> bool {
    list.iter().any(|(name, _)| *name == key)
}

fn names(list: &[(&str, &str)]) -> String {
    let names: Vec<&str> = list.iter().map(|(name, _)| *name).collect();
    names.join(", ")
}

fn kinds() -> String {
    let names: Vec<&str> = PRIMITIVES.iter().map(|(name, ..)| *name).collect();
    names.join(", ")
}

fn check_keys(
    fields: &Map<String, Value>,
    owner: &str,
    known: impl Fn(&str) -> bool,
    possible: impl Fn() -> String,
) -> Result<()> {
    match fields.keys().find(|key| !known(key)) {
        Some(key) => Err(Error::invalid(format!(
            "réglage inconnu pour {owner} : {key} (possibles : {})",
            possible()
        ))),
        None => Ok(()),
    }
}
