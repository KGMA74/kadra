//! Découpe d'un son en passages courts, aux endroits les plus calmes.
//!
//! whisper lit par fenêtres de 30 s et saute parfois la fin de l'une d'elles, soit dix
//! secondes de paroles perdues sans prévenir. Un passage tient dans une seule fenêtre.

use crate::{Error, Result};

const RATE: usize = 16_000;

/// Durée d'un passage, en échantillons.
const SHORTEST: usize = 10 * RATE;
const LONGEST: usize = 25 * RATE;

/// Pas de mesure du niveau, et durée sur laquelle il doit rester bas.
const STEP: usize = RATE / 50;
const CALM: usize = 12;

/// Niveau moyen sous lequel il n'y a rien à transcrire. whisper y inventerait des mots.
const SILENCE: f64 = 100.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    /// Secondes depuis le début du son.
    pub start: f64,
    pub samples: Vec<i16>,
}

/// Passages sonores d'un WAV 16 kHz mono 16 bits.
pub fn split(wav: &[u8]) -> Result<Vec<Passage>> {
    let samples = samples(wav).ok_or_else(|| Error::Whisper("son illisible".into()))?;
    let levels: Vec<f64> = samples.chunks(STEP).map(energy).collect();

    let mut passages = Vec::new();
    let mut from = 0;

    while from < samples.len() {
        let to = if samples.len() - from <= LONGEST {
            samples.len()
        } else {
            calmest(&levels, from + SHORTEST, from + LONGEST)
        };

        let loud = levels[from / STEP..to.div_ceil(STEP)]
            .iter()
            .any(|level| *level > SILENCE * SILENCE);

        if loud {
            passages.push(Passage {
                start: from as f64 / RATE as f64,
                samples: samples[from..to].to_vec(),
            });
        }

        from = to;
    }

    Ok(passages)
}

/// Milieu de l'endroit le plus calme entre deux échantillons.
fn calmest(levels: &[f64], from: usize, to: usize) -> usize {
    let windows = levels[from / STEP..to / STEP].windows(CALM).enumerate();
    let quiet = windows
        .map(|(i, window)| (i, window.iter().sum::<f64>()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(i, _)| i);

    (from / STEP + quiet + CALM / 2) * STEP
}

fn energy(samples: &[i16]) -> f64 {
    let sum: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
    sum / samples.len().max(1) as f64
}

/// Échantillons du bloc « data ».
fn samples(wav: &[u8]) -> Option<Vec<i16>> {
    if wav.get(..4)? != b"RIFF" || wav.get(8..12)? != b"WAVE" {
        return None;
    }

    let mut at = 12;
    loop {
        let name = wav.get(at..at + 4)?;
        let size = u32::from_le_bytes(wav.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let body = at + 8;

        if name == b"data" {
            let end = body.saturating_add(size).min(wav.len());
            return Some(
                wav[body..end]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]))
                    .collect(),
            );
        }

        // Les blocs sont alignés sur deux octets.
        at = body.checked_add(size)?.checked_add(size % 2)?;
    }
}

/// Fichier WAV 16 kHz mono 16 bits.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let size = (samples.len() * 2) as u32;
    let rate = RATE as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);

    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2_u16.to_le_bytes());
    out.extend(16_u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Son continu, coupé de silences.
    fn sound(seconds: usize, silences: &[(f64, f64)]) -> Vec<i16> {
        (0..seconds * RATE)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                let quiet = silences.iter().any(|(from, to)| t >= *from && t < *to);

                if quiet {
                    0
                } else {
                    ((t * 1400.0).sin() * 9000.0) as i16
                }
            })
            .collect()
    }

    #[test]
    fn cuts_at_pauses_and_loses_nothing() {
        let sound = sound(60, &[(5.0, 5.5), (21.0, 21.6), (40.0, 40.5)]);
        let passages = split(&wav(&sound)).unwrap();

        let starts: Vec<f64> = passages.iter().map(|p| p.start).collect();
        assert_eq!(starts.len(), 3);
        assert!((21.0..21.6).contains(&starts[1]), "{starts:?}");
        assert!((40.0..40.5).contains(&starts[2]), "{starts:?}");

        let all: Vec<i16> = passages.iter().flat_map(|p| p.samples.clone()).collect();
        assert_eq!(all, sound);
        assert!(passages.iter().all(|p| p.samples.len() <= LONGEST));
    }

    #[test]
    fn skips_silence_and_refuses_anything_else() {
        assert!(split(&wav(&sound(40, &[(0.0, 40.0)]))).unwrap().is_empty());
        assert!(split(&wav(&[])).unwrap().is_empty());
        assert_eq!(split(&wav(&sound(3, &[]))).unwrap().len(), 1);

        // Sans pause, on coupe quand même.
        assert!(split(&wav(&sound(90, &[]))).unwrap().len() >= 4);
        assert!(split(b"RIFF").is_err());
        assert!(split(b"ID3 pas un wav du tout").is_err());
    }
}
