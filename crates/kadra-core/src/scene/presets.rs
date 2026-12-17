//! Gabarits : des éléments tout faits (titre, bandeau, chiffre clé…) qui se déplient en
//! éléments simples avant la lecture de la scène. Leurs tailles, places et mouvements suivent
//! les skills : trois tailles de texte, rien sous 42 px ni dans le bas de l'image, une seule
//! entrée par élément, des voisins qui entrent l'un après l'autre.

use serde_json::{json, Map, Value};

use super::catalogue::Primitive;
use crate::{Error, Result};

/// Les trois tailles du skill typo-color, en pixels d'une image de 1080 de petit côté.
const TITLE: f64 = 120.0;
const SUBTITLE: f64 = 60.0;
const LABEL: f64 = 48.0;

/// Lettres par ligne, pour rester à gauche de la marge droite (0,88 de la largeur) une fois
/// centré en 9:16 : environ 0,55 em par lettre.
const TITLE_LINE: usize = 12;
const TEXT_LINE: usize = 24;

const MAX_ITEMS: usize = 6;

/// Réglages propres à chaque gabarit : ce qu'il montre. Les autres sont ceux de tout élément.
pub(super) const PRESETS: &[Primitive] = &[
    (
        "title_reveal",
        "title rising into place over an accent bar, subtitle after it",
        &[("title", "short, 3 to 6 words"), ("subtitle", "optional")],
    ),
    (
        "lower_third",
        "name and role at the bottom left, for whoever speaks",
        &[("name", "text"), ("role", "optional")],
    ),
    (
        "stat_counter",
        "a key figure counting up, with its label",
        &[
            ("value", "number reached"),
            ("from", "number, default 0"),
            ("label", "what it counts"),
            ("prefix", "e.g. $"),
            ("suffix", "e.g. \" %\""),
            ("decimals", "0 to 6"),
        ],
    ),
    (
        "list_build",
        "items appearing one after the other",
        &[
            ("title", "optional"),
            (
                "items",
                "2 to 6 short texts, or {text, at} to bring one on a word",
            ),
            ("step", "seconds between two items, default 0.3"),
        ],
    ),
    (
        "quote_card",
        "a quote and who said it",
        &[("quote", "under 140 characters"), ("author", "optional")],
    ),
    (
        "compare",
        "two sides one above the other: before / after, them / us",
        &[
            ("left", "{title, items} or a title: shown first"),
            ("right", "same: shown second, in the accent colour"),
            ("vs", "word between them, default \"vs\""),
        ],
    ),
    (
        "cta_end",
        "closing call to action: a line, a button, a handle",
        &[
            ("text", "e.g. Follow for part 2"),
            ("button", "optional, a word or two"),
            ("handle", "optional, e.g. @kadra"),
        ],
    ),
];

pub(super) fn is_preset(kind: &str) -> bool {
    PRESETS.iter().any(|(name, ..)| *name == kind)
}

/// Remplace le gabarit par le groupe qu'il décrit. Les réglages de tout élément (`at`,
/// `until`, `x`, `y`, `scale`…) restent sur le groupe ; `color` teinte ce qui porte l'accent.
pub(super) fn unfold(kind: &str, fields: &mut Map<String, Value>) -> Result<()> {
    let accent = fields.remove("color").unwrap_or_else(|| json!("accent"));
    let mut take = |key: &str| fields.remove(key);

    let group = match kind {
        "title_reveal" => title_reveal(&mut take, &accent)?,
        "lower_third" => lower_third(&mut take, &accent)?,
        "stat_counter" => stat_counter(&mut take, &accent)?,
        "list_build" => list_build(&mut take)?,
        "quote_card" => quote_card(&mut take, &accent)?,
        "compare" => compare(&mut take, &accent)?,
        "cta_end" => cta_end(&mut take)?,
        _ => return Err(Error::invalid(format!("gabarit inconnu : {kind}"))),
    };

    // Ce que l'auteur a mis sur le gabarit l'emporte sur le groupe.
    if let Value::Object(group) = group {
        for (key, value) in group {
            fields.entry(key).or_insert(value);
        }
    }
    fields.insert("type".into(), json!("group"));
    Ok(())
}

/// Déplie tous les gabarits d'une scène, sans rien vérifier d'autre : pour juger la scène
/// telle qu'elle sera dessinée.
pub fn unfolded(scene: &Value) -> Value {
    let mut scene = scene.clone();
    unfold_all(&mut scene);
    scene
}

