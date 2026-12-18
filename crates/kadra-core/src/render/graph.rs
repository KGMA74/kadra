//! Construction du `filter_complex` depuis la timeline.
//!
//! Le graphe ne contient que des nombres : le contenu des textes passe par des fichiers
//! (`subs0.ass`, …) lus dans le dossier de travail, ce qui évite tout échappement.

use uuid::Uuid;

mod finish;
mod motion;
mod picture;
mod sound;

use super::ass::{self, Cue};
use sound::Sound;

use crate::{
    model::{Clip, MediaItem, Project, Track, TrackKind, TrackRole},
    Error, Result,
};

pub const FONT_FILE: &str = "font.ttf";

#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub media_id: Uuid,
    pub seek: f64,
    pub duration: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub inputs: Vec<Input>,
    pub graph: String,

    /// Fichiers que lit le graphe : nom et contenu.
    pub files: Vec<(String, String)>,
    pub duration: f64,
}

/// Graphe complet de la timeline, sorties `[vout]` et `[aout]`.
pub fn timeline(project: &Project, size: (u32, u32)) -> Result<Plan> {
    timeline_with_gain(project, size, None)
}

/// `gain` : volume ajouté à l'ensemble, en dB.
pub fn timeline_with_gain(project: &Project, size: (u32, u32), gain: Option<f64>) -> Result<Plan> {
    let mut b = Builder::new(project);
    b.gain = gain;
    let total = b.frame(project.duration());

    if total == 0 {
        return Err(Error::invalid("la timeline est vide"));
    }

    b.base(total);
    let mut audio: Vec<Sound> = Vec::new();
    let mut cues = Vec::new();

    for track in project.tracks.iter().rev() {
        for (index, clip) in track.clips.iter().enumerate() {
            let span = b.span(clip);
            if span.0 >= span.1 {
                continue;
            }

            match track.kind {
                TrackKind::Text if !track.muted => cues.extend(b.cue(clip, span)),
                TrackKind::Text => {}
                TrackKind::Video if !track.hidden => {
                    // Les textes des pistes du dessous passent derrière cette image.
                    b.texts(&mut cues, None);

                    b.main = track.role == TrackRole::Main;
                    let extra = b.covered_by(span.1, track.clips.get(index + 1));
                    let Some(input) = b.input(clip, extra) else {
                        continue;
                    };

                    b.video(clip, input, span, extra);

                    if b.is_audible(track, clip)? {
                        audio.push(Sound::new(track, b.audio(clip, input, span)));
                    }
                }

                // Une piste vidéo masquée ne garde que son son.
                TrackKind::Audio | TrackKind::Video => {
                    if b.is_audible(track, clip)? {
                        let Some(input) = b.input(clip, 0) else {
                            continue;
                        };

                        audio.push(Sound::new(track, b.audio(clip, input, span)));
                    }
                }
            }
        }
    }

    b.texts(&mut cues, None);
    b.finish_video(size);
    b.mix(&audio, total);

    Ok(b.build(total))
}

/// Son seul du montage, mesuré, sortie `[aout]`. Rien s'il est muet.
pub fn sound(project: &Project) -> Result<Option<Plan>> {
    sound_only(project, |b, audio, total| {
        b.measure = true;
        b.mix(audio, total);
    })
}

/// Voix, musique et bruitages séparés, sur les trois canaux de `[aout]`.
pub fn stems(project: &Project) -> Result<Option<Plan>> {
    sound_only(project, |b, audio, total| b.stems(audio, total))
}

