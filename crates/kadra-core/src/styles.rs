//! Modèles de style de texte prêts à l'emploi.

use crate::{fonts, intent::TextPatch, model::Animation, Error, Result};

/// Modèle des sous-titres automatiques.
pub const CAPTIONS: &str = "karaoke";

pub const NAMES: [&str; 10] = [
    "classic",
    "karaoke",
    "one_word",
    "bold",
    "boxed",
    "subtle",
    "headline",
    "comic",
    "marker",
    "typewriter",
];

/// Réglages d'un modèle : tout sauf le contenu et la position.
pub fn preset(name: &str) -> Result<TextPatch> {
    let style = |size, color: &str, background: &str, outline, animation| TextPatch {
        size: Some(size),
        color: Some(color.into()),
        background: Some(background.into()),
        outline: Some(outline),
        outline_color: Some("#000000".into()),
        animation: Some(animation),
        highlight_color: Some("#FFD400".into()),
        font: Some(fonts::DEFAULT.into()),
        shadow: Some(0.0),
        ..TextPatch::default()
    };

    let written_in = |font: &str, shadow: f64, patch: TextPatch| TextPatch {
        font: Some(font.into()),
        shadow: Some(shadow),
        ..patch
    };

    Ok(match name {
        "headline" => written_in(
            "Bebas Neue",
            8.0,
            style(150.0, "#FFFFFF", "", 6.0, Animation::Pop),
        ),
        "comic" => written_in(
            "Luckiest Guy",
            7.0,
            style(110.0, "#FFD400", "", 9.0, Animation::Pop),
        ),
        "marker" => written_in(
            "Permanent Marker",
            5.0,
            style(92.0, "#FFFFFF", "", 4.0, Animation::Slide),
        ),
        "typewriter" => written_in(
            "Special Elite",
            0.0,
            style(64.0, "#222222", "#F4EFE4", 0.0, Animation::Reveal),
        ),
        "classic" => style(84.0, "#FFFFFF", "", 6.0, Animation::None),
        "karaoke" => style(88.0, "#FFFFFF", "", 8.0, Animation::Highlight),
        "one_word" => style(130.0, "#FFFFFF", "", 10.0, Animation::Word),
        "bold" => style(110.0, "#FFD400", "", 10.0, Animation::Pop),
        "boxed" => style(72.0, "#111111", "#FFFFFF", 0.0, Animation::Pop),
        "subtle" => style(64.0, "#FFFFFF", "#000000AA", 0.0, Animation::Reveal),
        _ => {
            return Err(Error::invalid(format!(
                "modèle de style inconnu : {name} (possibles : {})",
                NAMES.join(", ")
            )))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TextStyle;

    #[test]
    fn every_preset_is_valid_and_keeps_content_and_position() {
        let base = TextStyle {
            content: "Salut".into(),
            y: 0.3,
            ..TextStyle::default()
        };

        for name in NAMES {
            let patch = TextPatch {
                preset: Some(name.into()),
                size: Some(50.0),
                ..TextPatch::default()
            };

            let style = patch.apply(base.clone()).unwrap();
            style.validate().unwrap();
            assert_eq!((style.content.as_str(), style.y), ("Salut", 0.3));
            // Un réglage explicite l'emporte sur le modèle.
            assert_eq!(style.size, 50.0);
        }

        assert!(preset("inconnu").is_err());
    }
}
