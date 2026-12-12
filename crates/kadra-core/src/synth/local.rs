//! Styles d'Afrique de l'Ouest et du Sud : afrobeat, amapiano et coupé-décalé.
//!
//! Une mesure compte seize pas. Les percussions s'écrivent en pas, avec leur force.

use super::{
    band::{mix, Band},
    instruments::Voice,
    music::Song,
    Rng,
};

/// Pas d'une mesure et force de la frappe.
type Pattern = [(usize, f32)];

/// Note d'une mélodie : pas (sur deux mesures), degré de la gamme, longueur en pas.
type Motif = Vec<(usize, i32, usize)>;

/// Où en est le morceau : il vit par sections de quatre mesures.
struct Moment {
    /// La mélodie se tait une section sur deux, pour laisser la voix.
    melody: bool,

    /// Les graves s'arrêtent un instant avant de repartir.
    breath: bool,

    /// Dernière mesure d'une section : un roulement annonce la suite.
    fill: bool,
}

fn moment(bar: usize) -> Moment {
    Moment {
        melody: (bar / 4) % 2 == 1,
        breath: bar % 16 >= 14,
        fill: bar % 4 == 3,
    }
}

fn at(song: &Song, bar: usize, step: usize) -> f32 {
    song.at(bar, step as f32 / 4.0)
}

fn beats(
    song: &Song,
    band: &mut Band,
    bar: usize,
    voice: Voice,
    pattern: &Pattern,
    (gain, pan, wet): (f32, f32, f32),
) {
    for (step, force) in pattern {
        band.hit(voice, at(song, bar, *step), mix(gain * force, pan, wet));
    }
}

/// Les seize pas du shaker : fort, faible, moyen, faible.
fn shaker(song: &Song, band: &mut Band, bar: usize, gain: f32, swing: f32, rng: &mut Rng) {
    for step in 0..16 {
        let force = [1.0, 0.45, 0.75, 0.5][step % 4] * (0.85 + rng.unit() * 0.3);
        let late = if step % 2 == 1 { swing } else { 0.0 };
        let at = at(song, bar, step) + late * song.beat;
        band.hit(Voice::Shaker, at, mix(gain * force, 0.35, 0.05));
    }
}

/// Mélodie de deux mesures dans la gamme pentatonique, qui tombe juste sur tous les
/// accords : elle pose une question, puis y répond.
fn motif(rng: &mut Rng, rhythms: &[&[usize]]) -> Motif {
    let rhythm = rng.pick(rhythms);
    let mut degree = 2 + (rng.next_u64() % 3) as i32;
    let mut notes = Motif::new();

    for half in 0..2 {
        for (i, step) in rhythm.iter().enumerate() {
            let next = rhythm.get(i + 1).copied().unwrap_or(16);
            notes.push((half * 16 + step, degree, next - step));
            degree = (degree + rng.pick(&[-2, -1, -1, 1, 1, 2])).clamp(0, 8);
        }

        // La réponse finit sur la tonique.
        if let (1, Some(last)) = (half, notes.last_mut()) {
            last.1 = if last.1 > 2 { 5 } else { 0 };
        }
    }

    notes
}

/// Note d'un degré de la gamme pentatonique du morceau.
fn scale(song: &Song, degree: i32, octave: i32) -> f32 {
    let steps = match song.minor {
        true => [0, 3, 5, 7, 10],
        false => [0, 2, 4, 7, 9],
    };

    let index = degree.rem_euclid(5) as usize;
    (song.tonic + steps[index] + 12 * (degree.div_euclid(5) + octave)) as f32
}

fn sing(
    song: &Song,
    band: &mut Band,
    bar: usize,
    motif: &Motif,
    voice: Voice,
    (gain, pan, wet): (f32, f32, f32),
) {
    let half = bar % 2;

    for (step, degree, length) in motif.iter().filter(|(step, ..)| step / 16 == half) {
        let length = (*length as f32 / 4.0 * song.beat).min(song.beat);
        let note = scale(song, *degree, 1);
        band.note(
            voice,
            at(song, bar, step % 16),
            note,
            length,
            mix(gain, pan, wet),
        );
    }
}

// --- Afrobeat -----------------------------------------------------------------

