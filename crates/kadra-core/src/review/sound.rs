//! Son : volume de l'export, voix couverte par la musique, coupes sans fondu.

use super::*;
use crate::model::TrackKind;

/// Ce que vise l'export (ITU-R BS.1770, cible pratiquée par YouTube et Spotify).
const TARGET_LUFS: f64 = -14.0;
const TOLERANCE_LU: f64 = 1.0;

/// Gain que l'export s'autorise pour atteindre la cible (`render::measure_gain`).
const MAX_GAIN: f64 = 24.0;

/// Le son d'un montage silencieux n'est pas mesuré.
const SILENCE_LUFS: f64 = -60.0;

/// Un fondu plus court ne s'entend pas comme un fondu.
const MIN_FADE: f64 = 0.01;

pub(super) fn check(inputs: &Inputs, missing: &mut bool) -> Vec<Issue> {
    let mut issues = Vec::new();
    issues.extend(loudness(inputs));
    issues.extend(masked(inputs));
    issues.extend(abrupt(inputs, missing));
    issues
}

/// L'export ramène le son à −14 LUFS, de 24 dB au plus, puis limite les crêtes : on juge
/// ce qu'il donnera.
fn loudness(inputs: &Inputs) -> Option<Issue> {
    let measured = inputs.measures.loudness?;
    if measured.integrated_lufs <= SILENCE_LUFS {
        return None;
    }

    let gain = (TARGET_LUFS - measured.integrated_lufs).clamp(-MAX_GAIN, MAX_GAIN);
    let exported = measured.integrated_lufs + gain;

    if (exported - TARGET_LUFS).abs() > TOLERANCE_LU {
        return Some(Issue::new(
            IssueCode::LoudnessOff,
            format!(
                "The mix measures {:.1} LUFS: even with the export's volume setting it would \
                 end at {exported:.1} LUFS, not {TARGET_LUFS} ± {TOLERANCE_LU}. Raise the voice \
                 and music clips (set_audio volume_db).",
                measured.integrated_lufs
            ),
        ));
    }

    // Le limiteur de l'export rattrape les crêtes ; au-delà de quelques dB, il s'entend.
    let peak = measured.true_peak_db + gain;
    let ceiling = inputs.limits.max_peak_dbtp;
    if peak > ceiling + 3.0 {
        return Some(Issue::new(
            IssueCode::LoudnessOff,
            format!(
                "Brought to {TARGET_LUFS} LUFS, the loudest peak would reach {peak:+.1} dBTP: \
                 the limiter would squash it audibly (target ≤ {ceiling} dBTP). Lower \
                 the loudest clip or sound effect (set_audio volume_db)."
            ),
        ));
    }

    None
}

fn masked(inputs: &Inputs) -> Vec<Issue> {
    let Some(mix) = &inputs.measures.mix else {
        return Vec::new();
    };

    mix.masked
        .iter()
        .map(|passage| {
            Issue::new(
                IssueCode::VoiceMasked,
                format!(
                    "The music is only {:.1} dB under the voice here (at least {} dB, 12 dB \
                     is better). Lower the music there (set_audio) or set_track duck_db.",
                    passage.margin_db, inputs.limits.voice_margin_db
                ),
            )
            .during(passage.start, passage.end)
        })
        .collect()
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct Level {
    pub rms: f64,
    pub peak: f64,
}

pub(crate) fn candidates(
    project: &Project,
) -> Vec<(&crate::model::Clip, &crate::model::MediaItem, [bool; 2])> {
    let mut cuts = Vec::new();
    for track in &project.tracks {
        if track.muted || track.kind == TrackKind::Text {
            continue;
        }

        for clip in &track.clips {
            let Some(media) = clip.media_id.and_then(|id| project.media(id).ok()) else {
                continue;
            };
            if !media.has_audio || media.still {
                continue;
            }

            let [(start, a), (end, b)] = clip.audio_edges(project);

            let flags = [start && a < MIN_FADE, end && b < MIN_FADE];
            if flags.contains(&true) {
                cuts.push((clip, media, flags));
            }
        }
    }
    cuts
}

fn abrupt(inputs: &Inputs, missing: &mut bool) -> Vec<Issue> {
    let mut issues = Vec::new();
    for (clip, media, [start, end]) in candidates(inputs.project) {
        let mut audible = |time: f64, side: usize| {
            let Some(pair) = inputs.measures.edges.get(&(media.id, time.to_bits())) else {
                *missing = true;
                return true;
            };
            let level = pair[side];
            // −35 dBFS RMS ou −30 dBFS en crête sur le côté conservé.
            level.rms >= 0.017783 || level.peak >= 0.031623
        };
        let edge = match (
            start && audible(clip.in_point, 1),
            end && audible(clip.out_point, 0),
        ) {
            (true, true) => "starts and ends",
            (true, false) => "starts",
            (false, true) => "ends",
            (false, false) => continue,
        };

        issues.push(
            Issue::new(
                IssueCode::AbruptCut,
                format!(
                    "The sound of \"{}\" {edge} in the middle of the file without a fade: \
                         it may click. Check set_audio audio_fade_in and audio_fade_out. \
                         Use automatic or a manual fade of at least 0.01 s.",
                    media.file_name()
                ),
            )
            .during(clip.start, clip.end())
            .on(clip.id.to_string()),
        );
    }

    issues
}
