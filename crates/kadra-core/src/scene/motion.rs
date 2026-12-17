//! Mouvement des éléments : entrées et sorties, images clés et animations nommées.

use serde::{Deserialize, Serialize};

use super::{
    solid::{
        curve::{along, curve},
        MAX_PATH,
    },
    space::Space,
    timing::At,
    Element, Shape,
};
use crate::{easing, model::Easing, Error, Result};

/// Durée d'une construction ou d'un trajet.
const ALONG: f32 = 2.0;

/// Durée d'une entrée nommée (Material 3 : « medium », 250 à 400 ms).
const ENTER: f32 = 0.35;

/// Durée d'une sortie nommée : plus courte que l'entrée.
const EXIT: f32 = 0.25;

/// Chemin d'un glissé, en pixels d'une image de 1080 de large (skill motion : 40 à 120).
const SLIDE: f32 = 100.0;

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

    /// Côté d'où glisse l'élément, ou angle d'où il pivote.
    #[serde(default)]
    pub from: Option<From>,
    /// Chemin parcouru en glissant, ou largeur d'une secousse.
    #[serde(default)]
    pub distance: Option<f32>,

    // --- Dans l'espace -----------------------------------------------------
    #[serde(default)]
    pub duration: Option<f32>,
    /// Angle, en degrés.
    #[serde(default)]
    pub amount: Option<f32>,
    #[serde(default)]
    pub axis: Option<Axis>,
    #[serde(default)]
    pub easing: Option<Curve>,
    #[serde(default)]
    pub from_z: Option<f32>,
    #[serde(default)]
    pub to_z: Option<f32>,
    #[serde(default)]
    pub target: Option<Target>,

    /// Points d'un chemin, en pixels depuis la place de l'élément.
    #[serde(default)]
    pub path: Vec<[f32; 3]>,
    /// Le chemin est une courbe (d'office), ou une ligne brisée.
    #[serde(default)]
    pub smooth: Option<bool>,
    #[serde(default)]
    pub closed: bool,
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

    /// Se construit peu à peu, d'un bout à l'autre.
    DrawAlong,
    /// Avance le long d'un chemin.
    FollowPath,

    /// Demi-tour : l'avant puis le dos.
    Flip,
    /// Balance doucement, comme tenu à la main.
    Tilt,
    /// Arrive pivoté et se redresse.
    SwingIn,
    /// Tourne sans fin autour de l'axe vertical.
    Orbit,
    /// Se tourne vers un point.
    FollowPointer,
    /// Avance vers la caméra.
    PushIn,

    // --- Sorties : à `at`, sinon juste avant le `until` de l'élément -----------
    FadeOut,
    /// Glisse vers le côté `from` en s'effaçant.
    SlideOut,
    /// Rapetisse en s'effaçant.
    ScaleOut,
    /// Un bord balaie l'élément, depuis le côté `from`.
    WipeOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum From {
    Side(Side),
    Angle(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    Linear,
    Ease,
    /// Dépasse un peu, puis revient.
    Back,
    /// Départ très vif, longue arrivée.
    ExpoOut,
    /// Ressort : dépasse, oscille, se pose.
    Spring,
    /// Entrée de Material 3, la courbe des entrées d'office.
    EmphasizedDecelerate,
    /// Sortie de Material 3, la courbe des sorties d'office.
    EmphasizedAccelerate,
    /// x1, y1, x2, y2, comme `cubic-bezier()` en CSS.
    CubicBezier([f32; 4]),
}

impl Curve {
    /// Part du chemin faite quand `x` du temps est passé ; `x` est borné à 0..1.
    pub fn at(self, x: f32) -> f32 {
        let x = f64::from(x.clamp(0.0, 1.0));
        let done = match self {
            Self::Linear => x,
            Self::Ease => easing::smooth(x),
            Self::Back => f64::from(back(x as f32)),
            Self::ExpoOut => easing::expo_out(x),
            Self::Spring => easing::spring(x),
            Self::EmphasizedDecelerate => easing::cubic_bezier(easing::EMPHASIZED_DECELERATE, x),
            Self::EmphasizedAccelerate => easing::cubic_bezier(easing::EMPHASIZED_ACCELERATE, x),
            Self::CubicBezier(points) => easing::cubic_bezier(points, x),
        };
        done as f32
    }
}

/// Point regardé, fixe ou qui se déplace ; en fractions de l'image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
    Point { x: f32, y: f32 },
    Path(Vec<Stop>),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub time: f32,
    pub x: f32,
    pub y: f32,
}

