//! Construction du `filter_complex` depuis la timeline.
//!
//! Le graphe ne contient que des nombres : le contenu des textes passe par des fichiers
//! (`subs0.ass`, …) lus dans le dossier de travail, ce qui évite tout échappement.

use uuid::Uuid;

use super::{
    ass::{self, Cue},
    even,
};

use crate::{
    model::{Clip, Fit, Framing, MediaItem, Project, Track, TrackKind, TrackRole, TransitionKind},
    Error, Result,
};

pub const FONT_FILE: &str = "font.ttf";
const SAMPLE_RATE: u64 = 48_000;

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
    let mut audio: Vec<(TrackRole, String)> = Vec::new();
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
                TrackKind::Video => {
                    // Les textes des pistes du dessous passent derrière cette image.
                    b.texts(&mut cues, None);

                    let extra = b.covered_by(span.1, track.clips.get(index + 1));
                    let Some(input) = b.input(clip, extra) else {
                        continue;
                    };

                    b.video(clip, input, span, extra);

                    if b.is_audible(track, clip)? {
                        audio.push((track.role, b.audio(clip, input, span)));
                    }
                }

                TrackKind::Audio => {
                    if b.is_audible(track, clip)? {
                        let Some(input) = b.input(clip, 0) else {
                            continue;
                        };

                        audio.push((track.role, b.audio(clip, input, span)));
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
                audio.push((track.role, b.audio(clip, input, span)));
            }
        }
    }

    if audio.is_empty() {
        return Ok(None);
    }

    b.measure = true;
    b.mix(&audio, total);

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
                TrackKind::Video => {
                    b.texts(&mut cues, Some(at));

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
                match next.transition.map(|t| t.kind) {
                    None | Some(TransitionKind::Flash) => 0,
                    Some(_) => self.transition_frames(next),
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
        })
    }

    /// Dessine les textes en attente. `at` : image unique, à remettre à sa place dans le
    /// temps.
    fn texts(&mut self, cues: &mut Vec<Cue>, at: Option<u64>) {
        if cues.is_empty() {
            return;
        }

        let size = (self.project.width, self.project.height);
        let file = format!("subs{}.ass", self.files.len());
        self.files.push((file.clone(), ass::script(size, cues)));
        cues.clear();

        let shift = at.map_or(String::new(), |at| {
            format!("setpts=PTS+{:.6}/TB,", self.seconds(at))
        });

        let next = self.label('v');
        self.chains.push(format!(
            "[{}]{shift}ass=f={file}:fontsdir=.[{next}]",
            self.canvas
        ));

        self.canvas = next;
    }

    /// Une seule image d'un clip ; `entering` : avancement de sa transition.
    fn still(&mut self, clip: &Clip, at: u64, entering: Option<f64>) -> Result<()> {
        let Some(media_id) = clip.media_id else {
            return Ok(());
        };

        let (start, end) = self.span(clip);
        // Garde une marge : rien à décoder après la dernière image.
        let last = self.project.media(media_id)?.duration - 2.0 / f64::from(self.project.fps);
        let seek = clip.in_point + self.seconds(at - start) * clip.speed;

        self.inputs.push(Input {
            media_id,
            seek: seek.min(last).max(0.0),
            duration: 1.0,
        });

        let input = self.inputs.len() - 1;
        let progress = (at - start) as f64 / (end - start - 1).max(1) as f64;
        let source = format!("[{input}:v:0]trim=end_frame=1,setpts=PTS-STARTPTS");
        let zoom = clip.framing.zoom_at(progress);
        let picture = self.framed(&source, &clip.framing, zoom, 1);
        let (mut effect, mut position) = (String::new(), String::new());

        if let (Some(transition), Some(p)) = (clip.transition, entering) {
            match transition.kind {
                TransitionKind::Crossfade => {
                    effect = format!(",format=yuva420p,colorchannelmixer=aa={p:.4}");
                }

                TransitionKind::Flash => {
                    let light = format!("'val*{p:.4}+255*{:.4}'", 1.0 - p);
                    effect = format!(",lutrgb=r={light}:g={light}:b={light},format=yuv420p");
                }

                kind => position = slide(kind, &format!("{:.6}", (1.0 - p).powi(3))),
            }
        }

        let layer = self.label('c');
        self.chains.push(format!("{picture}{effect}[{layer}]"));
        self.overlay(&layer, &position);

        Ok(())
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

    /// Cadre `source` sur un canevas `scale` fois plus grand que celui du projet.
    ///
    /// L'image est composée agrandie de `zoom`, puis rognée autour du point visé.
    fn framed(&mut self, source: &str, framing: &Framing, zoom: f64, scale: u32) -> String {
        const END: &str = "setsar=1,format=yuv420p";
        let (width, height) = (self.project.width * scale, self.project.height * scale);
        let w = even(f64::from(width) * zoom).max(width);
        let h = even(f64::from(height) * zoom).max(height);
        let (x, y) = (framing.x, framing.y);
        // Une photo (ou certaines vidéos) utilise toute l'échelle de luminance : sans
        // `out_range`, elle y entraînerait le montage entier.
        let cover = format!("scale={w}:{h}:force_original_aspect_ratio=increase:out_range=tv");
        let contain = format!("scale={w}:{h}:force_original_aspect_ratio=decrease:out_range=tv");

        let crop = if (x, y) == (0.5, 0.5) {
            format!("crop={width}:{height}")
        } else {
            format!("crop={width}:{height}:(iw-ow)*{x:.4}:(ih-oh)*{y:.4}")
        };

        match framing.fit {
            Fit::Cover => format!("{source},{cover},{crop},{END}"),
            Fit::Contain => {
                format!("{source},{contain},pad={w}:{h}:(ow-iw)*{x:.4}:(oh-ih)*{y:.4},{crop},{END}")
            }

            Fit::Blur => {
                let (a, b) = (self.label('s'), self.label('s'));
                let (back, front) = (self.label('s'), self.label('s'));
                // Flouté en petit : bien plus rapide, et on n'y voit que du feu.
                let (sw, sh) = (even(f64::from(w) / 8.0), even(f64::from(h) / 8.0));
                self.chains.push(format!("{source},split=2[{a}][{b}]"));

                self.chains.push(format!(
                    "[{a}]scale={sw}:{sh}:force_original_aspect_ratio=increase:out_range=tv,\
                     crop={sw}:{sh},gblur=sigma=6,scale={w}:{h},{END}[{back}]"
                ));

                self.chains.push(format!("[{b}]{contain},{END}[{front}]"));
                format!("[{back}][{front}]overlay=(W-w)*{x:.4}:(H-h)*{y:.4},{crop},{END}")
            }
        }
    }

    fn overlay(&mut self, layer: &str, options: &str) {
        let next = self.label('v');
        self.chains.push(format!(
            "[{}][{layer}]overlay=eof_action=pass{options}[{next}]",
            self.canvas
        ));

        self.canvas = next;
    }

    /// `extra` : images à montrer encore, sous la transition du clip suivant.
    fn video(&mut self, clip: &Clip, input: usize, (start, end): (u64, u64), extra: u64) {
        let count = end - start;
        let shown = count + extra;
        let duration = self.seconds(count);
        let mut fades = String::new();
        let mut position = String::new();

        if let Some(transition) = clip.transition {
            let length = self.seconds(self.transition_frames(clip));
            match transition.kind {
                TransitionKind::Crossfade => {
                    fades += &format!(",format=yuva420p,fade=t=in:st=0:d={length:.6}:alpha=1");
                }

                TransitionKind::Flash => {
                    fades += &format!(",fade=t=in:st=0:d={length:.6}:color=white");
                }

                kind => {
                    let from = self.seconds(start);
                    let left = format!("pow(1-min((t-{from:.6})/{length:.6},1),3)");
                    position = slide(kind, &left);
                }
            }
        }

        if clip.fade_in > 0.0 {
            fades += &format!(",fade=t=in:st=0:d={:.6}", clip.fade_in);
        }

        if clip.fade_out > 0.0 {
            let at = (duration - clip.fade_out).max(0.0);
            fades += &format!(",fade=t=out:st={at:.6}:d={:.6}", clip.fade_out);
        }

        let Project {
            width, height, fps, ..
        } = *self.project;
        let pts = if clip.speed == 1.0 {
            "PTS-STARTPTS".to_owned()
        } else {
            format!("(PTS-STARTPTS)/{:.4}", clip.speed)
        };

        let source = format!("[{input}:v:0]setpts={pts},fps={fps}");
        let framing = &clip.framing;

        let (picture, motion) = if framing.is_animated() {
            // Composé deux fois trop grand : zoompan avance au pixel près, ce qui
            // tremblerait à la taille finale.
            let picture = self.framed(&source, framing, 1.0, 2);
            let step = (framing.zoom_end - framing.zoom) / (count.max(2) - 1) as f64;

            let motion = format!(
                ",zoompan=z='{:.6}{step:+.8}*on':x='(iw-iw/zoom)*{:.4}':\
                 y='(ih-ih/zoom)*{:.4}':d=1:s={width}x{height}:fps={fps},setsar=1",
                framing.zoom, framing.x, framing.y
            );

            (picture, motion)
        } else {
            let picture = self.framed(&source, framing, framing.zoom, 1);
            (picture, String::new())
        };

        let layer = self.label('c');
        // tpad prolonge la dernière image : une source plus courte d'une image ne
        // laisse pas de flash noir à la coupe.
        self.chains.push(format!(
            "{picture},tpad=stop=-1:stop_mode=clone,trim=end_frame={shown}{motion}{fades},\
             setpts=PTS-STARTPTS+{offset:.6}/TB[{layer}]",
            offset = self.seconds(start),
        ));

        let last = start + shown - 1;
        self.overlay(
            &layer,
            &format!("{position}:enable='between(n,{start},{last})'"),
        );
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

        self.chains
            .push(format!("[{}]{resize}format=yuv420p[vout]", self.canvas));
    }

    fn audio(&mut self, clip: &Clip, input: usize, (start, end): (u64, u64)) -> String {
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
        if clip.volume_db != 0.0 {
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
    fn mix(&mut self, clips: &[(TrackRole, String)], total: u64) {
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

/// Position d'un clip qui glisse ; `left` va de 1 (hors champ) à 0.
fn slide(kind: TransitionKind, left: &str) -> String {
    match kind {
        TransitionKind::SlideLeft => format!(":x='W*{left}'"),
        TransitionKind::SlideRight => format!(":x='-W*{left}'"),
        TransitionKind::SlideUp => format!(":y='H*{left}'"),
        TransitionKind::SlideDown => format!(":y='-H*{left}'"),
        TransitionKind::Crossfade | TransitionKind::Flash => String::new(),
    }
}

#[cfg(test)]
mod tests;
