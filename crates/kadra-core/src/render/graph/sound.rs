//! Son de la timeline : un bus par rôle, ducking, limiteur.

use super::{motion::expression, Builder};
use crate::model::{Clip, Property, TrackRole};

const SAMPLE_RATE: u64 = 48_000;

impl Builder<'_> {
    pub(super) fn audio(&mut self, clip: &Clip, input: usize, (start, end): (u64, u64)) -> String {
        let duration = self.seconds(end - start);
        let delay = start * SAMPLE_RATE / u64::from(self.project.fps);
        let mut effects = String::new();
        // Chaque `atempo` garde une bonne qualité de 0,5 à 2.
        let mut speed = clip.speed;
        while speed != 1.0 {
            let step = speed.clamp(0.5, 2.0);
            effects += &format!("atempo={step:.4},");
            speed /= step;
        }

        effects += &format!("atrim=end={duration:.6}");
        let keys = clip.keys(Property::Volume);
        if !keys.is_empty() {
            let level = expression(&keys, "t");
            effects += &format!(",volume='pow(10,({level})/20)':eval=frame");
        } else if clip.volume_db != 0.0 {
            effects += &format!(",volume={:.2}dB", clip.volume_db);
        }

        if clip.fade_in > 0.0 {
            effects += &format!(",afade=t=in:st=0:d={:.6}", clip.fade_in);
        }

        if clip.fade_out > 0.0 {
            let at = (duration - clip.fade_out).max(0.0);
            effects += &format!(",afade=t=out:st={at:.6}:d={:.6}", clip.fade_out);
        }

        if delay > 0 {
            effects += &format!(",adelay={delay}S:all=1");
        }

        let label = self.label('a');
        self.chains.push(format!(
            "[{input}:a:0]aresample={SAMPLE_RATE},\
             aformat=sample_fmts=fltp:channel_layouts=stereo,asetpts=PTS-STARTPTS,\
             {effects}[{label}]"
        ));

        label
    }

    /// Un bus par rôle, musique compressée par la voix, puis limiteur.
    pub(super) fn mix(&mut self, clips: &[(TrackRole, String)], total: u64) {
        let total = self.seconds(total);
        let main = self.bus(clips, TrackRole::Main, total);
        let voice = self.bus(clips, TrackRole::Voice, total);
        let music = self.bus(clips, TrackRole::Music, total);

        let mut buses: Vec<String> = main.into_iter().collect();
        match (voice, music) {
            (Some(voice), Some(music)) => {
                let (mixed, key, ducked) = (self.label('a'), self.label('a'), self.label('a'));
                self.chains
                    .push(format!("[{voice}]asplit=2[{mixed}][{key}]"));

                self.chains.push(format!(
                    "[{music}][{key}]sidechaincompress=threshold=0.03:ratio=8:\
                     attack=20:release=400[{ducked}]"
                ));

                buses.extend([mixed, ducked]);
            }

            (voice, music) => buses.extend(voice.into_iter().chain(music)),
        }

        if buses.is_empty() {
            self.chains.push(format!(
                "anullsrc=r={SAMPLE_RATE}:cl=stereo,atrim=end={total:.6}[aout]"
            ));

            return;
        }

        let gain = self
            .gain
            .map_or(String::new(), |gain| format!("volume={gain:.2}dB,"));

        let limit = if self.gain.is_some() { 0.89 } else { 0.95 };
        let measure = if self.measure {
            ",loudnorm=print_format=json"
        } else {
            ""
        };

        let mix = amix(&buses);
        self.chains.push(format!(
            "{mix}{gain}alimiter=limit={limit}:level=false{measure}[aout]"
        ));
    }

    /// Mixe les clips d'un rôle, complétés par du silence jusqu'à la fin.
    fn bus(
        &mut self,
        clips: &[(TrackRole, String)],
        role: TrackRole,
        total: f64,
    ) -> Option<String> {
        let labels: Vec<String> = clips
            .iter()
            .filter(|(r, _)| *r == role)
            .map(|(_, label)| label.clone())
            .collect();

        if labels.is_empty() {
            return None;
        }

        let out = self.label('a');
        self.chains.push(format!(
            "{}apad=whole_dur={total:.6},atrim=end={total:.6}[{out}]",
            amix(&labels)
        ));

        Some(out)
    }
}

fn amix(labels: &[String]) -> String {
    let pads: String = labels.iter().map(|l| format!("[{l}]")).collect();
    if labels.len() == 1 {
        pads
    } else {
        format!(
            "{pads}amix=inputs={}:duration=longest:normalize=0,",
            labels.len()
        )
    }
}
