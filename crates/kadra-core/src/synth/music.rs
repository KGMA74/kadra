//! Musiques de fond : une grille d'accords tirée au hasard, jouée selon un style.

use serde::{Deserialize, Serialize};

use super::{
    band::{mix, Band},
    instruments::{vinyl, Voice},
    local,
    sampler::Sampler,
    Rng, Stereo,
};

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

    /// Guitare highlife, congas et percussions syncopées.
    Afrobeat,

    /// Log drum, shaker et accords de piano électrique.
    Amapiano,

    /// Grosse caisse à chaque temps, guitares rapides et cuivres.
    CoupeDecale,
}

/// Accord : écart avec la tonique, en demi-tons, et mineur ou non.
pub(super) type Chord = (i32, bool);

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

/// Les trois accords du soukous et du coupé-décalé.
const DANCE: [[Chord; 4]; 3] = [
    [(0, false), (5, false), (7, false), (5, false)],
    [(0, false), (5, false), (0, false), (7, false)],
    [(0, false), (0, false), (5, false), (7, false)],
];

impl Style {
    pub const ALL: [Self; 7] = [
        Self::Chill,
        Self::Upbeat,
        Self::Tech,
        Self::Ambient,
        Self::Afrobeat,
        Self::Amapiano,
        Self::CoupeDecale,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Chill => "calme",
            Self::Upbeat => "entrainante",
            Self::Tech => "tech",
            Self::Ambient => "ambiance",
            Self::Afrobeat => "afrobeat",
            Self::Amapiano => "amapiano",
            Self::CoupeDecale => "coupe-decale",
        }
    }

    pub fn render(self, duration: f32, seed: u64, sampler: Option<Sampler>) -> Stereo {
        let mut rng = Rng::new(seed);

        // Le tempo le plus lent du style, et ce que le hasard peut y ajouter.
        let (slowest, spread) = match self {
            Self::Chill => (78.0, 8.0),
            Self::Upbeat => (116.0, 8.0),
            Self::Tech => (106.0, 8.0),
            Self::Ambient => (64.0, 8.0),
            Self::Afrobeat => (100.0, 8.0),
            Self::Amapiano => (111.0, 4.0),
            Self::CoupeDecale => (126.0, 10.0),
        };
        let tempo = slowest + rng.unit() * spread;

        let (grid, minor) = match self {
            Self::Upbeat => (rng.pick(&MAJOR), false),
            Self::CoupeDecale => (rng.pick(&DANCE), false),
            _ => (rng.pick(&MINOR), true),
        };

        let song = Song {
            beat: 60.0 / tempo,
            tonic: 45 + (rng.next_u64() % 12) as i32,
            minor,
            grid,
            bars: (duration / (240.0 / tempo)).ceil() as usize,
        };

        // Les dernières notes résonnent encore : on coupe après.
        let mut band = Band::new(duration + 4.0, sampler, seed);
        match self {
            Self::Chill => chill(&song, &mut band, &mut rng),
            Self::Upbeat => upbeat(&song, &mut band),
            Self::Tech => tech(&song, &mut band, &mut rng),
            Self::Ambient => ambient(&song, &mut band, &mut rng),
            Self::Afrobeat => local::afrobeat(&song, &mut band, &mut rng),
            Self::Amapiano => local::amapiano(&song, &mut band, &mut rng),
            Self::CoupeDecale => local::coupe_decale(&song, &mut band, &mut rng),
        }

        let room = match self {
            Self::Ambient => 0.9,
            _ => 0.5,
        };

        band.finish(duration, room)
    }
}

pub(super) struct Song {
    pub beat: f32,
    pub tonic: i32,
    pub minor: bool,
    pub grid: [Chord; 4],
    pub bars: usize,
}

impl Song {
    fn bar(&self) -> f32 {
        self.beat * 4.0
    }

    pub fn at(&self, bar: usize, beat: f32) -> f32 {
        bar as f32 * self.bar() + beat * self.beat
    }