impl Target {
    fn at(&self, t: f32) -> (f32, f32) {
        let stops = match self {
            Self::Point { x, y } => return (*x, *y),
            Self::Path(stops) => stops,
        };

        let along = |value: fn(&Stop) -> f32| {
            let keys: Vec<Key> = stops
                .iter()
                .map(|stop| Key {
                    time: stop.time,
                    value: value(stop),
                    easing: Easing::Ease,
                })
                .collect();
            interpolate(&keys, t).unwrap_or(0.5)
        };
        (along(|s| s.x), along(|s| s.y))
    }
}

impl AnimKind {
    pub fn is_spatial(self) -> bool {
        matches!(
            self,
            Self::Flip
                | Self::Tilt
                | Self::SwingIn
                | Self::Orbit
                | Self::FollowPointer
                | Self::PushIn
        )
    }

    /// Ce que fait l'animation pour le regard : faire entrer l'élément, ou attirer
    /// l'attention sur lui une fois là.
    pub fn role(self) -> AnimRole {
        match self {
            Self::FadeIn
            | Self::Pop
            | Self::SlideIn
            | Self::RotateIn
            | Self::DrawLine
            | Self::TypeFill
            | Self::DrawAlong
            | Self::SwingIn => AnimRole::Entrance,

            Self::Shake | Self::Float | Self::Pulse | Self::Stamp => AnimRole::Emphasis,

            Self::FadeOut | Self::SlideOut | Self::ScaleOut | Self::WipeOut => AnimRole::Exit,

            Self::FollowPath
            | Self::Flip
            | Self::Tilt
            | Self::Orbit
            | Self::FollowPointer
            | Self::PushIn => AnimRole::Move,
        }
    }
}

/// Rôle d'une animation : une seule entrée et une seule sortie par élément, une seule
/// emphase par scène.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimRole {
    Entrance,
    Emphasis,
    Exit,
    Move,
}

