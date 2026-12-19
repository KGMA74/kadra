//! Son de la timeline : un bus par rôle, ducking, limiteur.

use super::{motion::expression, Builder};
use crate::{
    model::{Clip, Property, Track, TrackRole},
    render::mix,
};

const SAMPLE_RATE: u64 = 48_000;

/// Fréquence du limiteur d'export : 4 fois, pour voir les crêtes entre deux échantillons.
const OVERSAMPLED: u64 = SAMPLE_RATE * 4;

/// −2,5 dBFS : l'AAC ajoute jusqu'à 1 dB entre les échantillons (mesuré sur 8 projets).
const TRUE_PEAK_CEILING: f64 = 0.75;

/// Ce que le compresseur laisse de la musique sous une voix normale.
const SQUASHED: f64 = 0.08;

/// Son d'un clip, prêt à mélanger.
pub(super) struct Sound {
    role: TrackRole,
    duck_db: Option<f64>,
    label: String,
}

impl Sound {
    pub(super) fn new(track: &Track, label: String) -> Self {
        Self {
            role: track.role,
            duck_db: track.duck_db.filter(|_| track.role == TrackRole::Music),
            label,
        }
    }
}

/// Un bus par rôle. La musique en a un par réglage, déjà baissé sous la voix.
struct Buses {
    main: Option<String>,
    voice: Option<String>,
    music: Vec<String>,
}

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

        let [(_, fade_in), (_, fade_out)] = clip.audio_edges(self.project);
        if fade_in > 0.0 {
            effects += &format!(",afade=t=in:st=0:d={:.6}", fade_in);
        }

        if fade_out > 0.0 {
            let at = (duration - fade_out).max(0.0);
            effects += &format!(",afade=t=out:st={at:.6}:d={:.6}", fade_out);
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

    fn buses(&mut self, clips: &[Sound], total: f64) -> Buses {
        let mut settings: Vec<Option<f64>> = Vec::new();
        for clip in clips.iter().filter(|c| c.role == TrackRole::Music) {
            if !settings.contains(&clip.duck_db) {
                settings.push(clip.duck_db);
            }
        }

        let of = |role, duck_db| move |clip: &&Sound| clip.role == role && clip.duck_db == duck_db;
        let main = self.bus(clips.iter().filter(of(TrackRole::Main, None)), total);
        let mut voice = self.bus(clips.iter().filter(of(TrackRole::Voice, None)), total);

        let mut music: Vec<(String, Option<f64>)> = Vec::new();
        for duck_db in settings {
            let bus = self.bus(clips.iter().filter(of(TrackRole::Music, duck_db)), total);
            music.extend(bus.map(|bus| (bus, duck_db)));
        }

        let lowered = music.iter().filter(|(_, duck)| *duck != Some(0.0)).count();
        let mut keys = Vec::new();

        if let (Some(source), true) = (&voice, lowered > 0) {
            let mixed = self.label('a');
            keys = (0..lowered).map(|_| self.label('a')).collect();

            let outputs: String = keys.iter().map(|key| format!("[{key}]")).collect();
            self.chains.push(format!(
                "[{source}]asplit={}[{mixed}]{outputs}",
                lowered + 1
            ));
            voice = Some(mixed);
        }

        let mut keys = keys.into_iter();
        let music = music
            .into_iter()
            .map(|(bus, duck_db)| {
                if duck_db == Some(0.0) {
                    return bus;
                }

                match keys.next() {
                    Some(key) => self.duck(&bus, &key, duck_db),
                    None => bus,
                }
            })
            .collect();

        Buses { main, voice, music }
    }

    /// Baisse la musique quand la voix parle.
    fn duck(&mut self, music: &str, voice: &str, duck_db: Option<f64>) -> String {
        let release = self.project.duck_release_ms.unwrap_or(400);
        let compressor = match duck_db {
            None => format!("threshold=0.03:ratio=8:attack=20:release={release}"),

            // Un compresseur qui coupe presque tout, mêlé au son d'origine : l'atténuation
            // dépend alors du mélange, et à peine du volume de la voix.
            Some(duck_db) => {
                let kept = 10_f64.powf(-duck_db / 20.0);
                let mix = ((1.0 - kept) / (1.0 - SQUASHED)).clamp(0.0, 1.0);
                format!("threshold=0.01:ratio=20:attack=20:release={release}:mix={mix:.3}")
            }
        };

        let out = self.label('a');
        self.chains.push(format!(
            "[{music}][{voice}]sidechaincompress={compressor}[{out}]"
        ));

        out
    }

    /// Un canal par famille de sons, à cadence réduite : on n'en mesure que le niveau.
    pub(super) fn stems(&mut self, clips: &[Sound], total: u64) {
        let total = self.seconds(total);
        let buses = self.buses(clips, total);
        let rate = mix::RATE;
        let mut channels = String::new();

        for sources in [
            buses.voice.into_iter().collect(),
            buses.music,
            buses.main.into_iter().collect::<Vec<_>>(),
        ] {
            let out = self.label('a');
            let chain = match sources.is_empty() {
                true => format!("anullsrc=r={rate}:cl=mono,atrim=end={total:.6}[{out}]"),
                false => format!(
                    "{}aresample={rate},aformat=sample_fmts=flt:channel_layouts=mono[{out}]",
                    amix(&sources)
                ),
            };

            self.chains.push(chain);
            channels += &format!("[{out}]");
        }

        self.chains.push(format!("{channels}amerge=inputs=3[aout]"));
    }

    /// Un bus par rôle, musique baissée sous la voix, puis limiteur.
    pub(super) fn mix(&mut self, clips: &[Sound], total: u64) {
        let total = self.seconds(total);
        let Buses { main, voice, music } = self.buses(clips, total);
        let buses: Vec<String> = main.into_iter().chain(voice).chain(music).collect();

        if buses.is_empty() {
            self.chains.push(format!(
                "anullsrc=r={SAMPLE_RATE}:cl=stereo,atrim=end={total:.6}[aout]"
            ));

            return;
        }

        let gain = self
            .gain
            .map_or(String::new(), |gain| format!("volume={gain:.2}dB,"));

        // À l'export, la crête vraie (entre les échantillons, puis après l'AAC) doit rester sous
        // −1 dBTP : on limite à −2,5 dBFS sur un signal suréchantillonné 4 fois.
        let limiter = match self.gain {
            Some(_) => format!(
                "aresample={OVERSAMPLED},alimiter=limit={TRUE_PEAK_CEILING}:level=false,\
                 aresample={SAMPLE_RATE}"
            ),
            None => "alimiter=limit=0.95:level=false".to_owned(),
        };
        let measure = if self.measure {
            ",loudnorm=print_format=json"
        } else {
            ""
        };

        let mix = amix(&buses);
        self.chains
            .push(format!("{mix}{gain}{limiter}{measure}[aout]"));
    }

    /// Mixe des clips, complétés par du silence jusqu'à la fin.
    fn bus<'c>(&mut self, clips: impl Iterator<Item = &'c Sound>, total: f64) -> Option<String> {
        let labels: Vec<String> = clips.map(|clip| clip.label.clone()).collect();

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
