//! Vrais instruments : les notes sont jouées par une banque d'échantillons (SoundFont),
//! installée à part avec `scripts/fetch-instruments.ps1`.

use std::{
    collections::HashMap,
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use super::{instruments::Voice, samples, Rng, RATE};
use crate::{Error, Result};

/// Canal des percussions, selon la norme General MIDI.
const DRUMS: i32 = 9;

/// Forces de frappe : une même note ne sonne jamais deux fois pareil.
const VELOCITIES: [i32; 3] = [86, 98, 110];

/// Une note qui résonne plus longtemps que ça est coupée en douceur.
const TAIL: f32 = 1.2;

/// Là où une voix se trouve dans la banque.
enum Place {
    Program(i32),
    Drum(i32),
}

fn place(voice: Voice) -> Option<Place> {
    Some(match voice {
        Voice::Keys => Place::Program(4),
        Voice::Pluck => Place::Program(25),
        Voice::Pad => Place::Program(49),
        Voice::Bass => Place::Program(33),
        Voice::Bell => Place::Program(11),
        Voice::Guitar => Place::Program(27),
        Voice::MutedGuitar => Place::Program(28),
        Voice::Marimba => Place::Program(12),
        Voice::Brass => Place::Program(61),

        Voice::Kick => Place::Drum(36),
        Voice::Snare => Place::Drum(38),
        Voice::Rim => Place::Drum(37),
        Voice::Clap => Place::Drum(39),
        Voice::Hat => Place::Drum(42),
        Voice::OpenHat => Place::Drum(46),
        Voice::Shaker => Place::Drum(82),
        Voice::CongaMute => Place::Drum(62),
        Voice::CongaHigh => Place::Drum(63),
        Voice::CongaLow => Place::Drum(64),
        Voice::Tom => Place::Drum(45),

        // Ceux-là sont électroniques d'origine.
        Voice::Arp | Voice::LogDrum => return None,
    })
}

/// Fichier de la banque, s'il est installé dans l'un des dossiers.
pub fn find(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join("instruments").join("instruments.sf2"))
        .find(|file| file.is_file())
}

pub struct Sampler {
    synth: Synthesizer,
    notes: HashMap<(Voice, i32, usize, i32), Rc<[f32]>>,

    /// Ce qui ramène chaque voix au niveau de sa version synthétique : l'équilibre entre
    /// les instruments ne s'écrit qu'une fois.
    levels: HashMap<Voice, f32>,
}

impl Sampler {
    pub fn load(file: &Path) -> Result<Self> {
        let unreadable =
            |error: String| Error::invalid(format!("instruments illisibles : {error}"));

        let mut reader = BufReader::new(File::open(file)?);
        let font = SoundFont::new(&mut reader).map_err(|e| unreadable(e.to_string()))?;

        let mut settings = SynthesizerSettings::new(RATE as i32);
        settings.enable_reverb_and_chorus = false;
        let synth =
            Synthesizer::new(&Arc::new(font), &settings).map_err(|e| unreadable(e.to_string()))?;

        Ok(Self {
            synth,
            notes: HashMap::new(),
            levels: HashMap::new(),
        })
    }

    /// La note, ou rien si la banque n'a pas cette voix.
    pub fn play(
        &mut self,
        voice: Voice,
        note: f32,
        length: f32,
        rng: &mut Rng,
    ) -> Option<Rc<[f32]>> {
        let place = place(voice)?;
        let (channel, key) = match place {
            Place::Program(program) => {
                self.synth.process_midi_message(0, 0xC0, program, 0);
                (0, note.round() as i32)
            }
            Place::Drum(key) => (DRUMS, key),
        };

        let velocity = rng.pick(&VELOCITIES);
        let held = match channel {
            DRUMS => 0.0,
            _ => length,
        };

        let name = (voice, key, samples(held), velocity);
        if let Some(known) = self.notes.get(&name) {
            return Some(Rc::clone(known));
        }

        let level = self.level(voice, channel, key)?;
        let mut sound = self.record(channel, key, held, velocity);
        for value in &mut sound {
            *value *= level;
        }

        let sound: Rc<[f32]> = sound.into();
        self.notes.insert(name, Rc::clone(&sound));
        Some(sound)
    }

    fn level(&mut self, voice: Voice, channel: i32, key: i32) -> Option<f32> {
        if let Some(level) = self.levels.get(&voice) {
            return Some(*level);
        }

        let real = power(&self.record(channel, key, 0.5, VELOCITIES[1]));
        let wanted = power(&voice.play(key as f32, 0.5, &mut Rng::new(1)));
        if real <= 0.0 {
            return None;
        }

        let level = (wanted / real).sqrt();
        self.levels.insert(voice, level);
        Some(level)
    }

    /// Joue une note seule, jusqu'à ce qu'elle s'éteigne.
    fn record(&mut self, channel: i32, key: i32, held: f32, velocity: i32) -> Vec<f32> {
        self.synth.note_off_all(true);
        self.synth.note_on(channel, key, velocity);

        let (held, tail) = (samples(held), samples(TAIL));
        let mut left = vec![0.0; held + tail];
        let mut right = vec![0.0; held + tail];

        self.synth.render(&mut left[..held], &mut right[..held]);
        if channel != DRUMS {
            self.synth.note_off(channel, key);
        }
        self.synth.render(&mut left[held..], &mut right[held..]);

        let fade = samples(0.3);
        let total = held + tail;
        let mut sound: Vec<f32> = left
            .iter()
            .zip(&right)
            .enumerate()
            .map(|(i, (l, r))| (l + r) / 2.0 * ((total - i) as f32 / fade as f32).min(1.0))
            .collect();

        let end = sound.iter().rposition(|v| v.abs() > 1e-5).unwrap_or(0);
        sound.truncate(end + 1);
        sound
    }
}

/// Puissance au début de la note, là où l'oreille en juge la force.
fn power(sound: &[f32]) -> f32 {
    let start = &sound[..sound.len().min(samples(0.25))];
    start.iter().map(|v| v * v).sum::<f32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ignoré sans la banque.
    #[test]
    fn every_voice_is_in_the_bank() {
        let binaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
        let Some(file) = find(&[binaries]) else {
            eprintln!("instruments absents : test ignoré");
            return;
        };

        let mut sampler = Sampler::load(&file).unwrap();
        let mut rng = Rng::new(3);

        for voice in [
            Voice::Keys,
            Voice::Pluck,
            Voice::Pad,
            Voice::Bass,
            Voice::Bell,
            Voice::Guitar,
            Voice::MutedGuitar,
            Voice::Marimba,
            Voice::Brass,
            Voice::Kick,
            Voice::Snare,
            Voice::Rim,
            Voice::Clap,
            Voice::Hat,
            Voice::OpenHat,
            Voice::Shaker,
            Voice::CongaHigh,
            Voice::CongaLow,
            Voice::CongaMute,
            Voice::Tom,
        ] {
            let sound = sampler.play(voice, 52.0, 0.4, &mut rng);
            let peak = sound
                .unwrap_or_else(|| panic!("{voice:?} manque"))
                .iter()
                .fold(0.0f32, |max, v| max.max(v.abs()));

            assert!((0.05..8.0).contains(&peak), "{voice:?} : {peak}");
        }
    }
}