pub fn afrobeat(song: &Song, band: &mut Band, rng: &mut Rng) {
    let melody = motif(
        rng,
        &[&[0, 3, 6, 10], &[2, 6, 8, 11, 14], &[0, 3, 4, 10, 12]],
    );

    // Le picking highlife tourne dans l'accord, jamais deux fois la même corde de suite.
    let picking = rng.pick(&[
        [0, 2, 1, 3, 2, 1, 3, 1],
        [3, 1, 2, 0, 1, 2, 3, 2],
        [0, 1, 2, 3, 1, 2, 3, 1],
    ]);

    for bar in 0..song.bars {
        let now = moment(bar);
        let root = song.root(bar);

        let mut strings = song.chord(bar, 1, false);
        strings.push(strings[0] + 12.0);
        for (i, step) in [0, 2, 3, 6, 8, 10, 11, 14].into_iter().enumerate() {
            let note = strings[picking[i]];
            let gain = if i % 2 == 0 { 0.42 } else { 0.32 };
            let length = song.beat * 0.45;
            band.note(
                Voice::Guitar,
                at(song, bar, step),
                note,
                length,
                mix(gain, -0.35, 0.25),
            );
        }

        for step in [0, 6, 10] {
            for note in song.chord(bar, 0, true) {
                let length = song.beat * if step == 0 { 1.2 } else { 0.5 };
                band.note(
                    Voice::Keys,
                    at(song, bar, step),
                    note,
                    length,
                    mix(0.12, 0.25, 0.35),
                );
            }
        }

        if now.melody {
            sing(song, band, bar, &melody, Voice::Marimba, (0.42, 0.15, 0.4));
        }

        if song.drums(bar) {
            shaker(song, band, bar, 0.16, 0.0, rng);

            let rim = [(3, 1.0), (6, 0.9), (10, 0.55), (12, 1.0)];
            beats(song, band, bar, Voice::Rim, &rim, (0.3, 0.05, 0.25));
            beats(
                song,
                band,
                bar,
                Voice::Snare,
                &[(12, 1.0)],
                (0.14, 0.05, 0.3),
            );

            let high = [(5, 0.6), (10, 1.0), (11, 0.7)];
            beats(song, band, bar, Voice::CongaHigh, &high, (0.2, -0.3, 0.2));
            beats(
                song,
                band,
                bar,
                Voice::CongaLow,
                &[(7, 1.0), (14, 0.9)],
                (0.22, -0.2, 0.2),
            );
            beats(
                song,
                band,
                bar,
                Voice::CongaMute,
                &[(2, 0.8), (9, 0.6)],
                (0.16, -0.3, 0.1),
            );

            if now.fill {
                let roll = [(13, 0.6), (14, 0.8), (15, 1.0)];
                beats(song, band, bar, Voice::Tom, &roll, (0.3, 0.1, 0.3));
            }
        }

        if now.breath {
            continue;
        }

        for (step, up, length) in [(0, 0.0, 0.6), (3, 0.0, 0.5), (6, 7.0, 0.4), (10, 0.0, 0.8)] {
            let length = song.beat * length;
            band.note(
                Voice::Bass,
                at(song, bar, step),
                root + up,
                length,
                mix(0.26, 0.0, 0.0),
            );
        }

        if song.drums(bar) {
            let kick = [(0, 1.0), (8, 0.9), (14, 0.6)];
            beats(song, band, bar, Voice::Kick, &kick, (0.46, 0.0, 0.0));
        }
    }
}

// --- Amapiano -----------------------------------------------------------------

pub fn amapiano(song: &Song, band: &mut Band, rng: &mut Rng) {
    let melody = motif(rng, &[&[3, 6, 11, 14], &[0, 6, 10, 14], &[2, 3, 8, 11]]);

    // Pas, écart avec la fondamentale, longueur en temps.
    let logs: [[(usize, f32, f32); 6]; 3] = [
        [
            (0, 0.0, 0.4),
            (3, 0.0, 0.3),
            (6, 12.0, 0.4),
            (10, 7.0, 0.3),
            (11, 0.0, 0.4),
            (14, 10.0, 0.4),
        ],
        [
            (2, 0.0, 0.3),
            (3, 0.0, 0.4),
            (7, 7.0, 0.4),
            (10, 12.0, 0.3),
            (12, 10.0, 0.3),
            (14, 0.0, 0.5),
        ],
        [
            (0, 0.0, 0.3),
            (3, 12.0, 0.3),
            (4, 0.0, 0.4),
            (8, 0.0, 0.3),
            (11, 7.0, 0.3),
            (14, 0.0, 0.5),
        ],
    ];
    let log = rng.pick(&logs);

    for bar in 0..song.bars {
        let now = moment(bar);

        for note in song.chord(bar, 0, true) {
            band.note(
                Voice::Pad,
                at(song, bar, 0),
                note,
                song.beat * 4.0,
                mix(0.03, 0.0, 0.7),
            );

            for (step, length) in [(0, 1.6), (7, 0.5), (10, 1.2)] {
                let gain = if step == 7 { 0.12 } else { 0.16 };
                let length = song.beat * length;
                let mix = mix(gain, -0.15, 0.45);
                band.note(Voice::Keys, at(song, bar, step), note + 12.0, length, mix);
            }
        }

        if now.melody {
            sing(song, band, bar, &melody, Voice::Bell, (0.17, 0.3, 0.7));
        }

        // Le shaker ouvre le morceau, la basse frappée arrive après.
        shaker(song, band, bar, 0.2, 0.04, rng);

        if song.drums(bar) {
            let rim = [(3, 0.9), (6, 0.6), (11, 1.0), (14, 0.7)];
            beats(song, band, bar, Voice::Rim, &rim, (0.22, -0.2, 0.3));

            let hats = [(2, 1.0), (6, 0.9), (10, 1.0), (14, 0.9)];
            beats(song, band, bar, Voice::OpenHat, &hats, (0.07, 0.25, 0.1));
            beats(
                song,
                band,
                bar,
                Voice::Clap,
                &[(4, 0.7), (12, 1.0)],
                (0.12, 0.0, 0.4),
            );

            if now.fill {
                let roll = [(12, 0.5), (13, 0.7), (14, 0.8), (15, 1.0)];
                beats(song, band, bar, Voice::CongaHigh, &roll, (0.2, 0.2, 0.3));
            }
        }

        if now.breath || !song.drums(bar) {
            continue;
        }

        let kick = [(0, 1.0), (4, 0.85), (8, 0.95), (12, 0.85)];
        beats(song, band, bar, Voice::Kick, &kick, (0.42, 0.0, 0.0));

        for (step, up, length) in log {
            // La dernière mesure d'une section monte au lieu de se répéter.
            let up = if now.fill && step >= 10 {
                up + 12.0
            } else {
                up
            };
            let note = song.root(bar) + up;
            let length = song.beat * length;
            band.note(
                Voice::LogDrum,
                at(song, bar, step),
                note,
                length,
                mix(0.4, 0.0, 0.12),
            );
        }
    }
}

