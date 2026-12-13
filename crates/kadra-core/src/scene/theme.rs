//! Thème d'une scène : polices, couleurs nommées, fond. Changer de marque, c'est changer de
//! thème.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::parse_color;
use crate::{fonts, Error, Result};

const MAX_COLORS: usize = 40;

/// Couleurs que le moteur emploie de lui-même. Un thème peut en nommer d'autres.
const COLORS: [(&str, &str); 9] = [
    ("accent", "#FFB454"),
    ("text", "#FFFFFF"),
    ("on_accent", "#14161F"),
    ("ink", "#171A26"),
    ("muted", "#7A8096"),
    ("surface", "#F5F6FA"),
    ("panel", "#FFFFFF"),
    ("bad", "#E84040"),
    ("good", "#1CBE6E"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Theme {
    pub name: String,

    /// Nom écrit sur les cartes et dans les téléphones. Absent : `name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    pub fonts: ThemeFonts,
    pub colors: BTreeMap<String, String>,
    pub background: Background,
    pub card: CardLook,
    pub radius: Radius,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ThemeFonts {
    pub bold: String,
    pub medium: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CardLook {
    /// Dégradé, du coin haut gauche au coin bas droit.
    pub from: Paint,
    pub to: Paint,
    pub chip: Paint,
}

/// `button` : rayon en pixels, ou `"pill"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Radius {
    /// En fraction de la largeur de la carte.
    pub card_ratio: f32,
    pub button: ButtonRadius,
    pub panel: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ButtonRadius {
    Pixels(f32),
    Pill(String),
}

/// Couleur `[r, g, b]`, ou texte : `#rrggbb` ou nom du thème.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Paint {
    Rgb([u8; 3]),
    Text(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Background {
    /// Transparent : la scène se pose sur ce qu'il y a dessous.
    #[default]
    Transparent,

    Solid {
        color: String,
    },

    /// De haut en bas.
    Linear {
        top: String,
        bottom: String,
    },

    /// Dégradé de haut en bas, éclairé au centre et assombri dans les coins.
    Radial {
        center: String,
        top: String,
        bottom: String,
        corner: String,
    },
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: String::new(),
            brand: None,
            fonts: ThemeFonts::default(),
            colors: BTreeMap::new(),
            background: Background::Radial {
                center: "#2A2E42".into(),
                top: "#1C1F2E".into(),
                bottom: "#12141E".into(),
                corner: "#0C0D14".into(),
            },
            card: CardLook::default(),
            radius: Radius::default(),
        }
    }
}

impl Default for ThemeFonts {
    fn default() -> Self {
        Self {
            bold: "Poppins".into(),
            medium: "Poppins Medium".into(),
        }
    }
}

impl Default for CardLook {
    fn default() -> Self {
        Self {
            from: Paint::Rgb([32, 36, 54]),
            to: Paint::Rgb([84, 92, 130]),
            chip: Paint::Rgb([222, 184, 96]),
        }
    }
}

impl Default for Radius {
    fn default() -> Self {
        Self {
            card_ratio: 0.05,
            button: ButtonRadius::Pill("pill".into()),
            panel: 24.0,
        }
    }
}

impl Theme {
    pub fn validate(&self) -> Result<()> {
        fonts::check_scene(&self.fonts.bold)?;
        fonts::check_scene(&self.fonts.medium)?;

        if self.colors.len() > MAX_COLORS {
            return Err(Error::invalid(format!(
                "{MAX_COLORS} couleurs au plus dans un thème"
            )));
        }

        for color in self.colors.values() {
            parse_color(color)?;
        }

        for paint in [&self.card.from, &self.card.to, &self.card.chip] {
            self.paint(paint)?;
        }

        let sizes = [self.radius.card_ratio, self.radius.panel];
        if sizes.iter().any(|s| !s.is_finite() || *s < 0.0) {
            return Err(Error::invalid("un arrondi du thème est impossible"));
        }

        self.background.validate(self)
    }

    /// Couleur nommée du thème, ou `#rrggbb`.
    pub fn color(&self, text: &str) -> Result<[u8; 4]> {
        if let Some(color) = self.colors.get(text) {
            return parse_color(color);
        }

        match COLORS.iter().find(|(name, _)| *name == text) {
            Some((_, color)) => parse_color(color),
            None => parse_color(text).map_err(|error| {
                if text.starts_with('#') {
                    return error;
                }

                let mut names: Vec<&str> = COLORS.iter().map(|(name, _)| *name).collect();
                names.extend(self.colors.keys().map(String::as_str));
                names.sort_unstable();
                names.dedup();

                Error::invalid(format!(
                    "couleur inconnue : {text} (attendu : #rrggbb, ou {})",
                    names.join(", ")
                ))
            }),
        }
    }

    pub fn paint(&self, paint: &Paint) -> Result<[u8; 4]> {
        match paint {
            Paint::Rgb([r, g, b]) => Ok([*r, *g, *b, 255]),
            Paint::Text(text) => self.color(text),
        }
    }

    /// Nom à écrire, vide si le thème n'en a pas.
    pub fn brand(&self) -> &str {
        self.brand.as_deref().unwrap_or(&self.name)
    }

    pub fn button_radius(&self, height: f32) -> f32 {
        match self.radius.button {
            ButtonRadius::Pixels(radius) if radius.is_finite() => radius.max(0.0),
            _ => height / 2.0,
        }
    }
}

impl Background {
    pub fn validate(&self, theme: &Theme) -> Result<()> {
        self.colors()
            .into_iter()
            .try_for_each(|color| theme.color(color).map(|_| ()))
    }

    fn colors(&self) -> Vec<&str> {
        match self {
            Self::Transparent => Vec::new(),
            Self::Solid { color } => vec![color],
            Self::Linear { top, bottom } => vec![top, bottom],
            Self::Radial {
                center,
                top,
                bottom,
                corner,
            } => vec![center, top, bottom, corner],
        }
    }

    /// Image RGBA du fond, ou rien s'il est transparent.
    ///
    /// Calculée en nombres à virgule puis tramée : un dégradé sombre arrondi à 8 bits
    /// ferait des bandes visibles.
    pub fn pixels(&self, theme: &Theme, width: u32, height: u32) -> Result<Option<Vec<u8>>> {
        let rgb = |color: &str| -> Result<[f32; 3]> {
            let [r, g, b, _] = theme.color(color)?;
            Ok([r, g, b].map(f32::from))
        };

        let (top, bottom, glow) = match self {
            Self::Transparent => return Ok(None),
            Self::Solid { color } => (rgb(color)?, rgb(color)?, None),
            Self::Linear { top, bottom } => (rgb(top)?, rgb(bottom)?, None),
            Self::Radial {
                center,
                top,
                bottom,
                corner,
            } => (rgb(top)?, rgb(bottom)?, Some((rgb(center)?, rgb(corner)?))),
        };

        let flat = matches!(self, Self::Solid { .. });
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);

        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            let row = mix(top, bottom, v);

            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let mut color = row;

                if let Some((center, corner)) = glow {
                    let near = ((u - 0.5) / 0.62).hypot((v - 0.4) / 0.5);
                    color = mix(color, center, 1.0 - fade(near));

                    let far = (u - 0.5).hypot(v - 0.5) / std::f32::consts::FRAC_1_SQRT_2;
                    color = mix(color, corner, fade((far - 0.45) / 0.55));
                }

                let noise = if flat { 0.5 } else { noise(x, y) };
                pixels.extend(color.map(|c| (c + noise).clamp(0.0, 255.0) as u8));
                pixels.push(255);
            }
        }

        Ok(Some(pixels))
    }
}

