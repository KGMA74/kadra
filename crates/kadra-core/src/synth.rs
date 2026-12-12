//! Sons fabriqués sur place : bruitages et musiques originales, libres de droits.

use std::{
    f32::consts::{PI, TAU},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

mod band;
mod effects;
mod instruments;
mod local;
mod music;
mod sampler;

pub use effects::Effect;
pub use music::Style;
pub use sampler::find as find_instruments;

use sampler::Sampler;

pub const RATE: u32 = 48_000;
const RATE_F: f32 = RATE as f32;

/// Durée d'une musique, en secondes.
pub const MUSIC_RANGE: std::ops::RangeInclusive<f64> = 5.0..=300.0;

/// Son à fabriquer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Sound {
    Effect {
        effect: Effect,
    },
    Music {
        style: Style,
        duration: f64,
        seed: u64,
    },
}

impl Sound {
    /// Nom du fichier, sans extension.
    pub fn name(&self) -> String {
        match self {
            Self::Effect { effect } => format!("bruitage-{}", effect.slug()),
            Self::Music { style, .. } => format!("musique-{}", style.slug()),
        }
    }

    /// Fichier WAV, 48 kHz stéréo. `instruments` : banque d'échantillons pour les
    /// musiques ; sans elle, tout est synthétisé.
    pub fn render(&self, instruments: Option<&Path>) -> Result<Vec<u8>> {
        let mut out = match *self {
            Self::Effect { effect } => effect.render(),
            Self::Music {
                style,
                duration,
                seed,
            } => {
                if !MUSIC_RANGE.contains(&duration) {
                    return Err(Error::invalid("une musique dure de 5 à 300 secondes"));
                }

                let sampler = instruments.and_then(|file| {
                    Sampler::load(file)
                        .inspect_err(|error| tracing::warn!(%error, "instruments de synthèse"))
                        .ok()
                });

                style.render(duration as f32, seed, sampler)
            }
        };

        out.finish(0.89);
        Ok(out.wav())
    }
}

/// Hasard reproductible : une même graine donne le même son.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// De 0 à 1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// De −1 à 1.
    pub fn noise(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next_u64() % items.len() as u64) as usize]
    }
}

/// Son stéréo en cours de fabrication.
pub struct Stereo {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Stereo {
    pub fn new(seconds: f32) -> Self {
        let len = (seconds * RATE_F) as usize;
        Self {
            left: vec![0.0; len],
            right: vec![0.0; len],
        }
    }

    pub fn len(&self) -> usize {
        self.left.len()
    }

    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    /// Ajoute un son mono à `at` secondes ; `pan` de −1 (gauche) à 1.
    pub fn add(&mut self, at: f32, mono: &[f32], gain: f32, pan: f32) {
        let start = (at * RATE_F) as usize;
        let angle = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        let (left, right) = (angle.cos() * gain, angle.sin() * gain);

        for (i, value) in mono.iter().enumerate() {
            let Some(index) = start.checked_add(i).filter(|i| *i < self.len()) else {
                break;
            };

            self.left[index] += value * left;
            self.right[index] += value * right;
        }
    }

    /// Ajoute un autre son stéréo, plus ou moins fort.
    pub fn mix(&mut self, other: &Self, gain: f32) {
        for (out, value) in self.left.iter_mut().zip(&other.left) {
            *out += value * gain;
        }

        for (out, value) in self.right.iter_mut().zip(&other.right) {
            *out += value * gain;
        }
    }

    /// Réverbération : quatre échos qui s'entretiennent, puis deux qui diffusent.
    pub fn reverb(&self, size: f32, damping: f32) -> Self {
        let mut wet = Self {
            left: self.left.clone(),
            right: self.right.clone(),
        };

        for (channel, spread) in [(&mut wet.left, 0usize), (&mut wet.right, 23)] {
            let dry = channel.clone();
            let mut sum = vec![0.0; dry.len()];

            for delay in [1557, 1617, 1491, 1422] {
                let mut comb = Comb::new(delay + spread, 0.7 + 0.28 * size, damping);
                for (out, value) in sum.iter_mut().zip(&dry) {
                    *out += comb.run(*value) * 0.25;
                }
            }

            for delay in [556, 441] {
                let mut line = vec![0.0; delay + spread];
                let mut index = 0;
                for value in &mut sum {
                    let delayed = line[index];
                    line[index] = *value + delayed * 0.5;
                    *value = delayed - *value * 0.5;
                    index = (index + 1) % line.len();
                }
            }

            *channel = sum;
        }

        wet
    }

    /// Fondu de fin et niveau final : crête à `peak`, sans dépasser un volume moyen
    /// de −14 dB (une onde carrée à pleine crête serait assourdissante).
    pub fn finish(&mut self, peak: f32) {
        let fade = (0.01 * RATE_F) as usize;
        let len = self.len();
        for channel in [&mut self.left, &mut self.right] {
            for i in 0..fade.min(len) {
                channel[len - 1 - i] *= i as f32 / fade as f32;
            }
        }

        let loudest = self
            .left
            .iter()
            .chain(&self.right)
            .fold(0.0f32, |max, v| max.max(v.abs()));

        let power = self
            .left
            .iter()
            .chain(&self.right)
            .map(|v| v * v)
            .sum::<f32>()
            / (2 * len.max(1)) as f32;
        let rms = power.sqrt();

        if loudest > 0.0 {
            let gain = (peak / loudest).min(0.2 / rms);
            for value in self.left.iter_mut().chain(&mut self.right) {
                *value *= gain;
            }
        }
    }

