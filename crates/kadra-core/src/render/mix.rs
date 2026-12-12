//! Niveaux de la voix, de la musique et des bruitages au fil du montage, tels que l'export
//! les mélange : de quoi juger si la voix passe devant, sans écouter.

use super::*;

/// Le graphe sort trois canaux à cette cadence.
pub(super) const RATE: u32 = 8_000;

const STEP: f64 = 0.5;
const MAX_POINTS: f64 = 240.0;

/// Niveau d'un silence.
const FLOOR: f64 = -60.0;

/// Une fenêtre de parole n'est pas plus faible que ça par rapport à la plus forte : plus
/// bas, c'est la fin d'un mot ou une pause.
const SPEECH_RANGE: f64 = 12.0;

/// En dessous, la musique gêne la voix.
const MARGIN: f64 = 8.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MixReport {
    /// Secondes entre deux valeurs.
    pub step: f64,

    /// Niveaux moyens (RMS) en dB, -60 pour un silence. Une liste absente est muette.
    #[serde(skip_serializing_if = "silent")]
    pub voice_db: Vec<f64>,

    /// Déjà baissée sous la voix.
    #[serde(skip_serializing_if = "silent")]
    pub music_db: Vec<f64>,

    /// Bruitages et son des vidéos.
    #[serde(skip_serializing_if = "silent")]
    pub effects_db: Vec<f64>,

    /// Absent si personne ne parle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub while_speaking: Option<Balance>,

    /// Passages où la musique gêne la voix.
    pub masked: Vec<Masked>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Balance {
    pub voice_db: f64,
    pub music_db: f64,

    /// Combien la voix dépasse la musique.
    pub margin_db: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Masked {
    pub start: f64,
    pub end: f64,
    pub margin_db: f64,
}

impl MixReport {
    /// Regroupe les niveaux par pas d'au moins `step` secondes : plus court à lire. Les
    /// passages gênés gardent leur précision.
    pub fn coarser(mut self, step: f64) -> Self {
        let group = (step / self.step).round().max(1.0) as usize;

        for levels in [&mut self.voice_db, &mut self.music_db, &mut self.effects_db] {
            *levels = levels
                .chunks(group)
                .map(|part| mean(part, &(0..part.len()).collect::<Vec<_>>()).round())
                .collect();
        }

        self.step *= group as f64;
        self
    }

    /// Sans les niveaux au fil du temps.
    pub fn without_levels(mut self) -> Self {
        for levels in [&mut self.voice_db, &mut self.music_db, &mut self.effects_db] {
            levels.clear();
        }

        self
    }
}

/// Mesure le montage. Rien s'il est muet.
pub async fn analyze(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
) -> Result<Option<MixReport>> {
    let Some(plan) = graph::stems(project)? else {
        return Ok(None);
    };

    let work = WorkDir::prepare(project_dir, &plan)?;
    let mut args = input_args(project, project_dir, &plan)?;
    args.extend(["-/filter_complex", "graph.txt", "-map", "[aout]"].map(OsString::from));
    args.extend(["-c:a", "pcm_f32le", "-f", "f32le", "mix.raw"].map(OsString::from));

    ffmpeg
        .run_with_progress(
            args,
            &work.0,
            plan.duration,
            &CancellationToken::new(),
            |_| {},
        )
        .await?;

    let raw = tokio::fs::read(work.0.join("mix.raw")).await?;
    Ok(Some(report(&raw, plan.duration)))
}

/// `raw` : voix, musique et bruitages entrelacés, en flottants.
fn report(raw: &[u8], duration: f64) -> MixReport {
    let step = STEP * (duration / STEP / MAX_POINTS).ceil().max(1.0);
    let window = (step * f64::from(RATE)) as usize * 12;

    let mut levels: [Vec<f64>; 3] = Default::default();
    for part in raw.chunks(window) {
        let mut sums = [0.0_f64; 3];
        for frame in part.chunks_exact(12) {
            for (sum, sample) in sums.iter_mut().zip(frame.chunks_exact(4)) {
                let value = f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]);
                *sum += f64::from(value).powi(2);
            }
        }

        let count = (part.len() / 12).max(1) as f64;
        for (list, sum) in levels.iter_mut().zip(sums) {
            list.push(decibels(sum / count));
        }
    }

    let [voice, music, effects] = levels;
    let loudest = voice.iter().copied().fold(FLOOR, f64::max);
    let speaking: Vec<usize> = (0..voice.len())
        .filter(|i| voice[*i] > FLOOR + 10.0 && voice[*i] > loudest - SPEECH_RANGE)
        .collect();

    let mut masked: Vec<Masked> = Vec::new();
    for &i in &speaking {
        let margin_db = voice[i] - music[i];
        if margin_db >= MARGIN {
            continue;
        }

        let start = i as f64 * step;
        let end = (start + step).min(duration);

        match masked.last_mut() {
            Some(last) if start - last.end < 0.01 => {
                last.end = end;
                last.margin_db = last.margin_db.min(margin_db);
            }
            _ => masked.push(Masked {
                start,
                end,
                margin_db,
            }),
        }
    }

    let round = |value: f64| (value * 10.0).round() / 10.0;
    for passage in &mut masked {
        passage.margin_db = round(passage.margin_db);
    }

    let while_speaking = (!speaking.is_empty()).then(|| {
        let (voice_db, music_db) = (mean(&voice, &speaking), mean(&music, &speaking));
        Balance {
            voice_db: round(voice_db),
            music_db: round(music_db),
            margin_db: round(voice_db - music_db),
        }
    });

    let rounded = |list: Vec<f64>| list.into_iter().map(f64::round).collect();
    MixReport {
        step,
        voice_db: rounded(voice),
        music_db: rounded(music),
        effects_db: rounded(effects),
        while_speaking,
        masked,
    }
}