fn unfold_all(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            let kind = fields
                .get("type")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if let Some(kind) = kind.filter(|k| is_preset(k)) {
                // Un gabarit mal écrit reste tel quel : la lecture de la scène le refusera.
                let _ = unfold(&kind, fields);
            }
            fields.values_mut().for_each(unfold_all);
        }
        Value::Array(items) => items.iter_mut().for_each(unfold_all),
        _ => {}
    }
}

type Take<'a> = dyn FnMut(&str) -> Option<Value> + 'a;

fn text_of(take: &mut Take, key: &str, kind: &str) -> Result<String> {
    match take(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text),
        Some(Value::Number(number)) => Ok(number.to_string()),
        _ => Err(Error::invalid(format!("{kind} : il manque {key}"))),
    }
}

fn optional(take: &mut Take, key: &str) -> Option<String> {
    match take(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text),
        _ => None,
    }
}

/// `anim` nul : le texte entre avec ce qui le contient.
fn text(text: &str, size: f64, anim: Value) -> Value {
    let mut text = json!({ "type": "text", "text": text, "size": size });
    if !anim.is_null() {
        text["anim"] = anim;
    }
    text
}

/// Le même texte, en graisse moyenne : le second niveau.
fn quiet(line: &str, size: f64, anim: Value) -> Value {
    let mut line = text(line, size, anim);
    line["bold"] = json!(false);
    line
}

fn rise() -> Value {
    json!({ "type": "slide_in", "from": "down", "distance": 60 })
}

fn title_reveal(take: &mut Take, accent: &Value) -> Result<Value> {
    let title = text_of(take, "title", "title_reveal")?;
    let mut children = vec![
        text(&wrap(&title, TITLE_LINE), TITLE, rise()),
        json!({ "type": "rect", "width": 160, "height": 10, "radius": 5, "color": accent,
                "anim": "draw_line" }),
    ];
    if let Some(subtitle) = optional(take, "subtitle") {
        children.push(quiet(
            &wrap(&subtitle, TEXT_LINE),
            SUBTITLE,
            json!("fade_in"),
        ));
    }

    Ok(json!({ "layout": "stack", "gap": 28, "children": children }))
}

fn lower_third(take: &mut Take, accent: &Value) -> Result<Value> {
    let name = text_of(take, "name", "lower_third")?;
    let slide = json!({ "type": "slide_in", "from": "left", "distance": 40 });
    let mut children = vec![
        json!({ "type": "rect", "width": 10, "height": 120, "radius": 5, "color": accent,
                "x": 0.07, "y": 0.73, "anim": "draw_line" }),
        json!({ "type": "text", "text": name, "size": 64, "align": "left", "x": 0.09,
                "y": 0.705, "anim": slide }),
    ];
    if let Some(role) = optional(take, "role") {
        children.push(
            json!({ "type": "text", "text": role, "size": LABEL, "bold": false,
            "align": "left", "x": 0.09, "y": 0.755, "delay": 0.1, "anim": "fade_in" }),
        );
    }

    Ok(json!({ "children": children }))
}

fn stat_counter(take: &mut Take, accent: &Value) -> Result<Value> {
    let Some(value) = take("value").and_then(|v| v.as_f64()) else {
        return Err(Error::invalid("stat_counter : value est un nombre"));
    };
    let mut counter = json!({ "type": "counter", "from": take("from").unwrap_or(json!(0)),
        "to": value, "size": 180, "color": accent, "anim": "pop" });
    for key in ["prefix", "suffix", "decimals"] {
        if let Some(setting) = take(key) {
            counter[key] = setting;
        }
    }

    let mut children = vec![counter];
    if let Some(label) = optional(take, "label") {
        children.push(quiet(&wrap(&label, TEXT_LINE), SUBTITLE, json!("fade_in")));
    }
    Ok(json!({ "layout": "stack", "gap": 20, "children": children }))
}

