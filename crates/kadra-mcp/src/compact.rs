//! Projet allégé pour Claude : un long montage sous-titré doit tenir dans sa réponse.
//!
//! Les champs d'un clip égaux à leur valeur par défaut sont omis, les chemins du cache
//! retirés, et les nombres arrondis à la milliseconde.

use kadra_core::model::{Clip, Effects, Framing, Project, TextStyle, Transform};
use serde_json::{json, Map, Value};
use uuid::Uuid;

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

/// Partie du projet demandée.
#[derive(Debug, Default)]
pub struct View {
    /// Sans les clips.
    pub summary: bool,

    /// Vide : toutes les pistes.
    pub tracks: Vec<Uuid>,
    pub from: f64,

    /// 0 : jusqu'à la fin.
    pub to: f64,
}

impl View {
    fn shows(&self, clip: &Clip) -> bool {
        clip.end() > self.from && (self.to <= 0.0 || clip.start < self.to)
    }
}

pub fn project(project: &Project, view: &View) -> Value {
    let mut project = project.clone();
    if !view.tracks.is_empty() {
        project.tracks.retain(|t| view.tracks.contains(&t.id));
    }

    if view.summary {
        return summary(&project);
    }

    let totals: Vec<usize> = project.tracks.iter().map(|t| t.clips.len()).collect();
    for track in &mut project.tracks {
        track.clips.retain(|c| view.shows(c));
    }

    let mut value = json!(project);
    let defaults = clip_defaults();

    for (index, total) in totals.into_iter().enumerate() {
        let track = &mut value["tracks"][index];
        if track["clips"].as_array().map(Vec::len) != Some(total) {
            track["clips_total"] = json!(total);
        }

        share_text_style(track);
    }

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

/// Pistes sans leurs clips, médias et repères : de quoi trouver les identifiants.
fn summary(project: &Project) -> Value {
    let tracks: Vec<Value> = project
        .tracks
        .iter()
        .map(|track| {
            json!({
                "id": track.id,
                "kind": track.kind,
                "role": track.role,
                "name": track.name,
                "muted": track.muted,
                "locked": track.locked,
                "duck_db": track.duck_db,
                "clips": track.clips.len(),
                "start": track.clips.first().map_or(0.0, |c| c.start),
                "end": track.end(),
            })
        })
        .collect();

    let media: Vec<Value> = project
        .media
        .iter()
        .map(|item| {
            json!({
                "id": item.id,
                "path": item.path,
                "duration": item.duration,
                "fps": item.fps,
                "has_video": item.has_video(),
                "has_audio": item.has_audio,
                "clips": project.uses_of(item.id),
            })
        })
        .collect();

    let mut value = json!({
        "name": project.name,
        "fps": project.fps,
        "width": project.width,
        "height": project.height,
        "tracks": tracks,
        "media": media,
        "markers": project.markers,
    });

    round(&mut value);
    value
}

/// Sort des textes ce qui se répète : cinquante sous-titres ont la même allure. Les valeurs
/// par défaut disparaissent, celles que tous partagent passent à la piste.
fn share_text_style(track: &mut Value) {
    let defaults = json!(TextStyle::default());
    let mut styles: Vec<&mut Map<String, Value>> = track["clips"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(|clip| clip["text"].as_object_mut())
        .collect();

    for style in &mut styles {
        // Calé par Kadra, et rien ne permet de le régler.
        style.remove("word_times");
    }

    let mut shared = Map::new();
    if let Some((first, others)) = styles.split_first() {
        for (key, value) in first.iter().filter(|(key, _)| *key != "content") {
            if !others.is_empty() && others.iter().all(|style| style.get(key) == Some(value)) {
                shared.insert(key.clone(), value.clone());
            }
        }
    }

    for style in &mut styles {
        style.retain(|key, value| {
            key == "content"
                || !(shared.contains_key(key) || defaults.get(key.as_str()) == Some(value))
        });
    }

    shared.retain(|key, value| defaults.get(key.as_str()) != Some(value));
    if !shared.is_empty() {
        track["text_style"] = Value::Object(shared);
    }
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

        let value = super::project(&project, &View::default());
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

        let value = super::project(&project, &View::default());
        assert_eq!(value["tracks"][0]["clips"][0]["fade_in"], json!(0.5));
    }

    #[test]
    fn captions_share_their_look_and_can_be_filtered() {
        let mut project = Project::new("Essai");
        for i in 0..50 {
            let style = TextStyle {
                content: format!("mot {i}"),
                size: 99.0,
                y: if i == 3 { 0.2 } else { 0.5 },
                word_times: vec![0.0, 0.4],
                ..TextStyle::default()
            };
            project.tracks[0]
                .clips
                .push(Clip::text(f64::from(i), 1.0, style));
        }

        let all = super::project(&project, &View::default());
        let track = &all["tracks"][0];
        assert_eq!(track["text_style"], json!({"size": 99.0}));
        assert_eq!(
            track["clips"][3]["text"],
            json!({"content": "mot 3", "y": 0.2})
        );

        let part = View {
            tracks: vec![project.tracks[0].id],
            from: 10.5,
            to: 12.0,
            ..View::default()
        };
        let part = super::project(&project, &part);
        assert_eq!(part["tracks"].as_array().unwrap().len(), 1);
        assert_eq!(part["tracks"][0]["clips"].as_array().unwrap().len(), 2);
        assert_eq!(part["tracks"][0]["clips_total"], json!(50));

        let summary = View {
            summary: true,
            ..View::default()
        };
        let short = super::project(&project, &summary);
        assert_eq!(short["tracks"][0]["clips"], json!(50));
        assert!(short.to_string().len() * 4 < all.to_string().len());
    }
}
