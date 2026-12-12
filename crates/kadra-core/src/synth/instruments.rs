//! Instruments synthétiques : une note à la fois, en mono.

use std::f32::consts::TAU;

use super::{pitch, samples, time, Filter, Osc, Rng};

/// Ce qui peut jouer dans une musique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Voice {
    Keys,
    Pluck,
    Pad,
    Arp,
    Bass,
    Bell,
    Guitar,
    MutedGuitar,
    Marimba,
    Brass,

    /// Basse frappée de l'amapiano, qui glisse vers le grave.
    LogDrum,

    Kick,
    Snare,
    Rim,
    Clap,
    Hat,
    OpenHat,
    Shaker,
    CongaHigh,
    CongaLow,
    CongaMute,
    Tom,
}

impl Voice {
    /// Joue `note` (numéro MIDI) pendant `length` secondes. La hauteur et la durée ne
    /// comptent pas pour les percussions.
    pub fn play(self, note: f32, length: f32, rng: &mut Rng) -> Vec<f32> {
        let frequency = pitch(note);

        match self {
            Self::Keys => keys(frequency, length),
            Self::Pluck => pluck(frequency, length),
            Self::Pad => pad(frequency, length),
            Self::Arp => arp(frequency, length),
            Self::Bass => bass(frequency, length),
            Self::Bell => bell(frequency),
            Self::Guitar => string(frequency, length, 0.996, rng),
            Self::MutedGuitar => string(frequency, length.min(0.12), 0.97, rng),
            Self::Marimba => marimba(frequency),
            Self::Brass => brass(frequency, length),
            Self::LogDrum => log_drum(frequency, length),
            Self::Kick => kick(),
            Self::Snare => snare(rng),
            Self::Rim => rim(),
            Self::Clap => clap(rng),
            Self::Hat => hat(rng, 0.03),
            Self::OpenHat => hat(rng, 0.12),
            Self::Shaker => shaker(rng),
            Self::CongaHigh => skin(330.0, 0.16, rng),
            Self::CongaLow => skin(220.0, 0.22, rng),
            Self::CongaMute => skin(350.0, 0.04, rng),
            Self::Tom => skin(130.0, 0.25, rng),
        }
    }
}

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

// --- Notes ---------------------------------------------------------------------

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

/// Guitare : un bruit bref qui tourne dans une ligne à retard, comme sur une corde.
/// `sustain` : ce qui reste à chaque tour.
fn string(frequency: f32, length: f32, sustain: f32, rng: &mut Rng) -> Vec<f32> {
    let period = samples(1.0 / frequency).max(2);
    let mut line: Vec<f32> = (0..period).map(|_| rng.noise()).collect();

    // Un médiator doux : le bruit de départ est adouci.
    for i in 1..period {
        line[i] = 0.5 * (line[i] + line[i - 1]);
    }

    let mut index = 0;
    render(length + 0.25, |t| {
        let next = (index + 1) % period;
        let out = line[index];
        line[index] = sustain * 0.5 * (line[index] + line[next]);
        index = next;
        out * envelope(t, 0.001, length, 0.2)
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

/// Frappe brève plus haute que la note, puis un corps saturé qui redescend dessus.
fn log_drum(frequency: f32, length: f32) -> Vec<f32> {
    let (mut body, mut knock) = (Osc::new(), Osc::new());

    render(length + 0.25, |t| {
        let glide = 1.0 + 0.9 * (-t / 0.022).exp();
        let low = (body.sine(frequency * glide) * 2.2).tanh();
        let wood = knock.sine(frequency * 4.1) * (-t / 0.025).exp() * 0.45;

        (low * (-t / 0.35).exp() + wood) * envelope(t, 0.002, length, 0.2)
    })
}

fn brass(frequency: f32, length: f32) -> Vec<f32> {
    let mut oscs = [Osc::new(), Osc::new()];
    let mut filter = Filter::new();

    render(length + 0.15, |t| {
        let raw: f32 = oscs
            .iter_mut()
            .zip([0.998, 1.003])
            .map(|(osc, detune)| osc.saw(frequency * detune))
            .sum();

        let open = 700.0 + 2600.0 * (t / 0.05).min(1.0) * (-t / 0.5).exp();
        let (low, _, _) = filter.run(raw, open, 0.8);
        low * envelope(t, 0.02, length, 0.12) * 0.6
    })
}

fn bell(frequency: f32) -> Vec<f32> {
    modes(
        4.0,
        frequency,
        &[(1.0, 1.0, 1.4), (2.76, 0.4, 0.5), (5.4, 0.15, 0.25)],
    )
}

fn marimba(frequency: f32) -> Vec<f32> {
    modes(
        0.9,
        frequency,
        &[(1.0, 1.0, 0.28), (3.93, 0.35, 0.06), (9.2, 0.15, 0.02)],
    )
}

/// Objet frappé : quelques sinus (rapport, force, durée) qui s'éteignent chacun à leur
/// vitesse.
fn modes(seconds: f32, frequency: f32, partials: &[(f32, f32, f32)]) -> Vec<f32> {
    let mut oscs: Vec<Osc> = partials.iter().map(|_| Osc::new()).collect();

    render(seconds, |t| {
        partials
            .iter()
            .zip(&mut oscs)
            .map(|((ratio, gain, decay), osc)| {
                osc.sine(frequency * ratio) * gain * (-t / decay).exp()
            })
            .sum::<f32>()
            * (t / 0.002).min(1.0)
    })
}

// --- Percussions ---------------------------------------------------------------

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

fn rim() -> Vec<f32> {
    modes(0.12, 480.0, &[(1.0, 0.8, 0.018), (3.5, 0.9, 0.012)])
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

/// Les grains mettent un instant à retomber : l'attaque n'est pas sèche.
fn shaker(rng: &mut Rng) -> Vec<f32> {
    let mut filter = Filter::new();

    render(0.12, |t| {
        let (_, band, _) = filter.run(rng.noise(), 6200.0, 1.4);
        band * (t / 0.018).min(1.0) * (-(t - 0.018).max(0.0) / 0.025).exp()
    })
}

/// Peau frappée à la main ou à la baguette.
fn skin(frequency: f32, decay: f32, rng: &mut Rng) -> Vec<f32> {
    let mut osc = Osc::new();
    let mut filter = Filter::new();

    render(decay * 4.0, |t| {
        let bend = 1.0 + 0.25 * (-t / 0.015).exp();
        let (_, slap, _) = filter.run(rng.noise(), 1600.0, 0.9);
        osc.sine(frequency * bend) * (-t / decay).exp() + 0.5 * slap * (-t / 0.008).exp()
    })
}

/// Souffle et craquements d'un vieux disque.
pub fn vinyl(rng: &mut Rng, length: usize) -> Vec<f32> {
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
