//! Musiques de fond : une grille d'accords tirée au hasard, jouée par quelques
//! instruments synthétiques selon un style.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use super::{pitch, samples, time, Filter, Osc, Rng, Stereo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Lo-fi posé : piano électrique, batterie feutrée, craquements de vinyle.
    Chill,
    /// Pop entraînante, quatre temps marqués.
    Upbeat,
    /// Arpèges électroniques, pour la tech et les explications.
    Tech,
    /// Nappes lentes sans batterie, pour un ton grave ou contemplatif.
    Ambient,
}

/// Accord : écart avec la tonique, en demi-tons, et mineur ou non.
type Chord = (i32, bool);

const MINOR: [[Chord; 4]; 4] = [
    [(0, true), (8, false), (3, false), (10, false)],
    [(0, true), (5, true), (8, false), (7, true)],
    [(0, true), (10, false), (8, false), (10, false)],
    [(0, true), (3, false), (10, false), (5, true)],
];

const MAJOR: [[Chord; 4]; 4] = [
    [(0, false), (7, false), (9, true), (5, false)],
    [(0, false), (9, true), (5, false), (7, false)],
    [(9, true), (5, false), (0, false), (7, false)],
    [(0, false), (5, false), (9, true), (7, false)],
];

impl Style {
    pub const ALL: [Self; 4] = [Self::Chill, Self::Upbeat, Self::Tech, Self::Ambient];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Chill => "calme",
            Self::Upbeat => "entrainante",
            Self::Tech => "tech",
            Self::Ambient => "ambiance",
        }
    }

    pub fn render(self, duration: f32, seed: u64) -> Stereo {
        let mut rng = Rng::new(seed);
        let tempo = match self {
            Self::Chill => 78.0,
            Self::Upbeat => 116.0,
            Self::Tech => 106.0,
            Self::Ambient => 64.0,
        } + rng.unit() * 8.0;

        let grid = match self {
            Self::Upbeat => rng.pick(&MAJOR),
            _ => rng.pick(&MINOR),
        };

        let song = Song {
            beat: 60.0 / tempo,
            tonic: 45 + (rng.next_u64() % 12) as i32,
            grid,
            bars: (duration / (240.0 / tempo)).ceil() as usize,
        };

        // Les dernières notes résonnent encore : on coupe après.
        let mut band = Band::new(duration + 4.0);
        match self {
            Self::Chill => chill(&song, &mut band, &mut rng),
            Self::Upbeat => upbeat(&song, &mut band, &mut rng),
            Self::Tech => tech(&song, &mut band, &mut rng),
            Self::Ambient => ambient(&song, &mut band, &mut rng),
        }

        let room = match self {
            Self::Ambient => 0.9,
            _ => 0.5,
        };

        band.finish(duration, room)
    }
}

struct Song {
    beat: f32,
    tonic: i32,
    grid: [Chord; 4],
    bars: usize,
}

impl Song {
    fn bar(&self) -> f32 {
        self.beat * 4.0
    }

    fn at(&self, bar: usize, beat: f32) -> f32 {
        bar as f32 * self.bar() + beat * self.beat
    }

    /// Notes de l'accord de la mesure, en numéros MIDI, à partir de `octave`.
    fn chord(&self, bar: usize, octave: i32, seventh: bool) -> Vec<f32> {
        let (root, minor) = self.grid[bar % 4];
        let third = if minor { 3 } else { 4 };
        let mut notes = vec![0, third, 7];
        if seventh {
            notes.push(if minor { 10 } else { 11 });
        }

        notes
            .iter()
            .map(|n| (self.tonic + root + n + octave * 12) as f32)
            .collect()
    }

    fn root(&self, bar: usize) -> f32 {
        (self.tonic + self.grid[bar % 4].0 - 12) as f32
    }

    /// La batterie attend la deuxième mesure, et se tait à la dernière.
    fn drums(&self, bar: usize) -> bool {
        bar > 0 && bar + 1 < self.bars
    }
}

/// Le son sec, et ce qui part dans la réverbération.
struct Band {
    dry: Stereo,
    send: Stereo,
}

impl Band {
    fn new(seconds: f32) -> Self {
        Self {
            dry: Stereo::new(seconds),
            send: Stereo::new(seconds),
        }
    }

