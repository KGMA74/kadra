//! Scènes animées décrites par Claude : textes, compteurs et formes qui bougent,
//! dessinés image par image puis encodés en vidéo.
//!
//! Les positions sont des fractions de l'image (0 à 1, depuis le coin haut gauche) ;
//! les tailles, des fractions de sa largeur. Les temps, des secondes depuis le début.

use serde::{Deserialize, Serialize};

use crate::{fonts, model::Easing, Error, Result};

mod draw;

pub use draw::render_frames;

pub const MAX_DURATION: f32 = 60.0;
const MAX_ELEMENTS: usize = 200;
const MAX_TEXT: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub duration: f32,

    /// Couleur du fond, `#rrggbb`.
    #[serde(default = "black")]
    pub background: String,

    /// Si elle est donnée, le fond est un dégradé du haut (`background`) vers le bas.
    #[serde(default)]
    pub background_to: Option<String>,

    #[serde(default)]
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    #[serde(flatten)]
    pub shape: Shape,

    #[serde(default = "half")]
    pub x: f32,
    #[serde(default = "half")]
    pub y: f32,
    #[serde(default = "white")]
    pub color: String,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default = "one")]
    pub scale: f32,

    /// En degrés, dans le sens des aiguilles d'une montre.
    #[serde(default)]
    pub rotation: f32,

    #[serde(default)]
    pub start: f32,
    #[serde(default)]
    pub end: Option<f32>,

    #[serde(default)]
    pub enter: Option<Motion>,
    #[serde(default)]
    pub exit: Option<Motion>,

    /// Durée de l'entrée et de la sortie.
    #[serde(default = "transition")]
    pub transition: f32,

    #[serde(default)]
    pub animate: Vec<Animation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    Text {
        text: String,
        #[serde(default = "text_size")]
        size: f32,
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        align: Align,
    },

    /// Nombre qui défile de `from` à `to`.
    Counter {
        from: f64,
        to: f64,
        #[serde(default)]
        decimals: u8,
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        suffix: String,
        #[serde(default = "counter_size")]
        size: f32,
        #[serde(default)]
        font: Option<String>,
        #[serde(default = "count")]
        count: f32,
    },

    Rect {
        width: f32,
        height: f32,
        #[serde(default)]
        radius: f32,
        /// Contour seul, de cette épaisseur.
        #[serde(default)]
        stroke: Option<f32>,
        /// Sens dans lequel la forme se dessine (`progress`).
        #[serde(default)]
        grow: Grow,
    },

    Circle {
        radius: f32,
        #[serde(default)]
        stroke: Option<f32>,
    },

    /// Trait de (x, y) à (x2, y2).
    Line {
        x2: f32,
        y2: f32,
        #[serde(default = "line_width")]
        width: f32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grow {
    #[default]
    Up,
    Right,
}

/// Façon d'apparaître ou de disparaître.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Fade,
    Pop,
    SlideUp,
    SlideDown,
    SlideLeft,
    SlideRight,
    /// Le trait, le contour ou la barre se dessine.
    Draw,
    /// Le texte s'écrit lettre par lettre.
    Type,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub property: Prop,
    pub keyframes: Vec<Key>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
    Progress,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub time: f32,
    pub value: f32,
    #[serde(default)]
    pub easing: Easing,
}

fn black() -> String {
    "#000000".into()
}

fn white() -> String {
    "#ffffff".into()
}

fn half() -> f32 {
    0.5
}

fn one() -> f32 {
    1.0
}

fn transition() -> f32 {
    0.5
}

fn text_size() -> f32 {
    0.08
}

fn counter_size() -> f32 {
    0.2
}

fn count() -> f32 {
    1.5
}

fn line_width() -> f32 {
    0.01
}

/// Couleur `#rgb`, `#rrggbb` ou `#rrggbbaa`, en composantes de 0 à 255.
pub fn parse_color(text: &str) -> Result<[u8; 4]> {
    let invalid = || Error::invalid(format!("couleur illisible : {text} (attendu : #rrggbb)"));
    let hex = text.strip_prefix('#').unwrap_or(text);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }

    let digit = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();

    let rgba = match hex.len() {
        3 => [digit(0, 1), digit(1, 1), digit(2, 1)]
            .map(|d| d.map(|d| d * 17))
            .into_iter()
            .chain([Some(255)])
            .collect::<Option<Vec<_>>>(),
        6 | 8 => [0, 2, 4, 6]
            .map(|i| {
                if i < hex.len() {
                    digit(i, 2)
                } else {
                    Some(255)
                }
            })
            .into_iter()
            .collect::<Option<Vec<_>>>(),
        _ => None,
    };

    rgba.and_then(|c| c.try_into().ok()).ok_or_else(invalid)
}

impl Scene {
    pub fn validate(&self) -> Result<()> {
        if !(0.5..=MAX_DURATION).contains(&self.duration) {
            return Err(Error::invalid("une scène dure de 0,5 à 60 secondes"));
        }

        if self.elements.len() > MAX_ELEMENTS {
            return Err(Error::invalid("200 éléments au plus par scène"));
        }

        parse_color(&self.background)?;
        if let Some(color) = &self.background_to {
            parse_color(color)?;
        }

        self.elements.iter().try_for_each(Element::validate)
    }
}

