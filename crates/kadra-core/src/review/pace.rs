//! Rythme : quelque chose change à l'écran assez souvent, dès le début et pendant les
//! silences de la voix.

use super::*;
use crate::{
    model::{Property, TrackKind, TrackRole},
    scene::{AnimKind, At, Element, Motion as Entrance, MoveKind, Shape},
};

/// Animations qui bougent tant que l'élément est là.
const ONGOING: [AnimKind; 5] = [
    AnimKind::Float,
    AnimKind::Orbit,
    AnimKind::Tilt,
    AnimKind::FollowPointer,
    AnimKind::Pulse,
];

pub(super) fn check(inputs: &Inputs) -> (Vec<Issue>, Option<bool>) {
    let duration = inputs.project.duration();
    if duration <= 0.0 {
        return (Vec::new(), None);
    }

    let screen = Screen::of(inputs);
    let Limits {
        static_shot_s,
        hook_s,
        dead_time_s,
        ..
    } = *inputs.limits;
    let mut issues = Vec::new();

    if !screen.hooked(hook_s) {
        issues.push(
            Issue::new(
                IssueCode::SlowHook,
                format!(
                    "Nothing catches the eye before {hook_s} s: no text, scene or movement. \
                     Put the hook on screen at once (text, scene or punch-in at 0 s)."
                ),
            )
            .during(0.0, hook_s.min(duration)),
        );
    }

    for (start, end) in screen.still(duration, static_shot_s) {
        issues.push(
            Issue::new(
                IssueCode::StaticShot,
                format!(
                    "{:.1} s without visible movement. Check for subtle changes \
                     in the footage or a deliberate reading pause before changing the shot.",
                    end - start
                ),
            )
            .during(start, end),
        );
    }

    for pair in inputs.words.windows(2) {
        let (gap_start, gap_end) = (pair[0].end, pair[1].start);
        if gap_end - gap_start > dead_time_s && !screen.acts(gap_start, gap_end) {
            issues.push(
                Issue::new(
                    IssueCode::DeadTime,
                    format!(
                        "The voice pauses {:.1} s after \"{}\" with nothing happening on \
                         screen. Cut the pause (cut_ranges) or show something there.",
                        gap_end - gap_start,
                        pair[0].text.trim()
                    ),
                )
                .during(gap_start, gap_end),
            );
        }
    }

    (issues, screen.verified)
}

/// Ce qui change à l'écran : des instants et des passages en mouvement.
struct Screen {
    verified: Option<bool>,
    unknown: Vec<(f64, f64)>,
    /// Coupes, entrées de scènes, d'éléments et de textes.
    moments: Vec<f64>,
    /// Zoom progressif, images clés, animations continues.
    moving: Vec<(f64, f64)>,
    /// Le premier texte ou la première scène.
    first_shown: Option<f64>,
}