fn sound_only(
    project: &Project,
    finish: impl FnOnce(&mut Builder<'_>, &[Sound], u64),
) -> Result<Option<Plan>> {
    let mut b = Builder::new(project);
    let total = b.frame(project.duration());
    let mut audio = Vec::new();

    for track in project.tracks.iter().rev() {
        for clip in &track.clips {
            let span = b.span(clip);
            if span.0 >= span.1 || !b.is_audible(track, clip)? {
                continue;
            }

            if let Some(input) = b.input(clip, 0) {
                audio.push(Sound::new(track, b.audio(clip, input, span)));
            }
        }
    }

    if audio.is_empty() {
        return Ok(None);
    }

    finish(&mut b, &audio, total);

    Ok(Some(b.build(total)))
}

/// Graphe d'une seule image, sortie `[vout]`.
pub fn frame(project: &Project, time: f64, size: (u32, u32)) -> Result<Plan> {
    if !time.is_finite() || time < 0.0 {
        return Err(Error::invalid("le timecode doit être positif"));
    }

    let mut b = Builder::new(project);
    let at = (time * f64::from(project.fps) + 1e-6).floor() as u64;
    b.base(1);
    let mut cues = Vec::new();

    for track in project.tracks.iter().rev() {
        for (index, clip) in track.clips.iter().enumerate() {
            let (start, end) = b.span(clip);
            if !(start..end).contains(&at) {
                continue;
            }

            match track.kind {
                TrackKind::Text if !track.muted => cues.extend(b.cue(clip, (start, end))),
                TrackKind::Video if !track.hidden => {
                    b.texts(&mut cues, Some(at));
                    b.main = track.role == TrackRole::Main;

                    let length = b.transition_frames(clip);
                    let entering =
                        (at - start < length).then(|| (at - start) as f64 / length as f64);
                    let previous = index.checked_sub(1).and_then(|i| track.clips.get(i));
                    if let (Some(_), Some(previous)) = (entering, previous) {
                        if b.span(previous).1 == start {
                            b.still(previous, at, None)?;
                        }
                    }

                    b.still(clip, at, entering)?;
                }

                _ => {}
            }
        }
    }

    b.texts(&mut cues, Some(at));
    b.finish_video(size);

    Ok(b.build(1))
}

/// Planche d'images d'un média, chacune marquée de son instant, sortie `[vout]`.
pub fn sheet(media: &MediaItem, times: &[f64]) -> Plan {
    let count = times.len();
    let columns = if media.height > media.width { 6 } else { 4 }.min(count.max(1));
    let rows = count.div_ceil(columns).max(1);
    let file = |index: usize| format!("t{index}.txt");
    let mut chains: Vec<String> = (0..count)
        .map(|i| {
            format!(
                "[{i}:v:0]scale=-2:300,setsar=1,format=yuv420p,trim=end_frame=1,\
                 setpts=PTS-STARTPTS,drawtext=fontfile={FONT_FILE}:textfile={}:fontsize=26:\
                 fontcolor=white:borderw=3:bordercolor=black:x=8:y=8[c{i}]",
                file(i)
            )
        })
        .collect();

    let pads: String = (0..count).map(|i| format!("[c{i}]")).collect();
    let joined = if count > 1 {
        format!("concat=n={count}:v=1:a=0,")
    } else {
        String::new()
    };

    chains.push(format!(
        "{pads}{joined}tile={columns}x{rows}:nb_frames={count}:padding=4[vout]"
    ));

    Plan {
        inputs: times
            .iter()
            .map(|time| Input {
                media_id: media.id,
                seek: *time,
                duration: 1.0,
            })
            .collect(),
        graph: chains.join(";\n"),
        files: times
            .iter()
            .enumerate()
            .map(|(i, time)| (file(i), format!("{time:.1}s")))
            .collect(),
        duration: 1.0,
    }
}

struct Builder<'a> {
    project: &'a Project,
    inputs: Vec<Input>,
    chains: Vec<String>,
    files: Vec<(String, String)>,
    labels: usize,

    /// Étiquette du dernier étage vidéo.
    canvas: String,

    /// Volume ajouté à l'ensemble, en dB.
    gain: Option<f64>,

    /// Mesurer le volume à la sortie.
    measure: bool,

    /// Le clip en cours est sur une piste principale : la finition le concerne.
    main: bool,

    /// Grain et vignettage déjà posés.
    graded: bool,
}

impl<'a> Builder<'a> {
    fn new(project: &'a Project) -> Self {
        Self {
            project,
            inputs: Vec::new(),
            chains: Vec::new(),
            files: Vec::new(),
            labels: 0,
            canvas: String::new(),
            gain: None,
            measure: false,
            main: false,
            graded: false,
        }
    }

