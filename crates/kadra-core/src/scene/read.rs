//! Lecture d'une scène écrite en JSON par Claude : raccourcis acceptés, clés vérifiées.
//!
//! Une clé inconnue est refusée avec la liste de celles qui existent : ignorée, elle
//! donnerait une image fausse sans explication.

use serde_json::{json, Map, Value};

use super::{
    catalogue::{ANIMS, COMMON, PRIMITIVES, SCENE, SOLIDS},
    presets::{self, PRESETS},
    Anim, Background, Element, Files, Scene, Theme, FADE_OUT, MAX_DEPTH,
};
use crate::{Error, Result};

/// Les faces d'un objet en volume sont dessinées plus finement : il peut s'approcher.
const FACE_DETAIL: f32 = 1.5;

/// Éléments qui apparaissent en fondu si rien d'autre n'est demandé.
const SOFT: [&str; 13] = [
    "image",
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
        let motion_blur = match scene.remove("motion_blur") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(on)) => on,
            Some(_) => return Err(Error::invalid("motion_blur vaut true ou false")),
        };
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
            motion_blur,
            background,
            theme,
            root: element(root)?,
            files: Files::default(),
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

    // Un gabarit devient un groupe d'éléments simples, lu ensuite comme les autres.
    if let Some((_, _, settings)) = PRESETS.iter().find(|(name, ..)| *name == kind) {
        let known = |key: &str| key == "type" || is_listed(settings, key) || is_listed(COMMON, key);
        check_keys(fields, &kind, known, || {
            format!("{}, {}", names(settings), names(COMMON))
        })?;
        presets::unfold(&kind, fields)?;
        return tidy(value, depth);
    }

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

    let solid = SOLIDS.contains(&kind.as_str());
    let known = |key: &str| {
        key == "type"
            || is_listed(settings, key)
            || is_listed(COMMON, key)
            || (solid && key == "position")
    };
    check_keys(fields, &kind, known, || {
        format!("{}, {}", names(settings), names(COMMON))
    })?;

    if let Some(position) = fields.remove("position") {
        if let Value::Object(look) = fields.entry("transform3d").or_insert_with(|| json!({})) {
            look.entry("position").or_insert(position);
        }
    }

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
                "logo",
            ];
            let front = face("card", &keys);
            let mut back = Map::new();
            for key in ["size", "brand", "logo", "color", "scale"] {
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
            let mut front = face("coin_face", &["text", "size", "logo"]);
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
        "box" | "sphere" | "cylinder" | "cone" | "torus" | "lathe" | "sweep" | "extrude"
        | "mesh" => {
            shape(fields, kind);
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

/// Une forme libre range ses réglages à part de ceux de l'élément.
fn shape(fields: &mut Map<String, Value>, kind: &str) {
    let settings = PRIMITIVES
        .iter()
        .find(|(name, ..)| *name == kind)
        .map_or(&[][..], |(_, _, settings)| settings);

    let mut form: Map<String, Value> = settings
        .iter()
        .filter(|(key, _)| !["finish", "edge"].contains(key))
        .filter_map(|(key, _)| Some(((*key).to_owned(), fields.remove(*key)?)))
        .collect();
    form.insert("kind".into(), json!(kind));

    // Triangles donnés un par un.
    if let Some(Value::Array(indices)) = form.get_mut("indices") {
        *indices = std::mem::take(indices)
            .into_iter()
            .flat_map(|index| match index {
                Value::Array(triangle) => triangle,
                index => vec![index],
            })
            .collect();
    }

    fields.insert("type".into(), json!("form"));
    fields.insert("form".into(), Value::Object(form));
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
    const ENDLESS: [&str; 8] = [
        "shake",
        "float",
        "pulse",
        "tilt",
        "orbit",
        "flip",
        "follow_pointer",
        "follow_path",
    ];
    let late = fields.contains_key("at") || fields.contains_key("delay");
    let still = anims
        .iter()
        .all(|(name, _)| ENDLESS.contains(&name.as_str()))
        && !fields.contains_key("enter");
    if late && still && (SOFT.contains(&kind) || SOLIDS.contains(&kind)) {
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
    let names: Vec<&str> = PRIMITIVES
        .iter()
        .chain(PRESETS)
        .map(|(name, ..)| *name)
        .collect();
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