impl Screen {
    fn of(inputs: &Inputs) -> Self {
        let mut screen = Self {
            verified: None,
            unknown: vec![],
            moments: Vec::new(),
            moving: Vec::new(),
            first_shown: None,
        };

        let shown = |t: f64, first: &mut Option<f64>| {
            *first = Some(first.map_or(t, |f: f64| f.min(t)));
        };

        for track in &inputs.project.tracks {
            for clip in &track.clips {
                match track.kind {
                    TrackKind::Video if !track.hidden => {
                        screen.moments.extend([clip.start, clip.end()]);
                        if let Some(media) =
                            clip.media_id.and_then(|id| inputs.project.media(id).ok())
                        {
                            if !media.still && media.scene.is_none() {
                                let samples = inputs.measures.motion.get(&media.id);
                                screen.source(clip, samples.map(Vec::as_slice).unwrap_or_default());
                            }
                        }

                        let main = track.role == TrackRole::Main;
                        let pushed = inputs.project.finish.as_ref();
                        let pushed = pushed.is_some_and(|f| f.pushes(inputs.project, main, clip));
                        if clip.framing.is_animated() || pushed {
                            screen.moving.push((clip.start, clip.end()));
                        }

                        // Seules les clés qui se voient font bouger l'image : pas le volume.
                        let keys = clip
                            .keyframes
                            .iter()
                            .filter(|k| Property::VISUAL.contains(&k.property))
                            .map(|k| clip.start + k.time / clip.speed);
                        let (first, last) =
                            keys.fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)));
                        if last > first {
                            screen.moving.push((first, last));
                        }
                    }

                    TrackKind::Text if !track.muted => {
                        shown(clip.start, &mut screen.first_shown);
                        if track.role != TrackRole::Captions {
                            screen.moments.push(clip.start);
                        }
                    }

                    _ => {}
                }
            }
        }

        for placed in inputs.scenes {
            shown(placed.start, &mut screen.first_shown);
            screen.moments.push(placed.start);

            for element in placed.scene.root.tree() {
                let at = element.at.as_ref().map_or(0.0, At::seconds) + element.delay;
                if at > 0.0 {
                    screen.moments.push(placed.start + f64::from(at));
                }

                if element.anim.iter().any(|a| ONGOING.contains(&a.kind)) {
                    screen.moving.push((placed.start, placed.end));
                }

                // Passages en mouvement, en temps de scène, ramenés sur la timeline.
                for (from, to) in lasting(element, at) {
                    let from = placed.start + f64::from(from);
                    let to = to.map_or(placed.end, |to| placed.start + f64::from(to));
                    if to > from {
                        screen.moving.push((from, to.min(placed.end)));
                    }
                }
            }
        }

        screen.moments.sort_by(f64::total_cmp);
        screen
    }

    fn source(&mut self, clip: &crate::model::Clip, samples: &[Motion]) {
        self.verified.get_or_insert(true);
        let time = |t: f64| clip.start + (t - clip.in_point) / clip.speed;
        let first = (clip.in_point * 4.).floor() as usize;
        let last = (clip.out_point * 4.).ceil() as usize;
        if first >= samples.len() {
            self.verified = Some(false);
            self.unknown.push((clip.start, clip.end()));
            return;
        }
        // Une fin de proxy manquante donne un seul intervalle inconnu.
        for i in first..last.min(samples.len() + 1) {
            let a = (i as f64 / 4.).max(clip.in_point);
            let b = if i == samples.len() {
                clip.out_point
            } else {
                ((i + 1) as f64 / 4.).min(clip.out_point)
            };
            let span = (time(a), time(b));
            match samples.get(i) {
                Some(Motion::Moving) => self.moving.push(span),
                Some(Motion::Still) => {}
                _ => {
                    self.verified = Some(false);
                    self.unknown.push(span);
                }
            }
        }
    }

    fn hooked(&self, limit: f64) -> bool {
        self.first_shown.is_some_and(|t| t < limit)
            || self.moving.iter().any(|(start, _)| *start < limit)
    }

    /// Quelque chose se passe entre deux instants.
    fn acts(&self, start: f64, end: f64) -> bool {
        self.moments.iter().any(|t| *t > start && *t < end)
            || self.moving.iter().any(|(a, b)| *a < end && *b > start)
    }

    /// Passages de plus de `limit` secondes où rien ne change.
    fn still(&self, duration: f64, limit: f64) -> Vec<(f64, f64)> {
        let mut marks: Vec<f64> = self
            .moments
            .iter()
            .copied()
            .filter(|t| *t > 0.0 && *t < duration)
            .collect();

        // Un passage en mouvement compte comme un changement par seconde.
        for (start, end) in &self.moving {
            let mut t = start.max(0.0);
            while t < end.min(duration) {
                marks.push(t);
                t += 1.0;
            }
            marks.push(end.min(duration));
        }

        for &(a, b) in &self.unknown {
            marks.extend([a, b]);
        }
        marks.extend([0.0, duration]);
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|a, b| (*a - *b).abs() < 1e-6);

        marks
            .windows(2)
            .filter(|pair| {
                pair[1] - pair[0] > limit
                    && !self
                        .unknown
                        .iter()
                        .any(|&(a, b)| pair[0] < b && pair[1] > a)
            })
            .map(|pair| (pair[0], pair[1]))
            .collect()
    }
}

/// Animations à durée qui déplacent l'élément.
const TIMED: [(AnimKind, f32); 4] = [
    (AnimKind::FollowPath, 2.0),
    (AnimKind::DrawAlong, 2.0),
    (AnimKind::PushIn, 0.8),
    (AnimKind::Flip, 0.9),
];

/// Passages où un élément bouge de lui-même, en secondes de scène : animations à durée,
/// texte qui s'écrit, trait qui se dessine, mouvements de caméra. Sans fin : jusqu'au
/// bout de la scène. `at` : arrivée de l'élément.
fn lasting(element: &Element, at: f32) -> Vec<(f32, Option<f32>)> {
    let mut spans = Vec::new();

    for anim in &element.anim {
        let Some(&(_, usual)) = TIMED.iter().find(|(kind, _)| *kind == anim.kind) else {
            continue;
        };
        let start = anim.at.as_ref().map_or(at, At::seconds) + anim.delay;
        spans.push((start, Some(start + anim.duration.unwrap_or(usual))));
    }

    if matches!(element.enter, Some(Entrance::Type | Entrance::Draw)) {
        spans.push((at, Some(at + element.transition)));
    }

    if let Shape::Scene3d { camera, .. } = &element.shape {
        for step in &camera.moves {
            let start = step.at.as_ref().map_or(at, At::seconds);
            let end = Some(start + step.duration);
            match step.kind {
                MoveKind::Orbit if step.speed.is_some_and(|s| s != 0.0) => {
                    spans.push((start, None));
                }
                MoveKind::Orbit if step.yaw != 0.0 || step.pitch != 0.0 => {
                    spans.push((start, end));
                }
                MoveKind::Pan if step.x != 0.0 || step.y != 0.0 => spans.push((start, end)),
                MoveKind::Dolly if step.to.is_some() => spans.push((start, end)),
                _ => {}
            }
        }
    }

    // Un élément retiré ne bouge plus.
    let until = element.until.as_ref().map(At::seconds);
    spans
        .into_iter()
        .map(|(from, to)| match (to, until) {
            (Some(to), Some(until)) => (from, Some(to.min(until))),
            (None, until) => (from, until),
            (to, None) => (from, to),
        })
        .collect()
}
