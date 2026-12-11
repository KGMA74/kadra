//! Nettoyage de la voix : retire le bruit de fond, puis ffmpeg la met en valeur.
//!
//! Filtre de Wiener « decision-directed » dont le bruit est estimé par les niveaux les
//! plus bas de chaque fréquence, sur une fenêtre glissante : il suit un bruit qui varie,
//! ce que `afftdn` fait mal.

use std::path::Path;

use rustfft::{num_complex::Complex32, FftPlanner};

use crate::{Error, Result};

pub const SAMPLE_RATE: u32 = 48_000;
/// Au-delà, l'analyse prendrait trop de mémoire.
pub const MAX_DURATION: f64 = 1800.0;
/// Fin du nom des fichiers nettoyés.
pub const SUFFIX: &str = "-nettoyee";

/// Mise en valeur : voix moins sourde, sifflantes adoucies, niveau régulier.
pub const POLISH: &str = "highpass=f=100,equalizer=f=280:t=q:w=1.1:g=-2,\
    equalizer=f=3400:t=q:w=1:g=3,highshelf=f=8000:g=1.5,deesser=i=0.3,\
    agate=threshold=0.012:ratio=2.5:range=0.2:attack=6:release=180:knee=4,\
    acompressor=threshold=-24dB:ratio=2.5:attack=8:release=140:makeup=1.5,\
    loudnorm=I=-15:TP=-1.5:LRA=6";

const FRAME: usize = 2048;
const HOP: usize = FRAME / 4;
const BINS: usize = FRAME / 2 + 1;
/// Une trame sur quatre sert à estimer le bruit, sur ±1,3 s, tous les 12 pas.
const ROW_STEP: usize = 4;
const ANCHOR_STEP: usize = 12;
const REACH: usize = (SAMPLE_RATE as usize * 13 / 10) / HOP / ROW_STEP;
const LOW_QUANTILE: f32 = 0.14;
/// Les niveaux bas sous-estiment le bruit moyen.
const BIAS: f32 = 1.75;
/// Le bruit est réduit de 20 dB, pas supprimé : le silence total s'entendrait.
const FLOOR: f32 = 0.1;
/// Niveau visé pour la parole, celui qu'attend [`POLISH`].
const SPEECH_LEVEL: f32 = 0.09;

/// Nettoie un fichier brut (mono, f32, [`SAMPLE_RATE`]).
pub fn denoise_file(source: &Path, target: &Path, tick: impl FnMut(f64) -> bool) -> Result<()> {
    let samples: Vec<f32> = std::fs::read(source)?
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();

    if samples.is_empty() {
        return Err(Error::invalid("ce média n'a pas de son"));
    }

    let mut clean = denoise(&samples, tick).ok_or(Error::Cancelled)?;
    level(&mut clean);
    let bytes: Vec<u8> = clean.iter().flat_map(|s| s.to_le_bytes()).collect();
    std::fs::write(target, bytes)?;

    Ok(())
}

/// `tick` reçoit la progression (0..1) et retourne faux pour abandonner.
fn denoise(samples: &[f32], mut tick: impl FnMut(f64) -> bool) -> Option<Vec<f32>> {
    let mut planner = FftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(FRAME);
    let inverse = planner.plan_fft_inverse(FRAME);
    let window: Vec<f32> = (0..FRAME)
        .map(|i| (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos()).sqrt())
        .collect();

    let frames = samples.len() / HOP + 4;
    let mut buffer = vec![Complex32::default(); FRAME];
    // La trame `t` commence trois pas avant `t * HOP`, pour couvrir aussi le début.
    let load = |t: usize, buffer: &mut [Complex32]| {
        for (i, value) in buffer.iter_mut().enumerate() {
            let sample = (t * HOP + i)
                .checked_sub(3 * HOP)
                .and_then(|at| samples.get(at))
                .copied()
                .unwrap_or(0.0);

            *value = Complex32::new(sample * window[i], 0.0);
        }
    };

    let mut smooth = vec![0.0_f32; BINS];
    let mut rows: Vec<f32> = Vec::with_capacity((frames / ROW_STEP + 1) * BINS);

    for t in 0..frames {
        load(t, &mut buffer);
        forward.process(&mut buffer);
        let keep = if t == 0 { 0.0 } else { 0.7 };

        for (s, value) in smooth.iter_mut().zip(&buffer) {
            *s = keep * *s + (1.0 - keep) * (value.norm_sqr() + 1e-12);
        }

        if t % ROW_STEP == 0 {
            rows.extend_from_slice(&smooth);
        }

        if t % 64 == 0 && !tick(0.3 * t as f64 / frames as f64) {
            return None;
        }
    }

    let anchors = noise_levels(&rows, frames, &mut tick)?;
    drop(rows);

    let mut output = vec![0.0_f32; (frames + 4) * HOP];
    let mut previous = vec![1.0_f32; BINS];
    let mut gains = vec![0.0_f32; BINS];

    for t in 0..frames {
        load(t, &mut buffer);
        forward.process(&mut buffer);
        let last = anchors.len() - 1;
        let before = &anchors[(t / ANCHOR_STEP).min(last)];
        let after = &anchors[(t / ANCHOR_STEP + 1).min(last)];
        let mix = (t % ANCHOR_STEP) as f32 / ANCHOR_STEP as f32;

        for k in 0..BINS {
            let noise = before[k] * (1.0 - mix) + after[k] * mix;
            let ratio = (buffer[k].norm_sqr() + 1e-12) / noise;
            let signal = (0.94 * previous[k] + 0.06 * (ratio - 1.0).max(0.0)).max(0.003);
            let gain = signal / (1.0 + signal);
            gains[k] = gain.max(FLOOR);
            previous[k] = (gain * gain * ratio).min(1e4);
        }

        for k in 0..BINS {
            let (left, right) = (gains[k.saturating_sub(1)], gains[(k + 1).min(BINS - 1)]);
            let value = buffer[k] * ((left + 2.0 * gains[k] + right) / 4.0);
            buffer[k] = value;

            if k > 0 && k < FRAME / 2 {
                buffer[FRAME - k] = value.conj();
            }
        }

        inverse.process(&mut buffer);
        // Quatre trames se recouvrent (somme des fenêtres : 2).
        for (i, value) in buffer.iter().enumerate() {
            output[t * HOP + i] += value.re * window[i] / (2 * FRAME) as f32;
        }

        if t % 64 == 0 && !tick(0.6 + 0.4 * t as f64 / frames as f64) {
            return None;
        }
    }

    Some(output[3 * HOP..3 * HOP + samples.len()].to_vec())
}