fn list_build(take: &mut Take) -> Result<Value> {
    let items = match take("items") {
        Some(Value::Array(items)) if (1..=MAX_ITEMS).contains(&items.len()) => items,
        _ => return Err(Error::invalid("list_build : items, de 1 à 6 textes")),
    };
    let step = take("step").and_then(|v| v.as_f64()).unwrap_or(0.3);

    let mut children = Vec::new();
    if let Some(title) = optional(take, "title") {
        children.push(text(&wrap(&title, TITLE_LINE), 90.0, json!("fade_in")));
    }

    let slide = json!({ "type": "slide_in", "from": "left", "distance": 40 });
    for item in items {
        let mut row = match item {
            Value::String(line) => text(&wrap(&line, TEXT_LINE), SUBTITLE, slide.clone()),
            Value::Object(mut item) => {
                let line = item
                    .remove("text")
                    .and_then(|t| t.as_str().map(str::to_owned));
                let Some(line) = line else {
                    return Err(Error::invalid("list_build : chaque item a un text"));
                };
                let mut row = text(&wrap(&line, TEXT_LINE), SUBTITLE, slide.clone());
                if let Some(at) = item.remove("at") {
                    row["at"] = at;
                }
                row
            }
            _ => return Err(Error::invalid("list_build : un item est un texte")),
        };
        row["bold"] = json!(false);
        children.push(row);
    }

    Ok(json!({ "layout": "stack", "gap": 30, "stagger": step, "children": children }))
}

fn quote_card(take: &mut Take, accent: &Value) -> Result<Value> {
    let quote = text_of(take, "quote", "quote_card")?;
    let mut children = vec![
        json!({ "type": "text", "text": "“", "size": 140, "color": accent, "anim": "fade_in" }),
        text(&wrap(&quote, 22), 64.0, rise()),
    ];
    if let Some(author) = optional(take, "author") {
        children.push(quiet(&format!("— {author}"), LABEL, json!("fade_in")));
    }

    Ok(json!({ "layout": "stack", "gap": 26, "stagger": 0.2, "children": children }))
}

fn compare(take: &mut Take, accent: &Value) -> Result<Value> {
    let side = |value: Option<Value>, name: &str, color: Option<&Value>, from: &str| {
        let (title, items) = match value {
            Some(Value::String(title)) => (title, Vec::new()),
            Some(Value::Object(mut side)) => {
                let title = side
                    .remove("title")
                    .and_then(|t| t.as_str().map(str::to_owned));
                let items = match side.remove("items") {
                    Some(Value::Array(items)) => items,
                    _ => Vec::new(),
                };
                (title.unwrap_or_default(), items)
            }
            _ => return Err(Error::invalid(format!("compare : il manque {name}"))),
        };

        let mut heading = text(&wrap(&title, 18), 72.0, Value::Null);
        if let Some(color) = color {
            heading["color"] = color.clone();
        }

        let mut children = vec![heading];
        for item in items.iter().take(MAX_ITEMS).filter_map(Value::as_str) {
            let line = quiet(&wrap(item, TEXT_LINE), LABEL + 4.0, Value::Null);
            children.push(line);
        }

        let slide = json!({ "type": "slide_in", "from": from, "distance": 60 });
        Ok(json!({ "layout": "stack", "gap": 14, "children": children, "anim": slide }))
    };

    let left = side(take("left"), "left", None, "left")?;
    let right = side(take("right"), "right", Some(accent), "right")?;
    let vs = optional(take, "vs").unwrap_or_else(|| "vs".into());
    let middle = json!({ "type": "text", "text": vs, "size": LABEL, "color": accent,
                         "anim": "fade_in" });

    Ok(json!({ "layout": "stack", "gap": 40, "stagger": 0.25,
               "children": [left, middle, right] }))
}

fn cta_end(take: &mut Take) -> Result<Value> {
    let line = text_of(take, "text", "cta_end")?;
    let mut children = vec![text(&wrap(&line, 14), 100.0, rise())];
    if let Some(button) = optional(take, "button") {
        children.push(json!({ "type": "button", "text": button, "size": 56, "anim": "pop" }));
    }
    if let Some(handle) = optional(take, "handle") {
        children.push(quiet(&handle, 52.0, json!("fade_in")));
    }

    Ok(json!({ "layout": "stack", "gap": 40, "stagger": 0.15, "children": children }))
}

/// Coupe un texte en lignes d'environ `width` lettres, entre les mots. Les retours à la ligne
/// déjà là sont gardés.
fn wrap(text: &str, width: usize) -> String {
    text.lines()
        .map(|paragraph| {
            let mut lines: Vec<String> = Vec::new();
            for word in paragraph.split_whitespace() {
                match lines.last_mut() {
                    Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                        line.push(' ');
                        line.push_str(word);
                    }
                    _ => lines.push(word.to_owned()),
                }
            }
            lines.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