    fn play(&mut self, at: f32, sound: &[f32], gain: f32, pan: f32, wet: f32) {
        self.dry.add(at, sound, gain, pan);
        if wet > 0.0 {
            self.send.add(at, sound, gain * wet, pan);
        }
    }

    fn finish(self, duration: f32, room: f32) -> Stereo {
        let mut out = self.dry;
        out.mix(&self.send.reverb(room, 0.45), 0.6);

        let len = samples(duration);
        let fade = samples((duration / 4.0).min(2.5));
        for channel in [&mut out.left, &mut out.right] {
            channel.truncate(len);
            for (i, value) in channel.iter_mut().enumerate() {
                let rise = (i as f32 / samples(0.05) as f32).min(1.0);
                let fall = ((len - i) as f32 / fade as f32).min(1.0);
                *value *= rise * fall;
            }
        }

        out
    }
}

// --- Styles -------------------------------------------------------------------

fn chill(song: &Song, band: &mut Band, rng: &mut Rng) {
    for bar in 0..song.bars {
        for (i, note) in song.chord(bar, 0, true).iter().enumerate() {
            let strum = i as f32 * 0.018;
            let gain = 0.16 + rng.unit() * 0.03;
            band.play(
                song.at(bar, 0.0) + strum,
                &keys(pitch(*note), song.bar() * 0.9),
                gain,
                -0.2,
                0.5,
            );
        }

        band.play(
            song.at(bar, 0.0),
            &bass(pitch(song.root(bar)), song.beat * 2.2),
            0.35,
            0.0,
            0.0,
        );
        band.play(
            song.at(bar, 2.5),
            &bass(pitch(song.root(bar)), song.beat * 1.3),
            0.3,
            0.0,
            0.0,
        );

        if song.drums(bar) {
            for beat in [0.0, 2.5] {
                band.play(song.at(bar, beat), &kick(), 0.55, 0.0, 0.0);
            }

            for beat in [1.0, 3.0] {
                band.play(song.at(bar, beat), &snare(rng), 0.22, 0.05, 0.3);
            }

            for eighth in 0..8 {
                let swing = if eighth % 2 == 1 { 0.09 } else { 0.0 };
                let gain = 0.06 + rng.unit() * 0.04;
                band.play(
                    song.at(bar, eighth as f32 / 2.0 + swing),
                    &hat(rng, 0.03),
                    gain,
                    0.3,
                    0.0,
                );
            }
        }
    }

    let length = band.dry.len();
    band.play(0.0, &vinyl(rng, length), 0.05, 0.0, 0.0);
}

fn upbeat(song: &Song, band: &mut Band, rng: &mut Rng) {
    for bar in 0..song.bars {
        for note in song.chord(bar, 0, false) {
            band.play(
                song.at(bar, 0.0),
                &pad(pitch(note), song.bar()),
                0.05,
                0.0,
                0.6,
            );

            for offbeat in [0.5, 1.5, 2.5, 3.5] {
                let pan = if offbeat < 2.0 { -0.35 } else { 0.35 };
                band.play(
                    song.at(bar, offbeat),
                    &pluck(pitch(note + 12.0), song.beat * 0.4),
                    0.09,
                    pan,
                    0.3,
                );
            }
        }

        for eighth in 0..8 {
            let octave = if eighth % 2 == 1 { 12.0 } else { 0.0 };
            let note = pitch(song.root(bar) + octave);
            band.play(
                song.at(bar, eighth as f32 / 2.0),
                &bass(note, song.beat * 0.45),
                0.24,
                0.0,
                0.0,
            );
        }

        if song.drums(bar) {
            for beat in 0..4 {
                band.play(song.at(bar, beat as f32), &kick(), 0.6, 0.0, 0.0);
                band.play(
                    song.at(bar, beat as f32 + 0.5),
                    &hat(rng, 0.06),
                    0.12,
                    0.25,
                    0.0,
                );
            }

            for beat in [1.0, 3.0] {
                band.play(song.at(bar, beat), &clap(rng), 0.28, 0.0, 0.4);
            }
        }
    }
}