/// Niveau du bruit par fréquence, tous les [`ANCHOR_STEP`] pas.
fn noise_levels(
    rows: &[f32],
    frames: usize,
    tick: &mut impl FnMut(f64) -> bool,
) -> Option<Vec<Vec<f32>>> {
    let count = rows.len() / BINS;
    let mut anchors = Vec::with_capacity(frames / ANCHOR_STEP + 1);
    let mut values = Vec::new();

    for t in (0..frames).step_by(ANCHOR_STEP) {
        let center = t / ROW_STEP;
        let range = center.saturating_sub(REACH)..(center + REACH).min(count);
        let raw: Vec<f32> = (0..BINS)
            .map(|k| {
                values.clear();
                values.extend(range.clone().map(|row| rows[row * BINS + k]));
                let rank = (values.len() as f32 * LOW_QUANTILE) as usize;
                BIAS * *values.select_nth_unstable_by(rank, f32::total_cmp).1
            })
            .collect();

        // Lissé entre fréquences voisines, contre les gazouillis.
        anchors.push(
            (0..BINS)
                .map(|k| {
                    let near = &raw[k.saturating_sub(2)..(k + 3).min(BINS)];
                    near.iter().sum::<f32>() / near.len() as f32
                })
                .collect(),
        );

        if !tick(0.3 + 0.3 * t as f64 / frames as f64) {
            return None;
        }
    }

    Some(anchors)
}

/// Amène la parole (les passages les plus forts) à [`SPEECH_LEVEL`].
fn level(samples: &mut [f32]) {
    let mut powers: Vec<f32> = samples
        .chunks(SAMPLE_RATE as usize / 20)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();

    powers.sort_by(f32::total_cmp);
    let speech = powers.get(powers.len() * 9 / 10).copied().unwrap_or(0.0);

    if speech > 1e-5 {
        let gain = (SPEECH_LEVEL / speech).min(30.0);
        samples.iter_mut().for_each(|s| *s *= gain);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = SAMPLE_RATE as usize;

    /// Deux secondes : « syllabes » de 440 Hz, muettes une fois sur deux, plus du bruit.
    fn noisy(noise: f32) -> Vec<f32> {
        let mut seed = 1_u32;
        (0..RATE * 2)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let random = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;

                let voice = if (i / (RATE / 4)).is_multiple_of(2) {
                    0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin()
                } else {
                    0.0
                };

                voice + noise * random
            })
            .collect()
    }

    /// Niveau en dB au milieu du `n`-ième quart de seconde.
    fn db(samples: &[f32], n: usize) -> f32 {
        let part = &samples[n * RATE / 4 + RATE / 12..(n + 1) * RATE / 4 - RATE / 12];
        10.0 * (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).log10()
    }

    #[test]
    fn lowers_noise_and_keeps_the_voice() {
        let before = noisy(0.05);
        let after = denoise(&before, |_| true).unwrap();
        assert_eq!(after.len(), before.len());

        for n in [2, 4] {
            let change = db(&after, n) - db(&before, n);
            assert!(change.abs() < 1.5, "voix : {change} dB");
        }

        for n in [3, 5] {
            let change = db(&after, n) - db(&before, n);
            assert!(change < -12.0, "bruit : {change} dB");
        }
    }

    #[test]
    fn leaves_a_clean_voice_alone() {
        let before = noisy(0.0);
        let after = denoise(&before, |_| true).unwrap();
        let error: f32 = before
            .iter()
            .zip(&after)
            .skip(RATE / 2)
            .take(RATE)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>()
            / RATE as f32;
        assert!(error.sqrt() < 0.02, "{}", error.sqrt());
    }

    #[test]
    fn short_or_silent_sounds_and_cancellation() {
        assert_eq!(denoise(&[0.1; 10], |_| true).unwrap().len(), 10);
        let mut silent = denoise(&vec![0.0; RATE], |_| true).unwrap();
        level(&mut silent);
        assert!(silent.iter().all(|s| s.abs() < 1e-6));
        assert!(denoise(&noisy(0.1), |progress| progress < 0.5).is_none());
        let mut quiet: Vec<f32> = noisy(0.0).iter().map(|s| s * 0.05).collect();
        level(&mut quiet);
        assert!(db(&quiet, 2) > -25.0);
    }
}