fn silent(levels: &[f64]) -> bool {
    levels.iter().all(|level| *level <= FLOOR)
}

fn decibels(power: f64) -> f64 {
    (10.0 * power.max(1e-12).log10()).max(FLOOR)
}

/// Niveau moyen, en puissance, des fenêtres choisies.
fn mean(levels: &[f64], windows: &[usize]) -> f64 {
    let sum: f64 = windows.iter().map(|i| 10_f64.powf(levels[*i] / 10.0)).sum();

    decibels(sum / windows.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trois niveaux constants pendant `seconds`.
    fn stems(parts: &[(f64, [f32; 3])]) -> Vec<u8> {
        parts
            .iter()
            .flat_map(|(seconds, levels)| {
                let frames = (seconds * f64::from(RATE)) as usize;
                levels
                    .iter()
                    .flat_map(|l| l.to_le_bytes())
                    .collect::<Vec<u8>>()
                    .repeat(frames)
            })
            .collect()
    }

    #[test]
    fn finds_where_music_covers_the_voice() {
        let raw = stems(&[
            (1.0, [0.1, 0.01, 0.0]),
            (1.0, [0.1, 0.08, 0.0]),
            (1.0, [0.0, 0.5, 0.0]),
        ]);
        let report = report(&raw, 3.0);

        assert_eq!(report.step, 0.5);
        assert_eq!(report.voice_db, [-20.0, -20.0, -20.0, -20.0, -60.0, -60.0]);
        assert_eq!(report.effects_db[0], FLOOR);

        // La musique seule, sans voix, ne gêne personne.
        assert_eq!(report.masked.len(), 1);
        let masked = report.masked[0];
        assert_eq!((masked.start, masked.end), (1.0, 2.0));
        assert!((masked.margin_db - 1.9).abs() < 0.11, "{masked:?}");

        let balance = report.while_speaking.unwrap();
        assert_eq!(balance.voice_db, -20.0);
        assert!(balance.music_db > -26.0 && balance.music_db < -23.0);
    }

    #[test]
    fn levels_can_be_grouped_or_left_out() {
        let raw = stems(&[(2.0, [0.1, 0.0, 0.0]), (1.5, [0.0, 0.1, 0.0])]);
        let full = report(&raw, 3.5);

        let short = full.clone().coarser(2.0);
        assert_eq!((short.step, short.voice_db.len()), (2.0, 2));
        assert_eq!(short.voice_db, [-20.0, -60.0]);
        assert_eq!(short.music_db, [-60.0, -20.0]);
        assert_eq!(short.while_speaking, full.while_speaking);

        // Plus fin que la mesure : rien ne change.
        assert_eq!(full.clone().coarser(0.1), full);

        let summary = serde_json::to_value(full.without_levels()).unwrap();
        assert!(summary.get("voice_db").is_none(), "{summary}");
        assert!(summary.get("while_speaking").is_some(), "{summary}");
    }

    #[test]
    fn long_edits_stay_short_to_read() {
        let raw = stems(&[(300.0, [0.0, 0.1, 0.0])]);
        let report = report(&raw, 300.0);
        assert!(report.voice_db.len() <= 240);
        assert!(report.while_speaking.is_none() && report.masked.is_empty());
    }
}
