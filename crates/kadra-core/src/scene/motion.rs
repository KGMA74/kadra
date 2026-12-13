//! Mouvement des éléments : entrées et sorties, images clés et animations nommées.

use serde::{Deserialize, Serialize};

use super::{timing::At, Element, Shape};
use crate::model::Easing;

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

/// Animation nommée.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anim {
    #[serde(rename = "type")]
    pub kind: AnimKind,

    /// Quand elle commence ; absent : avec l'élément.
    #[serde(default, alias = "t0")]
    pub at: Option<At>,
    #[serde(default)]
    pub delay: f32,
    #[serde(default)]
    pub speed: Option<f32>,

    /// Côté d'où glisse l'élément.
    #[serde(default)]
    pub from: Option<Side>,
    /// Chemin parcouru en glissant, ou largeur d'une secousse.
    #[serde(default)]
    pub distance: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimKind {
    FadeIn,
    Pop,
    SlideIn,
    Shake,
    Float,
    Pulse,
    Stamp,
    RotateIn,
    DrawLine,
    TypeFill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Anim {
    pub fn numbers(&self) -> [f32; 3] {
        [
            self.delay,
            self.speed.unwrap_or(1.0),
            self.distance.unwrap_or(0.0),
        ]
    }

    /// `t` : temps de la scène ; `start` : arrivée de l'élément.
    fn apply(&self, pose: &mut Pose, t: f32, start: f32) {
        let from = self.at.as_ref().map_or(start, At::seconds) + self.delay;
        let t = t - from;
        let speed = |usual: f32| self.speed.unwrap_or(usual);

        match self.kind {
            AnimKind::FadeIn => pose.opacity *= ease(speed(3.0) * t),

            AnimKind::Pop => {
                pose.scale *= 0.55 + 0.45 * back(speed(3.0) * t);
                pose.opacity *= ease(speed(3.0) * t);
            }

            AnimKind::SlideIn => {
                let shown = ease(speed(3.0) * t);
                let away = (1.0 - shown) * self.distance.unwrap_or(250.0);

                match self.from.unwrap_or(Side::Left) {
                    Side::Left => pose.dx -= away,
                    Side::Right => pose.dx += away,
                    Side::Up => pose.dy -= away,
                    Side::Down => pose.dy += away,
                }
                pose.opacity *= shown;
            }

            AnimKind::Shake => {
                let strength = (1.0 - t.abs() * 2.2).clamp(0.0, 1.0);
                let width = self.distance.unwrap_or(14.0);
                pose.dx += (t * 45.0 * speed(1.0)).sin() * width * strength;
            }

            AnimKind::Float => {
                let height = self.distance.unwrap_or(8.0);
                pose.dy += (t.max(0.0) * 2.2 * speed(1.0)).sin() * height;
            }

            AnimKind::Pulse => {
                pose.scale *= 1.0 + 0.035 * (t.max(0.0) * 6.0 * speed(1.0)).sin();
            }

            AnimKind::Stamp => {
                pose.scale *= 1.7 - 0.7 * back(t * speed(3.5));
                pose.opacity *= ease(t * speed(3.5) / 0.7);
            }

            AnimKind::RotateIn => {
                pose.rotation -= (1.0 - ease(speed(1.5) * t)) * 20.0;
            }

            AnimKind::DrawLine => pose.progress *= ease(speed(3.0) * t),

            // Le champ s'en sert lui-même : voir `phone`.
            AnimKind::TypeFill => {}
        }
    }
}

impl Element {
    /// Place de l'élément à l'instant `t`, ou rien s'il n'est pas à l'image.
    pub fn pose(&self, t: f32) -> Option<Pose> {
        let start = self.start();
        let end = self.until.as_ref().map_or(f32::INFINITY, At::seconds);
        if t < start || t >= end {
            return None;
        }

        let progress = match self.shape {
            Shape::Counter { count, .. } => smooth((t - start) / count.max(0.01)),
            _ => 1.0,
        };

        let mut pose = Pose {
            x: self.x.unwrap_or(0.5),
            y: self.y.unwrap_or(0.5),
            dx: 0.0,
            dy: 0.0,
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
            pose.apply(motion, (t - start) / length);
        }

        if let Some(motion) = self.exit {
            pose.apply(motion, (end - t) / length);
        }

        for anim in &self.anim {
            anim.apply(&mut pose, t, start);
        }

        Some(pose)
    }
}

/// Valeurs d'un élément à un instant donné.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,

    /// Écart à cette place, en pixels d'une image de 1080 de petit côté.
    pub dx: f32,
    pub dy: f32,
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
                self.scale *= back(amount).max(0.0);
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
pub(super) fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Départ vif, arrivée douce.
pub(super) fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// Dépasse un peu, puis revient : un « pop ».
pub(super) fn back(x: f32) -> f32 {
    const REBOUND: f32 = 1.6;
    let x = x.clamp(0.0, 1.0) - 1.0;
    1.0 + (REBOUND + 1.0) * x.powi(3) + REBOUND * x.powi(2)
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