    /// Fichier WAV 16 bits.
    pub fn wav(&self) -> Vec<u8> {
        let data = (self.len() * 4) as u32;
        let mut out = Vec::with_capacity(44 + data as usize);
        out.extend(b"RIFF");
        out.extend((36 + data).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(RATE.to_le_bytes());
        out.extend((RATE * 4).to_le_bytes());
        out.extend(4u16.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"data");
        out.extend(data.to_le_bytes());

        for (left, right) in self.left.iter().zip(&self.right) {
            for value in [left, right] {
                let sample = (value.clamp(-1.0, 1.0) * 32767.0) as i16;
                out.extend(sample.to_le_bytes());
            }
        }

        out
    }
}

struct Comb {
    line: Vec<f32>,
    index: usize,
    feedback: f32,
    damping: f32,
    last: f32,
}

impl Comb {
    fn new(delay: usize, feedback: f32, damping: f32) -> Self {
        Self {
            line: vec![0.0; delay],
            index: 0,
            feedback,
            damping,
            last: 0.0,
        }
    }

    fn run(&mut self, input: f32) -> f32 {
        let out = self.line[self.index];
        self.last = out * (1.0 - self.damping) + self.last * self.damping;
        self.line[self.index] = input + self.last * self.feedback;
        self.index = (self.index + 1) % self.line.len();
        out
    }
}

/// Filtre à variable d'état : passe-bas, passe-bande et passe-haut à la fois.
#[derive(Default)]
pub struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Retourne (passe-bas, passe-bande, passe-haut). `q` : de 0,5 (doux) à 10 (pointu).
    pub fn run(&mut self, input: f32, cutoff: f32, q: f32) -> (f32, f32, f32) {
        let f = 2.0 * (PI * cutoff.clamp(20.0, RATE_F / 6.0) / RATE_F).sin();
        let high = input - self.low - self.band / q;
        self.band += f * high;
        self.low += f * self.band;
        (self.low, self.band, high)
    }
}

/// Oscillateur qui suit une fréquence changeante.
#[derive(Default)]
pub struct Osc {
    phase: f32,
}

impl Osc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Avance d'un échantillon ; retourne la phase, de 0 à 1.
    pub fn step(&mut self, frequency: f32) -> f32 {
        let phase = self.phase;
        self.phase = (self.phase + frequency / RATE_F).fract();
        phase
    }

    pub fn sine(&mut self, frequency: f32) -> f32 {
        (self.step(frequency) * TAU).sin()
    }

    pub fn saw(&mut self, frequency: f32) -> f32 {
        self.step(frequency) * 2.0 - 1.0
    }

    pub fn square(&mut self, frequency: f32, duty: f32) -> f32 {
        if self.step(frequency) < duty {
            1.0
        } else {
            -1.0
        }
    }
}

/// Nombre d'échantillons de `seconds`.
pub fn samples(seconds: f32) -> usize {
    (seconds * RATE_F) as usize
}

/// Instant, en secondes, de l'échantillon `i`.
pub fn time(i: usize) -> f32 {
    i as f32 / RATE_F
}

/// Fréquence d'une note : 69 est le la à 440 Hz.
pub fn pitch(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_a_valid_wav() {
        let sounds = Effect::ALL
            .iter()
            .map(|effect| Sound::Effect { effect: *effect })
            .chain(Style::ALL.iter().map(|style| Sound::Music {
                style: *style,
                duration: 6.0,
                seed: 7,
            }));

        // Avec les vrais instruments aussi, s'ils sont installés.
        let binaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
        let bank = find_instruments(&[binaries]);

        for (sound, bank) in sounds.flat_map(|s| [(s, None), (s, bank.as_deref())]) {
            let wav = sound.render(bank).unwrap();
            assert_eq!(&wav[..4], b"RIFF", "{sound:?}");

            // Pas de silence, pas de saturation.
            let samples: Vec<i16> = wav[44..]
                .chunks(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect();
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((8_000..=29_500).contains(&peak), "{sound:?} : {peak}");
        }
    }

    #[test]
    fn same_seed_same_music() {
        let music = |seed| Sound::Music {
            style: Style::Chill,
            duration: 5.0,
            seed,
        };

        assert_eq!(
            music(1).render(None).unwrap(),
            music(1).render(None).unwrap()
        );
        assert_ne!(
            music(1).render(None).unwrap(),
            music(2).render(None).unwrap()
        );
        assert!(music(2).render(None).is_ok());

        let long = Sound::Music {
            style: Style::Chill,
            duration: 400.0,
            seed: 1,
        };
        assert!(long.render(None).is_err());
    }
}