fn tech(song: &Song, band: &mut Band, rng: &mut Rng) {
    // Montée, descente, ou aller-retour dans l'accord.
    let patterns: [[usize; 8]; 3] = [
        [0, 1, 2, 3, 0, 1, 2, 3],
        [3, 2, 1, 0, 3, 2, 1, 0],
        [0, 2, 1, 3, 2, 0, 3, 1],
    ];
    let pattern = rng.pick(&patterns);

    for bar in 0..song.bars {
        let notes = song.chord(bar, 1, true);
        for step in 0..16 {
            let note = notes[pattern[step % 8]];
            let accent = if step % 4 == 0 { 1.0 } else { 0.7 };
            let pan = if step % 2 == 0 { -0.3 } else { 0.3 };
            band.play(
                song.at(bar, step as f32 / 4.0),
                &arp(pitch(note), song.beat * 0.3),
                0.07 * accent,
                pan,
                0.35,
            );
        }

        for note in song.chord(bar, 0, false) {
            band.play(
                song.at(bar, 0.0),
                &pad(pitch(note), song.bar()),
                0.035,
                0.0,
                0.5,
            );
        }

        for eighth in 0..8 {
            let note = pitch(song.root(bar));
            band.play(
                song.at(bar, eighth as f32 / 2.0),
                &bass(note, song.beat * 0.35),
                0.26,
                0.0,
                0.0,
            );
        }

        if song.drums(bar) {
            for beat in [0.0, 1.75, 2.5] {
                band.play(song.at(bar, beat), &kick(), 0.55, 0.0, 0.0);
            }

            for beat in [1.0, 3.0] {
                band.play(song.at(bar, beat), &snare(rng), 0.2, 0.0, 0.35);
            }

            for step in 0..16 {
                let gain = if step % 2 == 0 { 0.08 } else { 0.045 };
                band.play(
                    song.at(bar, step as f32 / 4.0),
                    &hat(rng, 0.025),
                    gain,
                    0.2,
                    0.0,
                );
            }
        }
    }
}

fn ambient(song: &Song, band: &mut Band, rng: &mut Rng) {
    for bar in (0..song.bars).step_by(2) {
        for note in song.chord(bar, 0, true) {
            band.play(
                song.at(bar, 0.0),
                &pad(pitch(note), song.bar() * 2.0),
                0.07,
                rng.noise() * 0.5,
                0.8,
            );
        }

        band.play(
            song.at(bar, 0.0),
            &bass(pitch(song.root(bar)), song.bar() * 2.0),
            0.18,
            0.0,
            0.3,
        );

        // Quelques clochettes éparses, prises dans l'accord.
        for beat in 0..8 {
            if rng.unit() < 0.3 {
                let note = rng.pick(&song.chord(bar, 1, true));
                band.play(
                    song.at(bar, beat as f32),
                    &bell(pitch(note)),
                    0.06,
                    rng.noise() * 0.7,
                    1.0,
                );
            }
        }
    }
}

// --- Instruments ---------------------------------------------------------------

/// Enveloppe : montée en `attack`, tenue jusqu'à `length`, puis extinction en `release`.
fn envelope(t: f32, attack: f32, length: f32, release: f32) -> f32 {
    let rise = (t / attack).min(1.0);
    let fall = if t < length {
        1.0
    } else {
        (1.0 - (t - length) / release).max(0.0)
    };

    rise * fall
}

/// Joue un instrument ; les 30 dernières millisecondes s'éteignent, sans clic.
fn render(seconds: f32, mut sample: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..samples(seconds))
        .map(|i| {
            let t = time(i);
            sample(t) * ((seconds - t) / 0.03).min(1.0)
        })
        .collect()
}

/// Piano électrique : deux sinus et un léger vibrato d'amplitude.
fn keys(frequency: f32, length: f32) -> Vec<f32> {
    let (mut a, mut b) = (Osc::new(), Osc::new());
    render(length + 0.6, |t| {
        let tremolo = 1.0 + 0.12 * (t * 4.5 * TAU).sin();
        let tone = a.sine(frequency) + 0.3 * b.sine(frequency * 2.0) * (-t / 0.3).exp();
        tone * envelope(t, 0.008, length, 0.6) * (-t / 2.5).exp() * tremolo
    })
}

/// Corde pincée : dents de scie dont le filtre se referme vite.
fn pluck(frequency: f32, length: f32) -> Vec<f32> {
    let (mut a, mut b) = (Osc::new(), Osc::new());
    let mut filter = Filter::new();
    render(length + 0.2, |t| {
        let raw = a.saw(frequency) + b.saw(frequency * 1.006);
        let (low, _, _) = filter.run(raw, 400.0 + 3600.0 * (-t / 0.08).exp(), 0.9);
        low * envelope(t, 0.003, length, 0.15) * (-t / 0.4).exp()
    })
}

