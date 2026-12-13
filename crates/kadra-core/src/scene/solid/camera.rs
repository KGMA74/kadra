//! Caméra d'une scène en volume : d'où elle regarde, et ses mouvements.

use serde::Deserialize;

use super::super::{motion::smooth, space::Space, timing::At};

/// Distance à laquelle un pixel de la scène est un pixel de l'image.
pub const USUAL: f32 = 2000.0;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Camera {
    /// Plus petite, plus près : tout grandit.
    pub distance: f32,

    /// Degrés. Positif : elle passe à droite.
    pub yaw: f32,
    /// Positif : elle monte et regarde vers le bas.
    pub pitch: f32,

    /// Point regardé, en fraction de l'image.
    pub x: f32,
    pub y: f32,
    pub moves: Vec<Move>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            distance: USUAL,
            yaw: 0.0,
            pitch: 0.0,
            x: 0.5,
            y: 0.5,
            moves: Vec::new(),
        }
    }
}

/// Mouvement de caméra, qui s'ajoute aux précédents.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    #[serde(rename = "type")]
    pub kind: MoveKind,
    #[serde(default)]
    pub at: Option<At>,
    #[serde(default = "usual_length")]
    pub duration: f32,

    /// `dolly` : distance d'arrivée.
    #[serde(default)]
    pub to: Option<f32>,

    /// `orbit` : degrés parcourus, ou degrés par seconde, sans fin.
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
    #[serde(default)]
    pub speed: Option<f32>,

    /// `pan` : chemin parcouru, en fraction de l'image.
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    Dolly,
    Orbit,
    Pan,
}

fn usual_length() -> f32 {
    1.5
}

/// Position de la caméra à un instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub distance: f32,

    /// Distance qui donne la taille naturelle : la focale.
    pub focal: f32,
    pub yaw: f32,
    pub pitch: f32,

    /// Point regardé, en pixels depuis le centre de la scène.
    pub target: [f32; 3],
}

impl Camera {
    pub fn numbers(&self) -> Vec<f32> {
        let own = [self.distance, self.yaw, self.pitch, self.x, self.y];
        let moves = self.moves.iter().flat_map(|m| {
            let (to, speed) = (m.to.unwrap_or(0.0), m.speed.unwrap_or(0.0));
            [m.duration, to, m.yaw, m.pitch, speed, m.x, m.y]
        });
        own.into_iter().chain(moves).collect()
    }

    /// `frame` : taille de la scène ; `start` : son arrivée.
    pub fn view(&self, t: f32, start: f32, frame: (f32, f32)) -> View {
        let (mut distance, mut yaw, mut pitch) = (self.distance, self.yaw, self.pitch);
        let (mut x, mut y) = (self.x, self.y);

        for step in &self.moves {
            let since = t - step.at.as_ref().map_or(start, At::seconds);
            let done = smooth(since / step.duration.max(0.01));
            match step.kind {
                MoveKind::Dolly => distance += (step.to.unwrap_or(distance) - distance) * done,
                MoveKind::Orbit => {
                    yaw += step.yaw * done + step.speed.unwrap_or(0.0) * since.max(0.0);
                    pitch += step.pitch * done;
                }
                MoveKind::Pan => {
                    x += step.x * done;
                    y += step.y * done;
                }
            }
        }

        View {
            distance: distance.clamp(100.0, 40_000.0),
            focal: USUAL,
            yaw,
            pitch: pitch.clamp(-89.0, 89.0),
            target: [(x - 0.5) * frame.0, (y - 0.5) * frame.1, 0.0],
        }
    }
}

impl View {
    /// Caméra en face d'un élément seul, comme pour un élément plat mis en perspective.
    pub fn facing(perspective: f32) -> Self {
        // Sans perspective : de si loin qu'elle ne se voit plus.
        let distance = if perspective > 0.0 { perspective } else { 1e6 };
        Self {
            distance,
            focal: distance,
            yaw: 0.0,
            pitch: 0.0,
            target: [0.0; 3],
        }
    }

    /// Rotation du monde vue de la caméra, en lignes.
    pub fn rotation(&self) -> [[f64; 3]; 3] {
        let space = |x: f32, y: f32| Space {
            x,
            y,
            ..Space::default()
        };
        let (tip, turn) = (space(-self.pitch, 0.0).axes(), space(0.0, -self.yaw).axes());
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| tip[i][k] * turn[k][j]).sum()))
    }

    /// Où se trouve la caméra.
    pub fn eye(&self) -> [f32; 3] {
        let back = self.rotation()[2];
        [0, 1, 2].map(|i| self.target[i] + back[i] as f32 * self.distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn camera(value: serde_json::Value) -> Camera {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_camera_goes_where_it_is_told() {
        let frame = (1080.0, 1920.0);
        let still = Camera::default().view(3.0, 0.0, frame);
        assert_eq!(still.eye(), [0.0, 0.0, USUAL]);

        // À droite, puis au-dessus.
        let right = camera(json!({ "yaw": 90 })).view(0.0, 0.0, frame).eye();
        assert!(right[0] > 1999.0 && right[2].abs() < 1.0, "{right:?}");
        let above = camera(json!({ "pitch": 60 })).view(0.0, 0.0, frame).eye();
        assert!(above[1] < -1700.0, "{above:?}");
    }

    #[test]
    fn moves_follow_each_other() {
        let camera = camera(json!({ "moves": [
            { "type": "dolly", "to": 1000, "at": 1, "duration": 1 },
            { "type": "orbit", "yaw": 40, "at": 2, "duration": 2 },
            { "type": "orbit", "speed": 10, "at": 4 },
            { "type": "pan", "x": 0.25, "at": 0, "duration": 1 }
        ]}));
        let at = |t: f32| camera.view(t, 0.0, (1000.0, 1000.0));

        assert_eq!((at(0.0).distance, at(5.0).distance), (2000.0, 1000.0));
        assert_eq!((at(2.0).yaw, at(4.0).yaw, at(6.0).yaw), (0.0, 40.0, 60.0));
        assert_eq!(at(1.0).target, [250.0, 0.0, 0.0]);
        assert!(serde_json::from_value::<Camera>(json!({ "zoom": 2 })).is_err());
    }
}
