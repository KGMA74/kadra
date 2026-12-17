//! Place et mouvement de l'image d'un clip.

use super::Builder;
use crate::model::{Clip, Easing, Keyframe, Property};

/// Réglage fixe, ou expression ffmpeg qui change avec le temps.
enum Value {
    Fixed(f64),
    Moving(String),
}

impl Value {
    /// `at` : instant du clip, pour une image seule.
    fn of(clip: &Clip, property: Property, at: Option<f64>, t: &str) -> Self {
        let keys = clip.keys(property);

        match at {
            Some(local) => Self::Fixed(clip.value(property, local)),
            None if keys.is_empty() => Self::Fixed(clip.base(property)),
            None => Self::Moving(expression(&keys, t)),
        }
    }

    /// L'expression, sauf si c'est la valeur `neutral`.
    fn unless(self, neutral: f64) -> Option<String> {
        match self {
            Self::Fixed(value) if value == neutral => None,
            Self::Fixed(value) => Some(format!("{value:.5}")),
            Self::Moving(expression) => Some(format!("({expression})")),
        }
    }
}

/// Images clés écrites pour ffmpeg : une somme de morceaux, dont un seul n'est pas nul à
/// l'instant `t`.
pub(super) fn expression(keys: &[Keyframe], t: &str) -> String {
    let keys = &flattened(keys);
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return "0".into();
    };

    let mut parts = vec![format!("lt({t},{:.6})*{:.5}", first.time, first.value)];

    for pair in keys.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let p = format!("(({t}-{:.6})/{:.6})", a.time, b.time - a.time);

        let eased = match a.easing {
            Easing::Linear => p,
            Easing::Ease => format!("({p}*{p}*(3-2*{p}))"),
            Easing::Hold => "0".into(),
            Easing::ExpoOut => format!("(1-pow(2,-10*{p}))"),
            // Remplacée plus haut par des morceaux droits.
            Easing::Bezier(_) => p,
        };

        parts.push(format!(
            "gte({t},{:.6})*lt({t},{:.6})*({:.5}{:+.5}*{eased})",
            a.time,
            b.time,
            a.value,
            b.value - a.value
        ));
    }

    parts.push(format!("gte({t},{:.6})*{:.5}", last.time, last.value));
    parts.join("+")
}

impl Builder<'_> {
    /// Taille, rotation et opacité d'un clip. `count` : nombre d'images ; `at` : instant,
    /// pour une image seule ; `zoom` : grossissement de plus, pour une transition.
    pub(super) fn shape(
        &mut self,
        clip: &Clip,
        count: u64,
        at: Option<f64>,
        zoom: Option<String>,
    ) -> String {
        if !clip.is_transformed() && zoom.is_none() {
            return String::new();
        }

        let scale = Value::of(clip, Property::Scale, at, "t");
        let resized = matches!(scale, Value::Moving(_)) || (zoom.is_some() && at.is_none());

        let scale = match (scale.unless(1.0), zoom) {
            (Some(a), Some(b)) => Some(format!("{a}*{b}")),
            (a, b) => a.or(b),
        };

        let grow = scale.map_or(String::new(), |scale| {
            let side = |name: &str| format!("'max(2,2*trunc({name}*{scale}/2))'");
            let each_frame = if resized { ":eval=frame" } else { "" };
            format!(",scale=w={}:h={}{each_frame}", side("iw"), side("ih"))
        });

        let turn = Value::of(clip, Property::Rotation, at, "t")
            .unless(0.0)
            .map_or(String::new(), |angle| {
                format!(",rotate=a='{angle}*PI/180':ow='2*ceil(hypot(iw,ih)/2)':oh=ow:c=black@0")
            });

        let opacity = self.opacity(clip, count, at);

        // Une taille qui change passe en dernier : les filtres d'après en seraient gênés.
        if resized {
            format!(",format=yuva420p{opacity}{turn}{grow}")
        } else {
            format!(",format=yuva420p{opacity}{grow}{turn}")
        }
    }

    fn opacity(&mut self, clip: &Clip, count: u64, at: Option<f64>) -> String {
        match Value::of(clip, Property::Opacity, at, "t") {
            Value::Fixed(1.0) => String::new(),
            Value::Fixed(value) => format!(",lutyuv=a=val*{value:.4}"),
            Value::Moving(_) => {
                // Ce filtre ne sait pas calculer : on lui dicte la valeur de chaque image.
                let name = format!("o{}", self.files.len());
                let step = self.seconds(1);

                let commands: String = (0..count)
                    .map(|i| {
                        let local = i as f64 * step;
                        let value = clip.value(Property::Opacity, local);
                        let time = (local - step / 2.0).max(0.0);
                        format!("{time:.6} colorchannelmixer@{name} aa {value:.4};\n")
                    })
                    .collect();

                self.files.push((format!("{name}.txt"), commands));
                let first = clip.value(Property::Opacity, 0.0);

                format!(
                    ",sendcmd=f={name}.txt,colorchannelmixer@{name}=aa={first:.4},format=yuva420p"
                )
            }
        }
    }

    /// Position d'un clip dans l'image. `slide` : décalages dus à la transition ; `from` :
    /// début du clip sur la timeline.
    pub(super) fn position(
        &self,
        clip: &Clip,
        from: f64,
        at: Option<f64>,
        slide: (Option<String>, Option<String>),
        centered: bool,
    ) -> String {
        let t = format!("(t-{from:.6})");

        let axis = |name: &str, main: &str, side: &str, property, slide: Option<String>| {
            let mut terms = Vec::new();
            if centered {
                terms.push(format!("({main}-{side})/2"));
            }

            if let Some(shift) = Value::of(clip, property, at, &t).unless(0.0) {
                terms.push(format!("{main}*{shift}"));
            }

            terms.extend(slide);
            if terms.is_empty() {
                String::new()
            } else {
                format!(":{name}='{}'", terms.join("+"))
            }
        };

        let (dx, dy) = slide;
        let x = axis("x", "W", "w", Property::X, dx);
        let y = axis("y", "H", "h", Property::Y, dy);

        format!("{x}{y}")
    }
}

/// Morceaux droits d'une courbe de Bézier, assez fins pour qu'on ne les voie pas.
const BEZIER_STEPS: usize = 12;

/// ffmpeg ne résout pas une courbe de Bézier : chaque morceau qui en suit une devient une suite
/// de morceaux droits.
fn flattened(keys: &[Keyframe]) -> Vec<Keyframe> {
    let mut out = Vec::with_capacity(keys.len());

    for (index, key) in keys.iter().enumerate() {
        let (Easing::Bezier(_), Some(next)) = (key.easing, keys.get(index + 1)) else {
            out.push(*key);
            continue;
        };

        for step in 0..BEZIER_STEPS {
            let x = step as f64 / BEZIER_STEPS as f64;
            out.push(Keyframe {
                time: key.time + (next.time - key.time) * x,
                value: key.value + (next.value - key.value) * key.easing.apply(x),
                easing: Easing::Linear,
                ..*key
            });
        }
    }

    out
}
