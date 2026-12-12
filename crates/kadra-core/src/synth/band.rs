//! L'orchestre : il joue les notes d'une partition et les mélange.

use super::{instruments::Voice, sampler::Sampler, samples, Rng, Stereo};

/// Où et comment sonne une note dans le mélange.
#[derive(Debug, Clone, Copy)]
pub struct Mix {
    pub gain: f32,

    /// De −1 (gauche) à 1.
    pub pan: f32,

    /// Part envoyée dans la réverbération.
    pub wet: f32,
}

pub fn mix(gain: f32, pan: f32, wet: f32) -> Mix {
    Mix { gain, pan, wet }
}

/// Le son sec, et ce qui part dans la réverbération.
pub struct Band {
    dry: Stereo,
    send: Stereo,

    /// Les vrais instruments, s'ils sont installés.
    sampler: Option<Sampler>,

    /// À part de celui de la composition : la mélodie ne dépend pas des instruments.
    rng: Rng,
}

impl Band {
    pub fn new(seconds: f32, sampler: Option<Sampler>, seed: u64) -> Self {
        Self {
            dry: Stereo::new(seconds),
            send: Stereo::new(seconds),
            sampler,
            rng: Rng::new(seed ^ 0x5EED),
        }
    }

    pub fn note(&mut self, voice: Voice, at: f32, note: f32, length: f32, mix: Mix) {
        // Un musicien ne tombe jamais pile sur le temps.
        let at = (at + self.rng.noise() * 0.004).max(0.0);

        let real = self
            .sampler
            .as_mut()
            .and_then(|sampler| sampler.play(voice, note, length, &mut self.rng));

        match real {
            Some(sound) => self.sound(at, &sound, mix),
            None => {
                let sound = voice.play(note, length, &mut self.rng);
                self.sound(at, &sound, mix);
            }
        }
    }

    pub fn hit(&mut self, voice: Voice, at: f32, mix: Mix) {
        self.note(voice, at, 60.0, 0.0, mix);
    }

    pub fn sound(&mut self, at: f32, sound: &[f32], mix: Mix) {
        self.dry.add(at, sound, mix.gain, mix.pan);
        if mix.wet > 0.0 {
            self.send.add(at, sound, mix.gain * mix.wet, mix.pan);
        }
    }

    pub fn len(&self) -> usize {
        self.dry.len()
    }

    pub fn finish(self, duration: f32, room: f32) -> Stereo {
        let mut out = self.dry;
        out.mix(&self.send.reverb(room, 0.45), 0.6);

        let len = samples(duration);
        let fade = samples((duration / 4.0).min(2.5));

        for channel in [&mut out.left, &mut out.right] {
            channel.truncate(len);
            for (i, value) in channel.iter_mut().enumerate() {
                let rise = (i as f32 / samples(0.02) as f32).min(1.0);
                let fall = ((len - i) as f32 / fade as f32).min(1.0);
                *value *= rise * fall;
            }
        }

        out
    }
}
