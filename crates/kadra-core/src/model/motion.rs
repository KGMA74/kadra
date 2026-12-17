//! Place d'un clip dans l'image, images clés et retouche des couleurs.

use serde::{Deserialize, Serialize};

use super::{Clip, Fit, EPSILON, VOLUME_RANGE};
use crate::{easing, Error, Result};

pub const MAX_KEYFRAMES: usize = 60;

/// Place et taille de l'image d'un clip, par rapport à sa position normale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
    /// Décalage, en fraction de la largeur et de la hauteur du canevas.
    pub x: f64,
    pub y: f64,
    pub scale: f64,

    /// En degrés, dans le sens des aiguilles d'une montre.
    pub rotation: f64,
    pub opacity: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
        }
    }
}

/// Réglage qui peut changer au cours du clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
    Volume,
}

impl Property {
    pub const VISUAL: [Self; 5] = [Self::X, Self::Y, Self::Scale, Self::Rotation, Self::Opacity];

    fn accepts(self, value: f64) -> bool {
        let range = match self {
            Self::X | Self::Y => -3.0..=3.0,
            Self::Scale => 0.01..=10.0,
            Self::Rotation => -3600.0..=3600.0,
            Self::Opacity => 0.0..=1.0,
            Self::Volume => VOLUME_RANGE,
        };

        range.contains(&value)
    }
}

/// Façon d'aller d'une image clé à la suivante.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,

    /// Démarre et s'arrête en douceur.
    #[default]
    Ease,

    /// Saute d'un coup à la valeur suivante.
    Hold,

    /// Départ très vif, longue arrivée.
    ExpoOut,

    /// Courbe de Bézier comme en CSS : x1, y1, x2, y2.
    #[serde(rename = "cubic_bezier", alias = "bezier")]
    Bezier([f32; 4]),
}

impl Easing {
    /// Part du chemin faite quand `x` du temps est passé.
    pub fn apply(self, x: f64) -> f64 {
        match self {
            Self::Linear => x,
            Self::Ease => easing::smooth(x),
            Self::Hold => 0.0,
            Self::ExpoOut => easing::expo_out(x),
            Self::Bezier(points) => easing::cubic_bezier(points, x),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub property: Property,

    /// Depuis le début du clip.
    pub time: f64,
    pub value: f64,
    #[serde(default)]
    pub easing: Easing,
}

/// Retouche de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// De 0 à 2 ; 1 : inchangé.
    pub brightness: f64,
    pub contrast: f64,

    /// 0 : noir et blanc.
    pub saturation: f64,

    /// De −1 (froid) à 1 (chaud).
    pub warmth: f64,

    /// De 0 à 1.
    pub blur: f64,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            warmth: 0.0,
            blur: 0.0,
        }
    }
}

impl Effects {
    /// Pente et décalage (en fraction) à appliquer au rouge, au vert et au bleu.
    pub fn levels(&self) -> ([f64; 3], f64) {
        let slope = self.brightness * self.contrast;
        let tint = [1.0 + 0.25 * self.warmth, 1.0, 1.0 - 0.25 * self.warmth];

        (tint.map(|gain| slope * gain), 0.5 - 0.5 * self.contrast)
    }

    fn validate(&self) -> Result<()> {
        let percent = 0.0..=2.0;
        let fine = percent.contains(&self.brightness)
            && percent.contains(&self.contrast)
            && percent.contains(&self.saturation)
            && (-1.0..=1.0).contains(&self.warmth)
            && (0.0..=1.0).contains(&self.blur);

        if !fine {
            return Err(Error::invalid(
                "lumière, contraste et couleurs vont de 0 à 2, la chaleur de -1 à 1, \
                 le flou de 0 à 1",
            ));
        }

        Ok(())
    }
}

/// Valeur à l'instant `time` d'images clés triées. Absente s'il n'y en a pas.
fn interpolate(keys: &[Keyframe], time: f64) -> Option<f64> {
    let next = keys.iter().position(|k| k.time > time);

    match next {
        None => keys.last().map(|k| k.value),
        Some(0) => keys.first().map(|k| k.value),
        Some(index) => {
            let (a, b) = (keys[index - 1], keys[index]);
            let progress = (time - a.time) / (b.time - a.time);

            Some(a.value + (b.value - a.value) * a.easing.apply(progress))
        }
    }
}

impl Clip {
    /// Images clés d'un réglage, dans l'ordre.
    pub fn keys(&self, property: Property) -> Vec<Keyframe> {
        self.keyframes
            .iter()
            .filter(|k| k.property == property)
            .copied()
            .collect()
    }

    pub fn is_animated(&self, property: Property) -> bool {
        self.keyframes.iter().any(|k| k.property == property)
    }