    /// Notes de l'accord de la mesure, en numéros MIDI, à partir de `octave`.
    pub fn chord(&self, bar: usize, octave: i32, seventh: bool) -> Vec<f32> {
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

    pub fn root(&self, bar: usize) -> f32 {
        (self.tonic + self.grid[bar % 4].0 - 12) as f32
    }

    /// La batterie attend la deuxième mesure, et se tait à la dernière.
    pub fn drums(&self, bar: usize) -> bool {
        bar > 0 && bar + 1 < self.bars
    }
}

// --- Styles -------------------------------------------------------------------

fn chill(song: &Song, band: &mut Band, rng: &mut Rng) {
    for bar in 0..song.bars {
        let root = song.root(bar);

        for (i, note) in song.chord(bar, 0, true).iter().enumerate() {
            let strum = i as f32 * 0.018;
            let gain = 0.16 + rng.unit() * 0.03;
            let at = song.at(bar, 0.0) + strum;
            band.note(
                Voice::Keys,
                at,
                *note,
                song.bar() * 0.9,
                mix(gain, -0.2, 0.5),
            );
        }

        for (beat, length, gain) in [(0.0, 2.2, 0.35), (2.5, 1.3, 0.3)] {
            let at = song.at(bar, beat);
            band.note(
                Voice::Bass,
                at,
                root,
                song.beat * length,
                mix(gain, 0.0, 0.0),
            );
        }

        if !song.drums(bar) {
            continue;
        }

        for beat in [0.0, 2.5] {
            band.hit(Voice::Kick, song.at(bar, beat), mix(0.55, 0.0, 0.0));
        }

        for beat in [1.0, 3.0] {
            band.hit(Voice::Snare, song.at(bar, beat), mix(0.22, 0.05, 0.3));
        }

        for eighth in 0..8 {
            let swing = if eighth % 2 == 1 { 0.09 } else { 0.0 };
            let gain = 0.06 + rng.unit() * 0.04;
            let at = song.at(bar, eighth as f32 / 2.0 + swing);
            band.hit(Voice::Hat, at, mix(gain, 0.3, 0.0));
        }
    }

    let length = band.len();
    band.sound(0.0, &vinyl(rng, length), mix(0.05, 0.0, 0.0));
}

fn upbeat(song: &Song, band: &mut Band) {
    for bar in 0..song.bars {
        for note in song.chord(bar, 0, false) {
            let at = song.at(bar, 0.0);
            band.note(Voice::Pad, at, note, song.bar(), mix(0.05, 0.0, 0.6));

            for offbeat in [0.5, 1.5, 2.5, 3.5] {
                let pan = if offbeat < 2.0 { -0.35 } else { 0.35 };
                let at = song.at(bar, offbeat);
                let length = song.beat * 0.4;
                band.note(Voice::Pluck, at, note + 12.0, length, mix(0.09, pan, 0.3));
            }
        }

        for eighth in 0..8 {
            let octave = if eighth % 2 == 1 { 12.0 } else { 0.0 };
            let at = song.at(bar, eighth as f32 / 2.0);
            let note = song.root(bar) + octave;
            band.note(Voice::Bass, at, note, song.beat * 0.45, mix(0.24, 0.0, 0.0));
        }

        if !song.drums(bar) {
            continue;
        }

        for beat in 0..4 {
            let beat = beat as f32;
            band.hit(Voice::Kick, song.at(bar, beat), mix(0.6, 0.0, 0.0));
            band.hit(
                Voice::OpenHat,
                song.at(bar, beat + 0.5),
                mix(0.1, 0.25, 0.0),
            );
        }

        for beat in [1.0, 3.0] {
            band.hit(Voice::Clap, song.at(bar, beat), mix(0.28, 0.0, 0.4));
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
            let at = song.at(bar, step as f32 / 4.0);
            band.note(
                Voice::Arp,
                at,
                note,
                song.beat * 0.3,
                mix(0.07 * accent, pan, 0.35),
            );
        }

        for note in song.chord(bar, 0, false) {
            let at = song.at(bar, 0.0);
            band.note(Voice::Pad, at, note, song.bar(), mix(0.035, 0.0, 0.5));
        }

        for eighth in 0..8 {
            let at = song.at(bar, eighth as f32 / 2.0);
            let length = song.beat * 0.35;
            band.note(Voice::Bass, at, song.root(bar), length, mix(0.26, 0.0, 0.0));
        }

        if !song.drums(bar) {
            continue;
        }

        for beat in [0.0, 1.75, 2.5] {
            band.hit(Voice::Kick, song.at(bar, beat), mix(0.55, 0.0, 0.0));
        }

        for beat in [1.0, 3.0] {
            band.hit(Voice::Snare, song.at(bar, beat), mix(0.2, 0.0, 0.35));
        }

        for step in 0..16 {
            let gain = if step % 2 == 0 { 0.08 } else { 0.045 };
            let at = song.at(bar, step as f32 / 4.0);
            band.hit(Voice::Hat, at, mix(gain, 0.2, 0.0));
        }
    }
}

fn ambient(song: &Song, band: &mut Band, rng: &mut Rng) {
    for bar in (0..song.bars).step_by(2) {
        let at = song.at(bar, 0.0);
        let length = song.bar() * 2.0;

        for note in song.chord(bar, 0, true) {
            let pan = rng.noise() * 0.5;
            band.note(Voice::Pad, at, note, length, mix(0.07, pan, 0.8));
        }

        band.note(Voice::Bass, at, song.root(bar), length, mix(0.18, 0.0, 0.3));

        // Quelques clochettes éparses, prises dans l'accord.
        for beat in 0..8 {
            if rng.unit() < 0.3 {
                let note = rng.pick(&song.chord(bar, 1, true));
                let pan = rng.noise() * 0.7;
                let at = song.at(bar, beat as f32);
                band.note(Voice::Bell, at, note, 2.0, mix(0.06, pan, 1.0));
            }
        }
    }
}