impl Anim {
    /// Ce qui compte dans la durée d'une scène : le temps de se construire ou de faire le
    /// chemin.
    pub fn length(&self) -> f32 {
        match self.kind {
            AnimKind::DrawAlong | AnimKind::FollowPath => {
                self.delay + self.duration.unwrap_or(ALONG)
            }
            _ if self.kind.role() == AnimRole::Exit => self.delay + self.lasting(EXIT),
            _ => 0.0,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.kind == AnimKind::FollowPath && !(2..=MAX_PATH).contains(&self.path.len()) {
            return Err(Error::invalid(format!(
                "follow_path suit un path de 2 à {MAX_PATH} points"
            )));
        }
        if let Some(Curve::CubicBezier(points)) = self.easing {
            easing::check_bezier(points)?;
        }
        Ok(())
    }

    pub fn numbers(&self) -> Vec<f32> {
        let mut numbers = vec![self.delay];
        let options = [
            self.speed,
            self.distance,
            self.duration,
            self.amount,
            self.from_z,
            self.to_z,
        ];
        numbers.extend(options.into_iter().flatten());
        numbers.extend(self.path.iter().flatten());
        if let Some(Curve::CubicBezier(points)) = self.easing {
            numbers.extend(points);
        }

        if let Some(From::Angle(angle)) = self.from {
            numbers.push(angle);
        }
        match &self.target {
            Some(Target::Point { x, y }) => numbers.extend([*x, *y]),
            Some(Target::Path(stops)) => {
                numbers.extend(stops.iter().flat_map(|s| [s.time, s.x, s.y]));
            }
            None => {}
        }
        numbers
    }

    /// Durée d'une entrée ou d'une sortie : `duration`, sinon l'inverse de `speed`.
    fn lasting(&self, usual: f32) -> f32 {
        let length = match (self.duration, self.speed) {
            (Some(duration), _) => duration,
            (None, Some(speed)) if speed > 0.0 => 1.0 / speed,
            _ => usual,
        };
        length.max(0.01)
    }

    /// Part faite d'une entrée ou d'une sortie, `t` secondes après son début.
    fn part(&self, t: f32, usual: Curve, length: f32) -> f32 {
        self.easing.unwrap_or(usual).at(t / self.lasting(length))
    }

    /// `t` : temps de la scène ; `start` et `end` : arrivée et départ de l'élément.
    fn apply(&self, pose: &mut Pose, t: f32, (start, end): (f32, f32)) {
        if self.kind.role() == AnimRole::Exit {
            return self.leave(pose, t, end);
        }

        let from = self.at.as_ref().map_or(start, At::seconds) + self.delay;
        let t = t - from;
        let speed = |usual: f32| self.speed.unwrap_or(usual);

        match self.kind {
            AnimKind::FadeIn => pose.opacity *= self.part(t, Curve::EmphasizedDecelerate, ENTER),

            AnimKind::Pop => {
                let shown = self.part(t, Curve::EmphasizedDecelerate, ENTER);
                pose.scale *= 0.55 + 0.45 * shown;
                pose.opacity *= shown.min(1.0);
            }

            AnimKind::SlideIn => {
                let shown = self.part(t, Curve::EmphasizedDecelerate, ENTER);
                let away = (1.0 - shown) * self.distance.unwrap_or(SLIDE);

                match self.from {
                    Some(From::Side(Side::Right)) => pose.dx += away,
                    Some(From::Side(Side::Up)) => pose.dy -= away,
                    Some(From::Side(Side::Down)) => pose.dy += away,
                    _ => pose.dx -= away,
                }
                pose.opacity *= shown.min(1.0);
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

            AnimKind::DrawAlong => pose.progress *= self.done(t),

            AnimKind::FollowPath => {
                let path = curve(&self.path, self.smooth.unwrap_or(true), self.closed);
                let [x, y, z] = along(&path, self.done(t));
                pose.dx += x;
                pose.dy += y;
                if z != 0.0 || pose.space.is_some() {
                    pose.space.get_or_insert_default().z += z;
                }
            }

            // Le champ s'en sert lui-même : voir `phone`.
            AnimKind::TypeFill => {}

            _ => self.turn(pose, t, from),
        }
    }

    /// Sorties : partent à `at`, sinon de façon à finir au départ de l'élément.
    fn leave(&self, pose: &mut Pose, t: f32, end: f32) {
        let length = self.lasting(EXIT);
        let begin = self.at.as_ref().map_or(end - length, At::seconds) + self.delay;
        let gone = self.part(t - begin, Curve::EmphasizedAccelerate, EXIT);
        let side = match self.from {
            Some(From::Side(side)) => side,
            _ => Side::Left,
        };

        match self.kind {
            AnimKind::SlideOut => {
                let away = gone * self.distance.unwrap_or(SLIDE);
                match side {
                    Side::Left => pose.dx -= away,
                    Side::Right => pose.dx += away,
                    Side::Up => pose.dy -= away,
                    Side::Down => pose.dy += away,
                }
            }
            AnimKind::ScaleOut => pose.scale *= 1.0 - 0.45 * gone,
            AnimKind::WipeOut => {
                pose.wipe = Some((side, gone.clamp(0.0, 1.0)));
                return;
            }
            _ => {}
        }

        pose.opacity *= (1.0 - gone).clamp(0.0, 1.0);
    }

    /// Part du chemin faite après `t` secondes.
    fn done(&self, t: f32) -> f32 {
        let x = t / self.duration.unwrap_or(ALONG).max(0.01);
        self.easing.unwrap_or(Curve::Ease).at(x)
    }

    /// Mouvements dans l'espace. `t` : temps depuis `from`, le début de l'animation.
    fn turn(&self, pose: &mut Pose, t: f32, from: f32) {
        let after = t.max(0.0);
        let speed = self.speed.unwrap_or(1.0);
        let length = |usual: f32| self.duration.unwrap_or(usual).max(0.01);
        let (x, y) = (pose.x, pose.y);
        let space = pose.space.get_or_insert_default();

        match self.kind {
            AnimKind::Flip => {
                let x = t / length(0.9);
                let done = match self.easing.unwrap_or(Curve::Back) {
                    Curve::Back => turn_over(x),
                    curve => curve.at(x),
                };
                let angle = self.amount.unwrap_or(180.0) * done;
                match self.axis.unwrap_or(Axis::Y) {
                    Axis::X => space.x += angle,
                    Axis::Y => space.y += angle,
                }
            }

            // Deux cadences : la main ne repasse jamais au même endroit.
            AnimKind::Tilt => {
                let amount = self.amount.unwrap_or(8.0);
                space.y += amount * (after * 1.6 * speed).sin();
                space.x += amount * 0.45 * (after * 1.1 * speed).sin();
            }

            AnimKind::SwingIn => {
                let angle = match self.from {
                    Some(From::Angle(angle)) => angle,
                    Some(From::Side(Side::Right)) => 60.0,
                    _ => -60.0,
                };
                let x = t / length(0.6);
                space.y += angle * (1.0 - ease(x));
                pose.opacity *= ease(x * 2.5);
            }

            AnimKind::Orbit => space.y += after * self.speed.unwrap_or(60.0),

            AnimKind::FollowPointer => {
                let amount = self.amount.unwrap_or(18.0);
                let target = self.target.as_ref().map_or((x, y), |p| p.at(t + from));
                let shown = ease(t / length(0.5));
                let lean = |away: f32| (away * 2.0).clamp(-1.0, 1.0) * amount * shown;
                space.y += lean(target.0 - x);
                space.x -= lean(target.1 - y);
            }

            AnimKind::PushIn => {
                let (back, front) = (self.from_z.unwrap_or(-600.0), self.to_z.unwrap_or(0.0));
                space.z += back + (front - back) * ease(t / length(0.8));
            }

            _ => {}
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
            wipe: None,
            space: match &self.transform3d {
                Some(look) => Some(Space {
                    x: look.rotate_x,
                    y: look.rotate_y,
                    turn: look.rotate_z,
                    z: look.z,
                }),
                None => self.is_solid().then(Space::default),
            },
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
            anim.apply(&mut pose, t, (start, end));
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

    /// Effacé par un bord venu de ce côté, de 0 (entier) à 1 (disparu).
    pub wipe: Option<(Side, f32)>,

    /// Absent : l'élément reste à plat.
    pub space: Option<Space>,
}

impl Pose {
    /// À sa place, entier, sans mouvement.
    pub fn still() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            dx: 0.0,
            dy: 0.0,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            progress: 1.0,
            wipe: None,
            space: None,
        }
    }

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

/// Demi-tour : prend son élan en douceur, dépasse un peu, revient.
fn turn_over(x: f32) -> f32 {
    // L'élan et le rebond se raccordent à la même vitesse.
    const RUN_UP: f32 = 0.31;
    let x = x.clamp(0.0, 1.0);
    if x < RUN_UP {
        return back(0.15) * (x / RUN_UP).powi(2);
    }
    back(0.15 + (x - RUN_UP) / (1.0 - RUN_UP) * 0.85)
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
            let x = a.easing.apply(f64::from(x)) as f32;

            return Some(a.value + (b.value - a.value) * x);
        }
    }

    keys.last().map(|k| k.value)
}