    /// Valeur d'un réglage sans images clés.
    pub fn base(&self, property: Property) -> f64 {
        match property {
            Property::X => self.transform.x,
            Property::Y => self.transform.y,
            Property::Scale => self.transform.scale,
            Property::Rotation => self.transform.rotation,
            Property::Opacity => self.transform.opacity,
            Property::Volume => self.volume_db,
        }
    }

    /// Valeur d'un réglage, `local` secondes après le début du clip.
    pub fn value(&self, property: Property, local: f64) -> f64 {
        interpolate(&self.keys(property), local).unwrap_or_else(|| self.base(property))
    }

    /// L'image bouge-t-elle pendant le clip ?
    pub fn is_moving(&self) -> bool {
        Property::VISUAL.iter().any(|p| self.is_animated(*p))
    }

    /// L'image est-elle ailleurs qu'à sa place normale ?
    pub fn is_transformed(&self) -> bool {
        self.is_moving() || self.transform != Transform::default()
    }

    /// L'image laisse-t-elle voir ce qu'il y a dessous ?
    pub fn is_floating(&self) -> bool {
        self.is_transformed() || self.framing.fit == Fit::Overlay
    }

    /// Remplace les images clés d'un réglage.
    pub fn set_keys(&mut self, property: Property, mut keys: Vec<Keyframe>) {
        self.keyframes.retain(|k| k.property != property);
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));

        for key in keys {
            let key = Keyframe { property, ..key };
            match self.keyframes.last_mut() {
                // Deux au même instant : la dernière l'emporte.
                Some(last) if last.property == property && key.time - last.time < 1e-3 => {
                    *last = key;
                }
                _ => self.keyframes.push(key),
            }
        }

        self.keyframes.sort_by_key(|k| k.property);
    }

    fn map_keys(&mut self, change: impl Fn(&Self, &[Keyframe], Property) -> Vec<Keyframe>) {
        for property in Property::VISUAL.into_iter().chain([Property::Volume]) {
            let keys = self.keys(property);
            if !keys.is_empty() {
                let keys = change(self, &keys, property);
                self.set_keys(property, keys);
            }
        }
    }

    /// Ne garde que ce qui précède `offset`.
    pub(super) fn keys_before(&mut self, offset: f64) {
        self.map_keys(|clip, keys, property| {
            let mut kept: Vec<Keyframe> =
                keys.iter().filter(|k| k.time < offset).copied().collect();

            if kept.len() < keys.len() {
                kept.push(Keyframe {
                    property,
                    time: offset,
                    value: clip.value(property, offset),
                    easing: Easing::Ease,
                });
            }

            kept
        });
    }

    /// Ne garde que ce qui suit `offset`, qui devient le début du clip.
    pub fn keys_after(&mut self, offset: f64) {
        self.map_keys(|clip, keys, property| {
            let easing = keys
                .iter()
                .rev()
                .find(|k| k.time <= offset)
                .map_or(Easing::Ease, |k| k.easing);

            let start = Keyframe {
                property,
                time: 0.0,
                value: clip.value(property, offset),
                easing,
            };

            let rest = keys
                .iter()
                .filter(|k| k.time > offset + EPSILON)
                .map(|k| Keyframe {
                    time: k.time - offset,
                    ..*k
                });

            std::iter::once(start).chain(rest).collect()
        });
    }

    /// Le début du clip change de `by` secondes : les images clés restent où elles sont
    /// sur la timeline.
    pub fn shift_keys(&mut self, by: f64) {
        if by > EPSILON {
            self.keys_after(by);
        } else {
            for key in &mut self.keyframes {
                key.time -= by;
            }
        }
    }

    /// Retire le passage de `from` à `to`.
    pub fn cut_keys(&mut self, from: f64, to: f64) {
        self.map_keys(|_, keys, _| {
            let moved = |k: &Keyframe| Keyframe {
                time: k.time.min(from).max(k.time - (to - from)),
                ..*k
            };

            keys.iter().map(moved).collect()
        });
    }

    /// La durée du clip est multipliée par `ratio`.
    pub fn stretch_keys(&mut self, ratio: f64) {
        for key in &mut self.keyframes {
            key.time *= ratio;
        }
    }

    pub(super) fn validate_motion(&self) -> Result<()> {
        let properties = Property::VISUAL.into_iter();
        if properties.clone().any(|p| !p.accepts(self.base(p))) {
            return Err(Error::invalid(
                "position de -3 à 3, taille de 0,01 à 10, opacité de 0 à 1",
            ));
        }

        for property in properties.chain([Property::Volume]) {
            let keys = self.keys(property);
            if keys.len() > MAX_KEYFRAMES {
                return Err(Error::invalid(format!(
                    "{MAX_KEYFRAMES} images clés au plus par réglage"
                )));
            }

            for key in keys {
                if !(0.0..=super::MAX_PROJECT_DURATION).contains(&key.time)
                    || !property.accepts(key.value)
                {
                    return Err(Error::invalid(format!(
                        "image clé impossible : {} à {:.2} s",
                        key.value, key.time
                    )));
                }
            }
        }

        self.effects.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::clip;

    fn key(time: f64, value: f64, easing: Easing) -> Keyframe {
        Keyframe {
            property: Property::X,
            time,
            value,
            easing,
        }
    }

    #[test]
    fn keyframes_are_interpolated() {
        let mut c = clip(uuid::Uuid::nil(), 0.0, 0.0, 10.0);
        c.transform.x = 0.4;
        assert_eq!(c.value(Property::X, 5.0), 0.4);

        // Données dans le désordre, avec un doublon.
        let keys = vec![
            key(4.0, 1.0, Easing::Hold),
            key(2.0, 0.0, Easing::Ease),
            key(2.0, 0.2, Easing::Ease),
            key(6.0, 0.0, Easing::Linear),
            key(8.0, 0.8, Easing::Linear),
        ];

        c.set_keys(Property::X, keys);
        assert_eq!(c.keyframes.len(), 4);

        let at = |time| (c.value(Property::X, time) * 1000.0).round() / 1000.0;
        assert_eq!((at(0.0), at(2.0), at(3.0)), (0.2, 0.2, 0.6));
        // 0,104 aux trois quarts du départ en douceur, et non 0,2.
        assert_eq!(at(2.5), 0.325);
        assert_eq!((at(5.9), at(6.0), at(7.0), at(9.0)), (1.0, 0.0, 0.4, 0.8));
    }

    #[test]
    fn keyframes_follow_the_new_curves() {
        let mut c = clip(uuid::Uuid::nil(), 10.0, 0.0, 8.0);
        let curve = Easing::Bezier(crate::easing::EMPHASIZED_DECELERATE);
        c.set_keys(
            Property::X,
            vec![key(0.0, 0.0, curve), key(2.0, 1.0, curve)],
        );
        c.set_keys(
            Property::Y,
            vec![
                key(0.0, 0.0, Easing::ExpoOut),
                key(1.0, 1.0, Easing::Linear),
            ],
        );

        assert!(c.value(Property::X, 1.0) > 0.9);
        assert!((c.value(Property::Y, 0.5) - 0.96875).abs() < 1e-6);

        let json = serde_json::to_value(c.keyframes[0]).unwrap();
        assert_eq!(json["easing"]["cubic_bezier"][1], serde_json::json!(0.7f32));
        let read: Keyframe = serde_json::from_value(serde_json::json!({ "property": "x",
            "time": 0, "value": 0, "easing": { "bezier": [0, 0, 1, 1] } }))
        .unwrap();
        assert_eq!(read.easing, Easing::Bezier([0.0, 0.0, 1.0, 1.0]));
    }

    #[test]
    fn splitting_keeps_the_movement() {
        let mut c = clip(uuid::Uuid::nil(), 10.0, 0.0, 8.0);
        let keys = vec![key(0.0, 0.0, Easing::Linear), key(8.0, 0.8, Easing::Linear)];
        c.set_keys(Property::X, keys);

        let (left, right) = (c.before(12.0), c.after(12.0));
        assert!((left.value(Property::X, 1.0) - 0.1).abs() < 1e-9);
        assert!((left.value(Property::X, 2.0) - 0.2).abs() < 1e-9);
        assert!((right.value(Property::X, 0.0) - 0.2).abs() < 1e-9);
        assert!((right.value(Property::X, 3.0) - 0.5).abs() < 1e-9);

        // Rogner le début ne décale pas le mouvement.
        let mut trimmed = c.clone();
        trimmed.shift_keys(-2.0);
        assert!((trimmed.value(Property::X, 6.0) - 0.4).abs() < 1e-9);
        c.stretch_keys(0.5);
        assert!((c.value(Property::X, 2.0) - 0.4).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_values() {
        let fine = clip(uuid::Uuid::nil(), 0.0, 0.0, 4.0);
        fine.validate_motion().unwrap();

        for change in [
            (|c: &mut Clip| c.transform.scale = 0.0) as fn(&mut Clip),
            |c| c.transform.x = f64::NAN,
            |c| c.effects.saturation = 3.0,
            |c| c.set_keys(Property::Opacity, vec![key(1.0, 2.0, Easing::Ease)]),
            |c| c.set_keys(Property::X, vec![key(-1.0, 0.0, Easing::Ease)]),
        ] {
            let mut bad = fine.clone();
            change(&mut bad);
            assert!(bad.validate_motion().is_err());
        }
    }
}