impl Element {
    fn validate(&self) -> Result<()> {
        parse_color(&self.color)?;

        let numbers = [
            self.x,
            self.y,
            self.opacity,
            self.scale,
            self.rotation,
            self.start,
            self.transition,
        ];
        let keys = self.animate.iter().flat_map(|a| &a.keyframes);
        let all_finite = numbers.iter().all(|n| n.is_finite())
            && self.end.is_none_or(f32::is_finite)
            && keys
                .clone()
                .all(|k| k.time.is_finite() && k.value.is_finite());

        if !all_finite {
            return Err(Error::invalid("une valeur de la scène n'est pas un nombre"));
        }

        if keys.count() > 400 {
            return Err(Error::invalid("trop d'images clés dans un élément"));
        }

        match &self.shape {
            Shape::Text { text, font, .. } => {
                if text.chars().count() > MAX_TEXT {
                    return Err(Error::invalid(
                        "un texte de scène fait 500 caractères au plus",
                    ));
                }

                font.as_deref().map_or(Ok(()), fonts::check)
            }
            Shape::Counter { font, decimals, .. } => {
                if *decimals > 6 {
                    return Err(Error::invalid("6 décimales au plus"));
                }

                font.as_deref().map_or(Ok(()), fonts::check)
            }
            _ => Ok(()),
        }
    }

    /// Place de l'élément à l'instant `t`, ou rien s'il n'est pas à l'image.
    pub fn pose(&self, t: f32) -> Option<Pose> {
        let end = self.end.unwrap_or(f32::INFINITY);
        if t < self.start || t >= end {
            return None;
        }

        let progress = match self.shape {
            Shape::Counter { count, .. } => smooth((t - self.start) / count.max(0.01)),
            _ => 1.0,
        };

        let mut pose = Pose {
            x: self.x,
            y: self.y,
            scale: self.scale,
            rotation: self.rotation,
            opacity: self.opacity,
            progress,
        };

        for animation in &self.animate {
            if let Some(value) = interpolate(&animation.keyframes, t) {
                *pose.get(animation.property) = value;
            }
        }

        let length = self.transition.max(0.01);
        if let Some(motion) = self.enter {
            pose.apply(motion, (t - self.start) / length);
        }

        if let Some(motion) = self.exit {
            pose.apply(motion, (end - t) / length);
        }

        Some(pose)
    }
}

/// Valeurs d'un élément à un instant donné.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation: f32,
    pub opacity: f32,
    pub progress: f32,
}

impl Pose {
    fn get(&mut self, property: Prop) -> &mut f32 {
        match property {
            Prop::X => &mut self.x,
            Prop::Y => &mut self.y,
            Prop::Scale => &mut self.scale,
            Prop::Rotation => &mut self.rotation,
            Prop::Opacity => &mut self.opacity,
            Prop::Progress => &mut self.progress,
        }
    }

    /// `amount` : 0 caché, 1 en place.
    fn apply(&mut self, motion: Motion, amount: f32) {
        let amount = amount.clamp(0.0, 1.0);
        if amount >= 1.0 {
            return;
        }

        let eased = smooth(amount);
        let away = (1.0 - eased) * 0.08;

        match motion {
            Motion::Fade => self.opacity *= eased,
            Motion::Pop => {
                self.scale *= back(amount);
                self.opacity *= (amount * 3.0).min(1.0);
            }
            Motion::SlideUp => self.y += away,
            Motion::SlideDown => self.y -= away,
            Motion::SlideLeft => self.x += away,
            Motion::SlideRight => self.x -= away,
            Motion::Draw => self.progress *= eased,
            Motion::Type => self.progress *= amount,
        }

        if matches!(
            motion,
            Motion::SlideUp | Motion::SlideDown | Motion::SlideLeft | Motion::SlideRight
        ) {
            self.opacity *= eased;
        }
    }
}

/// Départ et arrivée en douceur.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Dépasse un peu, puis revient : un « pop ».
fn back(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * x.powi(3) + 1.7 * x.powi(2)
}

fn interpolate(keys: &[Key], t: f32) -> Option<f32> {
    let first = keys.first()?;
    if t <= first.time {
        return Some(first.value);
    }

    for pair in keys.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t < b.time {
            let x = (t - a.time) / (b.time - a.time).max(1e-6);
            let x = match a.easing {
                Easing::Linear => x,
                Easing::Ease => smooth(x),
                Easing::Hold => 0.0,
            };

            return Some(a.value + (b.value - a.value) * x);
        }
    }

    keys.last().map(|k| k.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(json: serde_json::Value) -> Element {
        serde_json::from_value(json).unwrap()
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
        let title = element(serde_json::json!({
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
        let counter = element(serde_json::json!({
            "type": "counter", "from": 0, "to": 100, "count": 2, "enter": "pop"
        }));

        assert_eq!(counter.pose(0.0).unwrap().progress, 0.0);
        assert_eq!(counter.pose(1.0).unwrap().progress, 0.5);
        assert_eq!(counter.pose(5.0).unwrap().progress, 1.0);
        assert!(counter.pose(0.35).unwrap().scale > 1.0);
    }

    #[test]
    fn scenes_are_checked() {
        let scene = |json: serde_json::Value| serde_json::from_value::<Scene>(json).unwrap();

        let fine = scene(serde_json::json!({
            "duration": 3, "background": "#101828", "background_to": "#000",
            "elements": [{ "type": "circle", "radius": 0.2, "stroke": 0.02, "enter": "draw" }]
        }));
        assert!(fine.validate().is_ok());

        let long = scene(serde_json::json!({ "duration": 90 }));
        assert!(long.validate().is_err());

        let font = scene(serde_json::json!({
            "duration": 2, "elements": [{ "type": "text", "text": "a", "font": "Comic" }]
        }));
        assert!(font.validate().is_err());

        let color = scene(serde_json::json!({
            "duration": 2, "elements": [{ "type": "rect", "width": 1, "height": 1, "color": "bleu" }]
        }));
        assert!(color.validate().is_err());
    }
}
