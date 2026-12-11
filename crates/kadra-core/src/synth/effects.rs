//! Bruitages courts, pour souligner une coupe, un titre, un chiffre.

use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use super::{pitch, samples, time, Filter, Osc, Rng, Stereo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Souffle qui traverse l'image.
    Whoosh,
    Pop,
    /// Clochette claire.
    Ding,
    /// Impact grave.
    Boom,
    /// Montée de tension, qui s'arrête net.
    Rise,
    Click,
    /// Image qui se dérègle.
    Glitch,
    /// Pièce de jeu vidéo.
    Coin,
}

impl Effect {
    pub const ALL: [Self; 8] = [
        Self::Whoosh,
        Self::Pop,
        Self::Ding,
        Self::Boom,
        Self::Rise,
        Self::Click,
        Self::Glitch,
        Self::Coin,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Whoosh => "souffle",
            Self::Pop => "pop",
            Self::Ding => "clochette",
            Self::Boom => "boum",
            Self::Rise => "montee",
            Self::Click => "clic",
            Self::Glitch => "bug",
            Self::Coin => "piece",
        }
    }

    pub fn render(self) -> Stereo {
        let mut rng = Rng::new(self as u64 + 11);
        match self {
            Self::Whoosh => whoosh(&mut rng),
            Self::Pop => mono(0.18, pop(&mut rng)),
            Self::Ding => ding(),
            Self::Boom => mono(2.2, boom(&mut rng)),
            Self::Rise => mono(2.6, rise(&mut rng)),
            Self::Click => mono(0.06, click(&mut rng)),
            Self::Glitch => mono(0.7, glitch(&mut rng)),
            Self::Coin => mono(0.5, coin()),
        }
    }
}

fn mono(seconds: f32, sound: Vec<f32>) -> Stereo {
    let mut out = Stereo::new(seconds);
    out.add(0.0, &sound, 1.0, 0.0);
    out
}

/// Bruit filtré dont la hauteur monte puis redescend, de gauche à droite.
fn whoosh(rng: &mut Rng) -> Stereo {
    let length = 1.0;
    let mut out = Stereo::new(length);
    let mut filter = Filter::new();

    for i in 0..out.len() {
        let p = time(i) / length;
        let level = (PI * p).sin().powi(2);
        let cutoff = 300.0 + 2600.0 * (PI * p.powf(0.8)).sin();
        let (_, band, _) = filter.run(rng.noise(), cutoff, 1.4);

        let angle = (p * 0.9 + 0.05) * PI / 2.0;
        out.left[i] = band * level * angle.cos();
        out.right[i] = band * level * angle.sin();
    }

    out
}

fn pop(rng: &mut Rng) -> Vec<f32> {
    let mut osc = Osc::new();
    (0..samples(0.18))
        .map(|i| {
            let t = time(i);
            let frequency = 200.0 + 900.0 * (-t / 0.012).exp();
            let click = if t < 0.003 { rng.noise() * 0.4 } else { 0.0 };
            (osc.sine(frequency) + click) * (-t / 0.04).exp()
        })
        .collect()
}

/// Cloche : des partiels inharmoniques qui s'éteignent chacun à son rythme.
fn ding() -> Stereo {
    let base = pitch(88.0);
    let partials = [
        (1.0, 1.0, 1.6),
        (2.76, 0.5, 0.6),
        (5.4, 0.25, 0.3),
        (8.93, 0.12, 0.15),
    ];
    let mut oscs: Vec<Osc> = partials.iter().map(|_| Osc::new()).collect();

    let sound: Vec<f32> = (0..samples(3.2))
        .map(|i| {
            let t = time(i);
            let attack = (t / 0.002).min(1.0) * ((3.2 - t) / 0.4).min(1.0);
            partials
                .iter()
                .zip(&mut oscs)
                .map(|((ratio, gain, decay), osc)| {
                    osc.sine(base * ratio) * gain * (-t / decay).exp()
                })
                .sum::<f32>()
                * attack
        })
        .collect();

    let mut out = mono(3.6, sound);
    let wet = out.reverb(0.6, 0.4);
    out.mix(&wet, 0.35);
    out
}

/// Impact : une note grave qui plonge, et un souffle étouffé.
fn boom(rng: &mut Rng) -> Vec<f32> {
    let mut osc = Osc::new();
    let mut filter = Filter::new();

    (0..samples(2.2))
        .map(|i| {
            let t = time(i);
            let frequency = 32.0 + 90.0 * (-t / 0.25).exp();
            let body = osc.sine(frequency) * (-t / 0.9).exp();
            let (low, _, _) = filter.run(rng.noise(), 900.0 * (-t / 0.3).exp() + 80.0, 0.7);
            let crack = low * (-t / 0.35).exp() * 1.5;
            ((body + crack) * 1.6).tanh()
        })
        .collect()
}

/// Montée : du bruit de plus en plus aigu et une note qui grimpe.
fn rise(rng: &mut Rng) -> Vec<f32> {
    let length = 2.6;
    let (mut a, mut b) = (Osc::new(), Osc::new());
    let mut filter = Filter::new();

    (0..samples(length))
        .map(|i| {
            let p = time(i) / length;
            let frequency = 110.0 * 2f32.powf(p * 3.0);
            let tone = (a.saw(frequency) + b.saw(frequency * 1.007)) * 0.3;
            let (_, _, high) = filter.run(rng.noise(), 200.0 + 6000.0 * p * p, 0.8);
            let level = p.powf(1.8);
            let tremolo = 1.0 - 0.3 * (0.5 + 0.5 * (p * p * 60.0).sin());
            (tone + high * 0.6) * level * tremolo
        })
        .collect()
}

fn click(rng: &mut Rng) -> Vec<f32> {
    let mut filter = Filter::new();
    (0..samples(0.06))
        .map(|i| {
            let t = time(i);
            let (_, band, _) = filter.run(rng.noise(), 3200.0, 3.0);
            band * (-t / 0.006).exp() * 3.0
        })
        .collect()
}

/// Morceaux d'ondes carrées au hasard, hachés et appauvris.
fn glitch(rng: &mut Rng) -> Vec<f32> {
    let mut out = Vec::new();
    let mut osc = Osc::new();

    while out.len() < samples(0.7) {
        let length = samples(0.02 + rng.unit() * 0.07);
        let frequency = 80.0 + rng.unit() * 1800.0;
        let silent = rng.unit() < 0.2;
        let steps = 2.0 + (rng.unit() * 6.0).floor();

        for _ in 0..length {
            let value = osc.square(frequency, 0.5) * 0.6 + rng.noise() * 0.15;
            let crushed = (value * steps).round() / steps;
            out.push(if silent { 0.0 } else { crushed });
        }
    }

    out.truncate(samples(0.7));
    out
}

/// Deux notes de console : si, puis mi.
fn coin() -> Vec<f32> {
    let mut osc = Osc::new();
    (0..samples(0.5))
        .map(|i| {
            let t = time(i);
            let (note, since) = if t < 0.08 {
                (83.0, t)
            } else {
                (88.0, t - 0.08)
            };
            osc.square(pitch(note), 0.5) * 0.5 * (-since / 0.18).exp()
        })
        .collect()
}