// --- Coupé-décalé ---------------------------------------------------------------

pub fn coupe_decale(song: &Song, band: &mut Band, rng: &mut Rng) {
    let melody = motif(
        rng,
        &[
            &[0, 3, 6, 8, 11, 14],
            &[0, 2, 4, 7, 10, 12],
            &[0, 3, 4, 8, 11, 12],
        ],
    );

    // La guitare solo du sébène : des doubles croches qui tournent sur l'accord.
    let riff = rng.pick(&[
        [0, 2, 3, 2, 1, 2, 3, 1],
        [3, 2, 1, 2, 3, 2, 0, 2],
        [0, 1, 2, 3, 2, 1, 2, 3],
    ]);

    for bar in 0..song.bars {
        let now = moment(bar);
        let root = song.root(bar);

        let mut strings = song.chord(bar, 1, false);
        strings.push(strings[0] + 12.0);
        for step in 0..16 {
            let note = strings[riff[step % 8]];
            let gain = if step % 4 == 0 { 0.34 } else { 0.25 };
            let length = song.beat * 0.22;
            band.note(
                Voice::Guitar,
                at(song, bar, step),
                note,
                length,
                mix(gain, 0.4, 0.2),
            );
        }

        // La seconde guitare répond à contretemps.
        for step in [2, 6, 10, 14] {
            for note in song.chord(bar, 1, false) {
                let length = song.beat * 0.2;
                let mix = mix(0.22, -0.45, 0.15);
                band.note(Voice::MutedGuitar, at(song, bar, step), note, length, mix);
            }
        }

        if now.melody {
            sing(song, band, bar, &melody, Voice::Guitar, (0.42, -0.1, 0.35));
        }

        if now.fill {
            for step in [0, 3, 6] {
                for note in song.chord(bar, 1, false) {
                    let length = song.beat * 0.4;
                    let mix = mix(0.15, 0.0, 0.35);
                    band.note(Voice::Brass, at(song, bar, step), note, length, mix);
                }
            }
        }

        if song.drums(bar) {
            shaker(song, band, bar, 0.12, 0.0, rng);

            let snare = [(3, 0.9), (6, 0.8), (10, 0.7), (12, 1.0)];
            beats(song, band, bar, Voice::Snare, &snare, (0.2, 0.05, 0.25));

            let hats = [(2, 1.0), (6, 1.0), (10, 1.0), (14, 1.0)];
            beats(song, band, bar, Voice::OpenHat, &hats, (0.1, 0.25, 0.0));

            let high = [(1, 0.5), (4, 0.8), (7, 1.0), (9, 0.5), (13, 0.9)];
            beats(song, band, bar, Voice::CongaHigh, &high, (0.17, -0.3, 0.15));
            beats(
                song,
                band,
                bar,
                Voice::CongaLow,
                &[(0, 0.8), (8, 0.9), (11, 0.7)],
                (0.18, -0.3, 0.15),
            );

            if now.fill {
                let roll = [(11, 0.6), (12, 0.7), (13, 0.8), (14, 0.9), (15, 1.0)];
                beats(song, band, bar, Voice::Tom, &roll, (0.28, 0.1, 0.25));
            }
        }

        if now.breath {
            continue;
        }

        for (step, up) in [
            (0, 0.0),
            (3, 0.0),
            (6, 7.0),
            (8, 12.0),
            (11, 7.0),
            (14, 4.0),
        ] {
            let length = song.beat * 0.4;
            band.note(
                Voice::Bass,
                at(song, bar, step),
                root + up,
                length,
                mix(0.24, 0.0, 0.0),
            );
        }

        if song.drums(bar) {
            let kick = [(0, 1.0), (4, 0.95), (8, 1.0), (12, 0.95)];
            beats(song, band, bar, Voice::Kick, &kick, (0.46, 0.0, 0.0));
        }
    }
}