fn mix(a: [f32; 3], b: [f32; 3], x: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * x)
}

/// De 0 à 1, en douceur aux deux bouts.
fn fade(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Trame fixe, de 0 à 1 : la même à chaque image, elle ne scintille pas.
fn noise(x: u32, y: u32) -> f32 {
    let value = 52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract();
    value.fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_codes_give_colors() {
        let theme: Theme = serde_json::from_value(serde_json::json!({
            "name": "marque",
            "colors": { "accent": "#F5B700", "brand_a": "#FF7900" },
            "card": { "from": [18, 30, 70], "to": "brand_a" }
        }))
        .unwrap();

        theme.validate().unwrap();
        assert_eq!(theme.color("accent").unwrap(), [0xF5, 0xB7, 0, 255]);
        assert_eq!(theme.color("brand_a").unwrap(), [0xFF, 0x79, 0, 255]);
        // Une couleur que le thème ne donne pas garde sa valeur d'origine.
        assert_eq!(theme.color("good").unwrap(), [0x1C, 0xBE, 0x6E, 255]);
        assert_eq!(theme.color("#010203").unwrap(), [1, 2, 3, 255]);
        assert_eq!(theme.brand(), "marque");

        let error = theme.color("bleu").unwrap_err().to_string();
        assert!(error.contains("brand_a"), "{error}");
    }

    #[test]
    fn backgrounds_are_drawn() {
        let theme = Theme::default();
        let pixels = |background: Background| background.pixels(&theme, 40, 60).unwrap();

        assert!(pixels(Background::Transparent).is_none());

        let solid = pixels(Background::Solid {
            color: "#102030".into(),
        });
        assert!(solid
            .unwrap()
            .chunks(4)
            .all(|p| p == [0x10, 0x20, 0x30, 255]));

        let radial = pixels(theme.background.clone()).unwrap();
        let light = |x: usize, y: usize| radial[(y * 40 + x) * 4 + 2];
        assert!(light(20, 24) > light(0, 0) && light(20, 24) > light(39, 59));
    }
}
