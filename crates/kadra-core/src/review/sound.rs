//! Son : volume de l'export, voix couverte par la musique, coupes sans fondu.

use super::*;
use crate::model::{Clip, TrackKind};

/// Ce que vise l'export (ITU-R BS.1770, cible pratiquée par YouTube et Spotify).
const TARGET_LUFS: f64 = -14.0;
const TOLERANCE_LU: f64 = 1.0;
const MAX_TRUE_PEAK: f64 = -1.0;

/// Gain que l'export s'autorise pour atteindre la cible (`render::measure_gain`).
const MAX_GAIN: f64 = 24.0;

/// Le son d'un montage silencieux n'est pas mesuré.
const SILENCE_LUFS: f64 = -60.0;

/// Un fondu plus court ne s'entend pas comme un fondu.
const MIN_FADE: f64 = 0.01;

/// Les bords d'un média ne sont pas une coupe.
const EDGE: f64 = 0.05;

pub(super) fn check(inputs: &Inputs) -> Vec<Issue> {
    let mut issues = Vec::new();
    issues.extend(loudness(inputs));
    issues.extend(masked(inputs));
    issues.extend(abrupt(inputs));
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
    if peak > MAX_TRUE_PEAK + 3.0 {
        return Some(Issue::new(
            IssueCode::LoudnessOff,
            format!(
                "Brought to {TARGET_LUFS} LUFS, the loudest peak would reach {peak:+.1} dBTP: \
                 the limiter would squash it audibly (target ≤ {MAX_TRUE_PEAK} dBTP). Lower \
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
                    "The music is only {:.1} dB under the voice here (at least 8 dB, 12 dB \
                     is better). Lower the music there (set_audio) or set_track duck_db.",
                    passage.margin_db
                ),
            )
            .during(passage.start, passage.end)
        })
        .collect()
}

/// Un son qui démarre ou s'arrête au milieu de sa source, sans fondu, claque.
fn abrupt(inputs: &Inputs) -> Vec<Issue> {
    let project = inputs.project;
    let mut issues = Vec::new();

    for track in &project.tracks {
        if track.muted || track.kind == TrackKind::Text {
            continue;
        }

        for (index, clip) in track.clips.iter().enumerate() {
            let Some(media) = clip.media_id.and_then(|id| project.media(id).ok()) else {
                continue;
            };
            if !media.has_audio || media.still {
                continue;
            }

            let previous = index.checked_sub(1).and_then(|i| track.clips.get(i));
            let next = track.clips.get(index + 1);

            let cut_in = clip.in_point > EDGE
                && clip.fade_in < MIN_FADE
                && clip.transition.is_none()
                && !follows(previous, clip);
            let cut_out = clip.out_point < media.duration - EDGE
                && clip.fade_out < MIN_FADE
                && !next.is_some_and(|n| follows(Some(clip), n) || n.transition.is_some());

            let edge = match (cut_in, cut_out) {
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
                         it may click. Add a fade of at least 0.01 s (set_audio fade_in, \
                         fade_out).",
                        media.file_name()
                    ),
                )
                .during(clip.start, clip.end())
                .on(clip.id.to_string()),
            );
        }
    }

    issues
}

/// `next` reprend la source là où `clip` s'arrête, sans trou : le son continue.
fn follows(clip: Option<&Clip>, next: &Clip) -> bool {
    clip.is_some_and(|clip| {
        clip.media_id == next.media_id
            && (clip.end() - next.start).abs() < 0.02
            && (clip.out_point - next.in_point).abs() < 0.02
    })
}