    fn build(self, total: u64) -> Plan {
        let duration = self.seconds(total);
        Plan {
            inputs: self.inputs,
            graph: self.chains.join(";\n"),
            files: self.files,
            duration,
        }
    }

    fn frame(&self, time: f64) -> u64 {
        (time.max(0.0) * f64::from(self.project.fps)).round() as u64
    }

    fn seconds(&self, frames: u64) -> f64 {
        frames as f64 / f64::from(self.project.fps)
    }

    /// Première image du clip et première image après lui.
    fn span(&self, clip: &Clip) -> (u64, u64) {
        (self.frame(clip.start), self.frame(clip.end()))
    }

    fn label(&mut self, prefix: char) -> String {
        self.labels += 1;
        format!("{prefix}{}", self.labels)
    }

    /// `extra` : images à lire après la fin du clip, si le média en a encore.
    fn input(&mut self, clip: &Clip, extra: u64) -> Option<usize> {
        self.inputs.push(Input {
            media_id: clip.media_id?,
            seek: clip.in_point.max(0.0),
            duration: clip.source_duration() + self.seconds(extra) * clip.speed,
        });

        Some(self.inputs.len() - 1)
    }

    fn transition_frames(&self, clip: &Clip) -> u64 {
        let (start, end) = self.span(clip);
        clip.transition
            .map_or(0, |t| self.frame(t.duration).clamp(1, end - start))
    }

    /// Nombre d'images pendant lesquelles un clip finissant à `end` reste visible sous
    /// la transition du suivant.
    fn covered_by(&self, end: u64, next: Option<&Clip>) -> u64 {
        match next {
            Some(next) if self.span(next).0 == end && self.span(next).1 > end => {
                match next.transition {
                    Some(t) if t.kind.shows_previous() => self.transition_frames(next),
                    _ => 0,
                }
            }

            _ => 0,
        }
    }

    /// Le clip, si c'est un texte.
    fn cue<'c>(&self, clip: &'c Clip, (start, end): (u64, u64)) -> Option<Cue<'c>> {
        Some(Cue {
            clip,
            style: clip.text.as_ref()?,
            start: self.seconds(start),
            end: self.seconds(end),
            fps: self.project.fps,
        })
    }

    /// Dessine les textes en attente. `at` : image unique, à remettre à sa place dans le
    /// temps.
    fn texts(&mut self, cues: &mut Vec<Cue>, at: Option<u64>) {
        if cues.is_empty() {
            return;
        }

        self.grade_footage();
        let size = (self.project.width, self.project.height);
        let file = format!("subs{}.ass", self.files.len());
        self.files.push((file.clone(), ass::script(size, cues)));
        cues.clear();

        let (shift, back) = match at {
            Some(at) => {
                let time = self.seconds(at);
                (format!("setpts=PTS+{time:.6}/TB,"), ",setpts=PTS-STARTPTS")
            }
            None => (String::new(), ""),
        };

        let next = self.label('v');
        self.chains.push(format!(
            "[{}]{shift}ass=f={file}:fontsdir=.{back}[{next}]",
            self.canvas
        ));

        self.canvas = next;
    }

    fn is_audible(&self, track: &Track, clip: &Clip) -> Result<bool> {
        match clip.media_id {
            Some(id) => Ok(!track.muted && self.project.media(id)?.has_audio),
            None => Ok(false),
        }
    }

    /// Fond noir sur toute la durée.
    fn base(&mut self, total: u64) {
        let Project {
            width, height, fps, ..
        } = self.project;
        self.canvas = self.label('v');

        self.chains.push(format!(
            "color=c=black:s={width}x{height}:r={fps},trim=end_frame={total},format=yuv420p[{}]",
            self.canvas
        ));
    }

    fn finish_video(&mut self, (width, height): (u32, u32)) {
        let resize = if (width, height) == (self.project.width, self.project.height) {
            String::new()
        } else {
            format!(
                "scale={width}:{height}:force_original_aspect_ratio=decrease,\
                 pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,"
            )
        };

        let grade = self.grade();
        self.chains.push(format!(
            "[{}]{grade}{resize}format=yuv420p[vout]",
            self.canvas
        ));
    }
}

#[cfg(test)]
mod tests;