/// Nappe : trois dents de scie désaccordées, adoucies, qui arrivent lentement.
fn pad(frequency: f32, length: f32) -> Vec<f32> {
    let mut oscs = [Osc::new(), Osc::new(), Osc::new()];
    let mut filter = Filter::new();
    render(length + 1.5, |t| {
        let raw: f32 = oscs
            .iter_mut()
            .zip([0.996, 1.0, 1.004])
            .map(|(osc, detune)| osc.saw(frequency * detune))
            .sum();
        let (low, _, _) = filter.run(raw, 1100.0, 0.7);
        low * envelope(t, (length * 0.35).min(1.2), length, 1.5) * 0.5
    })
}

fn arp(frequency: f32, length: f32) -> Vec<f32> {
    let mut osc = Osc::new();
    let mut filter = Filter::new();
    render(length + 0.1, |t| {
        let (low, _, _) = filter.run(osc.square(frequency, 0.3), 2600.0, 1.2);
        low * envelope(t, 0.002, length, 0.08) * (-t / 0.12).exp()
    })
}

fn bass(frequency: f32, length: f32) -> Vec<f32> {
    let (mut a, mut b) = (Osc::new(), Osc::new());
    let mut filter = Filter::new();
    render(length + 0.08, |t| {
        let (low, _, _) = filter.run(b.saw(frequency), 420.0, 0.8);
        (a.sine(frequency) + 0.5 * low) * envelope(t, 0.006, length, 0.08)
    })
}

fn bell(frequency: f32) -> Vec<f32> {
    let mut oscs = [Osc::new(), Osc::new(), Osc::new()];
    render(4.0, |t| {
        let partials = [(1.0, 1.0, 1.4), (2.76, 0.4, 0.5), (5.4, 0.15, 0.25)];
        partials
            .iter()
            .zip(&mut oscs)
            .map(|((ratio, gain, decay), osc)| {
                osc.sine(frequency * ratio) * gain * (-t / decay).exp()
            })
            .sum::<f32>()
            * (t / 0.003).min(1.0)
    })
}

fn kick() -> Vec<f32> {
    let mut osc = Osc::new();
    render(0.45, |t| {
        let frequency = 45.0 + 110.0 * (-t / 0.03).exp();
        (osc.sine(frequency) * (-t / 0.28).exp() * 1.4).tanh()
    })
}

fn snare(rng: &mut Rng) -> Vec<f32> {
    let mut osc = Osc::new();
    let mut filter = Filter::new();
    render(0.3, |t| {
        let (_, band, _) = filter.run(rng.noise(), 1800.0, 0.8);
        band * (-t / 0.12).exp() + 0.5 * osc.sine(190.0) * (-t / 0.05).exp()
    })
}

/// Claquement de mains : trois petits éclats rapprochés.
fn clap(rng: &mut Rng) -> Vec<f32> {
    let mut filter = Filter::new();
    render(0.3, |t| {
        let burst = [0.0, 0.011, 0.023]
            .iter()
            .filter(|start| t >= **start)
            .map(|start| (-(t - start) / 0.012).exp())
            .fold(0.0f32, f32::max);
        let tail = (-t / 0.1).exp() * 0.5;
        let (_, band, _) = filter.run(rng.noise(), 1300.0, 1.2);
        band * burst.max(tail) * 1.5
    })
}

fn hat(rng: &mut Rng, decay: f32) -> Vec<f32> {
    let mut filter = Filter::new();
    render(decay * 4.0, |t| {
        let (_, _, high) = filter.run(rng.noise(), 7500.0, 0.7);
        high * (-t / decay).exp()
    })
}

/// Souffle et craquements d'un vieux disque.
fn vinyl(rng: &mut Rng, length: usize) -> Vec<f32> {
    let mut filter = Filter::new();
    (0..length)
        .map(|_| {
            let crackle = if rng.unit() < 0.0003 {
                rng.noise() * 4.0
            } else {
                0.0
            };
            let (low, _, _) = filter.run(rng.noise() * 0.15 + crackle, 3000.0, 0.7);
            low
        })
        .collect()
}
