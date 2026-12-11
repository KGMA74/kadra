//! Analyse audio : silences et loudness.

use std::path::Path;

use serde::Serialize;

use crate::{ffmpeg::Ffmpeg, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Silence {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Loudness {
    /// LUFS intégrés. Les shorts visent environ -14.
    pub integrated_lufs: f64,
    pub range_lu: f64,
    pub true_peak_db: f64,
}

pub async fn detect_silences(
    ffmpeg: &Ffmpeg,
    source: &Path,
    duration: f64,
    threshold_db: f64,
    min_duration: f64,
) -> Result<Vec<Silence>> {
    if !(-90.0..=0.0).contains(&threshold_db) {
        return Err(Error::invalid(
            "le seuil de silence doit être entre -90 et 0 dB",
        ));
    }

    if !(0.05..=60.0).contains(&min_duration) {
        return Err(Error::invalid(
            "la durée minimale doit être entre 0,05 et 60 s",
        ));
    }

    let filter = format!("silencedetect=noise={threshold_db:.1}dB:d={min_duration:.3}");
    let log = ffmpeg.analyze_audio(source, &filter).await?;

    Ok(parse_silences(&log, duration))
}

fn parse_silences(log: &str, duration: f64) -> Vec<Silence> {
    let value = |line: &str, key: &str| -> Option<f64> {
        line.split_once(key)?
            .1
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };

    let mut silences = Vec::new();
    let mut open: Option<f64> = None;

    for line in log.lines().filter(|l| l.contains("silencedetect")) {
        if let Some(start) = value(line, "silence_start:") {
            open = Some(start.max(0.0));
        } else if let Some(end) = value(line, "silence_end:") {
            if let Some(start) = open.take() {
                let end = end.min(duration);
                silences.push(Silence { start, end });
            }
        }
    }

    if let Some(start) = open {
        silences.push(Silence {
            start,
            end: duration,
        });
    }

    silences.retain(|s| s.end > s.start);
    silences
}

pub async fn loudness(ffmpeg: &Ffmpeg, source: &Path) -> Result<Loudness> {
    let log = ffmpeg
        .analyze_audio(source, "loudnorm=print_format=json")
        .await?;

    parse_loudness(&log).ok_or_else(|| Error::Ffmpeg("mesure de loudness illisible".into()))
}

pub(crate) fn parse_loudness(log: &str) -> Option<Loudness> {
    let start = log.rfind('{')?;
    let end = start + log[start..].find('}')?;
    let json: serde_json::Value = serde_json::from_str(&log[start..=end]).ok()?;
    // Un silence complet donne « -inf ».
    let number = |key: &str| {
        let value: f64 = json.get(key)?.as_str()?.parse().ok()?;
        Some(value.clamp(-120.0, 120.0))
    };

    Some(Loudness {
        integrated_lufs: number("input_i")?,
        range_lu: number("input_lra")?,
        true_peak_db: number("input_tp")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silences() {
        let log = "\
[silencedetect @ 000001] silence_start: -0.01
[silencedetect @ 000001] silence_end: 0.8 | silence_duration: 0.81
size=N/A time=00:00:01
[silencedetect @ 000001] silence_start: 3.25
[silencedetect @ 000001] silence_end: 4.1 | silence_duration: 0.85
[silencedetect @ 000001] silence_start: 9.5";
        let s = |start, end| Silence { start, end };
        assert_eq!(
            parse_silences(log, 10.0),
            vec![s(0.0, 0.8), s(3.25, 4.1), s(9.5, 10.0)]
        );

        assert!(parse_silences("", 10.0).is_empty());
    }

    #[test]
    fn loudness_json() {
        let log = r#"[Parsed_loudnorm_0 @ 0001]
{
	"input_i" : "-21.75",
	"input_tp" : "-4.02",
	"input_lra" : "3.10",
	"input_thresh" : "-31.99"
}"#;
        let l = parse_loudness(log).unwrap();
        assert_eq!(
            (l.integrated_lufs, l.range_lu, l.true_peak_db),
            (-21.75, 3.1, -4.02)
        );

        let silent = r#"{"input_i":"-inf","input_tp":"-inf","input_lra":"0.00"}"#;
        assert_eq!(parse_loudness(silent).unwrap().integrated_lufs, -120.0);
    }
}
