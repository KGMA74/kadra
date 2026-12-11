//! Projet allégé pour Claude : un long montage sous-titré doit tenir dans sa réponse.
//!
//! Les champs d'un clip égaux à leur valeur par défaut sont omis, les chemins du cache
//! retirés, et les nombres arrondis à la milliseconde.

use kadra_core::model::{Effects, Framing, Project, Transform};
use serde_json::{json, Map, Value};

/// Ce que vaut un champ de clip absent. Repris dans la description de `get_project`.
fn clip_defaults() -> Map<String, Value> {
    let defaults = json!({
        "media_id": null,
        "volume_db": 0.0,
        "fade_in": 0.0,
        "fade_out": 0.0,
        "speed": 1.0,
        "framing": Framing::default(),
        "transform": Transform::default(),
        "keyframes": [],
        "effects": Effects::default(),
        "transition": null,
        "text": null,
    });

    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

pub fn project(project: &Project) -> Value {
    let mut value = json!(project);
    let defaults = clip_defaults();

    let clips = value["tracks"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(|track| track["clips"].as_array_mut())
        .flatten();

    for clip in clips.filter_map(Value::as_object_mut) {
        clip.retain(|key, field| defaults.get(key) != Some(field));
    }

    let media = value["media"].as_array_mut().into_iter().flatten();

    for item in media.filter_map(Value::as_object_mut) {
        item.remove("proxy_path");
        item.remove("thumbnail_path");
    }

    round(&mut value);
    value
}

/// Arrondit à 0,001 : assez pour une image à 120 i/s, et bien plus court.
fn round(value: &mut Value) {
    match value {
        Value::Number(number) if number.is_f64() => {
            if let Some(x) = number.as_f64() {
                let rounded = (x * 1000.0).round() / 1000.0;
                *value = json!(rounded);
            }
        }

        Value::Array(items) => items.iter_mut().for_each(round),
        Value::Object(fields) => fields.values_mut().for_each(round),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kadra_core::model::{Clip, TextStyle};

    #[test]
    fn defaults_are_left_out_and_times_rounded() {
        let mut project = Project::new("Essai");
        let style = TextStyle {
            content: "Bonjour".into(),
            ..TextStyle::default()
        };
        project.tracks[0]
            .clips
            .push(Clip::text(0.229_999_999, 1.0, style));

        let value = super::project(&project);
        let clip = &value["tracks"][0]["clips"][0];

        assert_eq!(clip["start"], json!(0.23));
        assert_eq!(clip["text"]["content"], json!("Bonjour"));
        assert!(clip.get("framing").is_none());
        assert!(clip.get("effects").is_none());
        assert!(clip.get("media_id").is_none());
        assert!(clip.get("speed").is_none());
    }

    #[test]
    fn changed_fields_are_kept() {
        let mut project = Project::new("Essai");
        let mut clip = Clip::text(0.0, 1.0, TextStyle::default());
        clip.fade_in = 0.5;
        project.tracks[0].clips.push(clip);

        let value = super::project(&project);
        assert_eq!(value["tracks"][0]["clips"][0]["fade_in"], json!(0.5));
    }
}
