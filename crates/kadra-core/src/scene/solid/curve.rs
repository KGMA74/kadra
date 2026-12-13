//! Courbes dans l'espace : points adoucis, rangés à distance égale, coupés en route.

use super::vector::{add, length, scale, sub, Vec3};

/// Points calculés entre deux points donnés, avant de les ranger à distance égale.
const FINE: usize = 24;

/// Écart entre deux points d'une courbe adoucie, et leur nombre.
const GAP: f32 = 6.0;
const MOST: f32 = 320.0;
const LEAST: f32 = 24.0;

/// Courbe qui passe par tous les points. Sans `smooth`, elle garde ses angles. Fermée, elle
/// finit là où elle commence.
pub fn curve(points: &[Vec3], smooth: bool, closed: bool) -> Vec<Vec3> {
    let mut points = points.to_vec();
    points.dedup_by(|a, b| length(sub(*a, *b)) < 1e-3);
    if closed && points.len() > 2 && length(sub(points[0], points[points.len() - 1])) < 1e-3 {
        points.pop();
    }

    let count = points.len();
    if count < 2 {
        return points;
    }
    if !smooth || count == 2 {
        if closed {
            points.push(points[0]);
        }
        return points;
    }

    let spans = if closed { count } else { count - 1 };
    let at = |i: isize| -> Vec3 {
        if closed {
            return points[i.rem_euclid(count as isize) as usize];
        }
        // Au-delà des bouts, la courbe continue tout droit.
        let last = count as isize - 1;
        if i < 0 {
            sub(scale(points[0], 2.0), points[1])
        } else if i > last {
            sub(scale(points[count - 1], 2.0), points[count - 2])
        } else {
            points[i as usize]
        }
    };

    let mut fine = Vec::with_capacity(spans * FINE + 1);
    for span in 0..spans as isize {
        let around = [at(span - 1), at(span), at(span + 1), at(span + 2)];
        fine.extend((0..FINE).map(|i| between(around, i as f32 / FINE as f32)));
    }
    fine.push(if closed { points[0] } else { points[count - 1] });

    let total = total(&fine);
    let steps = (total / GAP).clamp(LEAST, MOST).round() as usize;
    (0..=steps)
        .map(|i| along(&fine, i as f32 / steps as f32))
        .collect()
}

/// Courbe de Catmull-Rom, du deuxième au troisième point.
fn between([a, b, c, d]: [Vec3; 4], t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    [0, 1, 2].map(|i| {
        0.5 * (2.0 * b[i]
            + (c[i] - a[i]) * t
            + (2.0 * a[i] - 5.0 * b[i] + 4.0 * c[i] - d[i]) * t2
            + (3.0 * b[i] - a[i] - 3.0 * c[i] + d[i]) * t3)
    })
}

fn total(points: &[Vec3]) -> f32 {
    points.windows(2).map(|p| length(sub(p[1], p[0]))).sum()
}

/// Point à cette part du chemin, de 0 à 1.
pub fn along(points: &[Vec3], part: f32) -> Vec3 {
    cut(points, part).pop().unwrap_or_default()
}

/// Début du chemin, jusqu'à cette part de sa longueur.
pub fn cut(points: &[Vec3], part: f32) -> Vec<Vec3> {
    if part >= 1.0 || points.len() < 2 {
        return points.to_vec();
    }

    let mut left = total(points) * part.max(0.0);
    let mut start = vec![points[0]];
    for pair in points.windows(2) {
        let step = sub(pair[1], pair[0]);
        let long = length(step);
        if long >= left {
            if left > 1e-4 {
                start.push(add(pair[0], scale(step, left / long)));
            }
            break;
        }
        left -= long;
        start.push(pair[1]);
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCH: [Vec3; 3] = [[-300.0, 0.0, 0.0], [0.0, -200.0, 50.0], [300.0, 0.0, 0.0]];

    #[test]
    fn curves_pass_through_their_points() {
        let points = curve(&ARCH, true, false);
        for wanted in ARCH {
            let near = points.iter().map(|p| length(sub(*p, wanted)));
            assert!(near.fold(f32::INFINITY, f32::min) < 4.0, "{wanted:?}");
        }

        // Rangés à distance égale : ce qui les suit va à vitesse constante.
        let steps: Vec<f32> = points.windows(2).map(|p| length(sub(p[1], p[0]))).collect();
        let usual = total(&points) / steps.len() as f32;
        assert!(steps.iter().all(|s| (s - usual).abs() < 0.2), "{steps:?}");

        let ring = curve(&ARCH, true, true);
        assert!(length(sub(ring[0], ring[ring.len() - 1])) < 1e-3);
        assert_eq!(curve(&ARCH, false, false), ARCH);
    }

    #[test]
    fn a_path_is_cut_on_the_way() {
        let path = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]];
        assert_eq!(along(&path, 0.25), [50.0, 0.0, 0.0]);
        assert_eq!(along(&path, 0.75), [100.0, 50.0, 0.0]);
        assert_eq!(along(&path, 0.0), path[0]);
        assert_eq!(along(&path, 2.0), path[2]);
        assert_eq!(cut(&path, 0.75).len(), 3);
    }
}
