//! Courbes d'accélération, partagées par les images clés des clips et les animations des
//! scènes. Chacune va de 0 à 1 quand `x` va de 0 à 1.

/// Entrée de Material 3 : part vite, se pose longuement. `cubic-bezier(0.05, 0.7, 0.1, 1)`.
pub const EMPHASIZED_DECELERATE: [f32; 4] = [0.05, 0.7, 0.1, 1.0];

/// Sortie de Material 3 : s'en va de plus en plus vite. `cubic-bezier(0.3, 0, 0.8, 0.15)`.
pub const EMPHASIZED_ACCELERATE: [f32; 4] = [0.3, 0.0, 0.8, 0.15];

/// Départ et arrivée en douceur.
pub fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Départ très vif, longue arrivée : 1 − 2^(−10x).
pub fn expo_out(x: f64) -> f64 {
    match x {
        x if x <= 0.0 => 0.0,
        x if x >= 1.0 => 1.0,
        x => 1.0 - 2f64.powf(-10.0 * x),
    }
}

/// Ressort amorti : dépasse un peu, oscille, se pose. Arrivé (à 0,3 % près) quand `x` vaut 1.
pub fn spring(x: f64) -> f64 {
    // Amortissement et pulsation choisis pour un dépassement d'environ 16 %.
    const DAMPING: f64 = 0.5;
    const PULSE: f64 = 12.0;

    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }

    let decay = DAMPING * PULSE;
    let swing = PULSE * (1.0 - DAMPING * DAMPING).sqrt();
    1.0 - (-decay * x).exp() * ((swing * x).cos() + decay / swing * (swing * x).sin())
}

/// Courbe de Bézier cubique, comme `cubic-bezier()` en CSS : `points` = x1, y1, x2, y2.
pub fn cubic_bezier(points: [f32; 4], x: f64) -> f64 {
    let [x1, y1, x2, y2] = points.map(f64::from);
    let x = x.clamp(0.0, 1.0);
    let along = |a: f64, b: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };

    // Newton d'abord, rapide ; la dichotomie rattrape une pente trop faible.
    let mut t = x;
    for _ in 0..8 {
        let error = along(x1, x2, t) - x;
        if error.abs() < 1e-7 {
            return along(y1, y2, t);
        }

        let u = 1.0 - t;
        let slope = 3.0 * u * u * x1 + 6.0 * u * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2);
        if slope.abs() < 1e-6 {
            break;
        }
        t = (t - error / slope).clamp(0.0, 1.0);
    }

    let (mut low, mut high) = (0.0, 1.0);
    t = x;
    for _ in 0..40 {
        if along(x1, x2, t) < x {
            low = t;
        } else {
            high = t;
        }
        t = (low + high) / 2.0;
    }

    along(y1, y2, t)
}

/// Les deux abscisses d'une courbe de Bézier restent entre 0 et 1, sinon elle reviendrait
/// en arrière dans le temps.
pub fn check_bezier(points: [f32; 4]) -> crate::Result<()> {
    let [x1, _, x2, _] = points;
    if points.iter().all(|p| p.is_finite())
        && (0.0..=1.0).contains(&x1)
        && (0.0..=1.0).contains(&x2)
    {
        Ok(())
    } else {
        Err(crate::Error::invalid(
            "cubic_bezier : x1 et x2 vont de 0 à 1 ([x1, y1, x2, y2])",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() < tolerance
    }

    #[test]
    fn curves_have_their_reference_values() {
        // `ease` de CSS à mi-chemin : 0,8024 (valeur des navigateurs).
        assert!(close(
            cubic_bezier([0.25, 0.1, 0.25, 1.0], 0.5),
            0.8024,
            1e-3
        ));
        assert!(close(cubic_bezier([0.0, 0.0, 1.0, 1.0], 0.3), 0.3, 1e-6));
        assert!(close(expo_out(0.5), 0.96875, 1e-9));
        assert!(close(expo_out(0.1), 0.5, 1e-9));
        assert!(close(smooth(0.5), 0.5, 1e-9));

        for points in [EMPHASIZED_DECELERATE, EMPHASIZED_ACCELERATE] {
            assert!(close(cubic_bezier(points, 0.0), 0.0, 1e-6));
            assert!(close(cubic_bezier(points, 1.0), 1.0, 1e-6));
        }

        // L'entrée a fait l'essentiel du chemin à mi-temps ; la sortie à peine.
        assert!(cubic_bezier(EMPHASIZED_DECELERATE, 0.5) > 0.9);
        assert!(cubic_bezier(EMPHASIZED_ACCELERATE, 0.5) < 0.25);
    }

    #[test]
    fn curves_never_go_back_in_time() {
        for points in [
            EMPHASIZED_DECELERATE,
            EMPHASIZED_ACCELERATE,
            [0.25, 0.1, 0.25, 1.0],
        ] {
            let values: Vec<f64> = (0..=100)
                .map(|i| cubic_bezier(points, i as f64 / 100.0))
                .collect();
            assert!(values.windows(2).all(|w| w[1] >= w[0] - 1e-9), "{points:?}");
        }
        assert!(check_bezier([1.2, 0.0, 0.5, 1.0]).is_err());
        assert!(check_bezier(EMPHASIZED_DECELERATE).is_ok());
    }

    #[test]
    fn the_spring_overshoots_then_settles_at_one() {
        let values: Vec<f64> = (0..=200).map(|i| spring(i as f64 / 200.0)).collect();
        let peak = values.iter().copied().fold(0.0, f64::max);

        assert!(peak > 1.05 && peak < 1.25, "{peak}");
        assert!(close(spring(0.999), 1.0, 0.01));
        assert_eq!((spring(0.0), spring(1.0), spring(3.0)), (0.0, 1.0, 1.0));
        assert!(values[150..].iter().all(|v| close(*v, 1.0, 0.03)));
    }
}
