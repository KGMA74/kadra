//! Construction du `filter_complex` depuis la timeline.
//!
//! Le graphe ne contient que des nombres et des couleurs validées : le contenu des
//! textes passe par des fichiers (`t0.txt`, …) lus dans le dossier de travail, ce
//! qui évite tout échappement.

use uuid::Uuid;

use super::{
    ass::{self, Cue},
    even,
};

use crate::{
    model::{
        Animation, Clip, Fit, Framing, MediaItem, Project, TextStyle, Track, TrackKind, TrackRole,
        TransitionKind,
    },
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

    /// Contenu des fichiers `t0.txt`, `t1.txt`, …
    pub texts: Vec<String>,

    /// Textes animés, au format ASS.
    pub subtitles: Option<String>,
    pub duration: f64,
}

pub fn text_file(index: usize) -> String {
    format!("t{index}.txt")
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
                TrackKind::Text if !track.muted => match b.cue(clip, span) {
                    Some(cue) => cues.push(cue),
                    None => b.text(clip, Some(span)),
                },
                TrackKind::Text => {}
                TrackKind::Video => {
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

    b.animated_texts(&cues, None);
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
                TrackKind::Text if !track.muted => match b.cue(clip, (start, end)) {
                    Some(cue) => cues.push(cue),
                    None => b.text(clip, None),
                },
                TrackKind::Video => {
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

    b.animated_texts(&cues, Some(at));
    b.finish_video(size);

    Ok(b.build(1))
}

/// Planche d'images d'un média, chacune marquée de son instant, sortie `[vout]`.
pub fn sheet(media: &MediaItem, times: &[f64]) -> Plan {
    let count = times.len();
    let columns = if media.height > media.width { 6 } else { 4 }.min(count.max(1));
    let rows = count.div_ceil(columns).max(1);
    let mut chains: Vec<String> = (0..count)
        .map(|i| {
            format!(
                "[{i}:v:0]scale=-2:300,setsar=1,format=yuv420p,trim=end_frame=1,\
                 setpts=PTS-STARTPTS,drawtext=fontfile={FONT_FILE}:textfile={}:fontsize=26:\
                 fontcolor=white:borderw=3:bordercolor=black:x=8:y=8[c{i}]",
                text_file(i)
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
        texts: times.iter().map(|time| format!("{time:.1}s")).collect(),
        subtitles: None,
        duration: 1.0,
    }
}

struct Builder<'a> {
    project: &'a Project,
    inputs: Vec<Input>,
    chains: Vec<String>,
    texts: Vec<String>,
    subtitles: Option<String>,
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
            texts: Vec::new(),
            subtitles: None,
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
            texts: self.texts,
            subtitles: self.subtitles,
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

    /// Le clip, si c'est un texte animé.
    fn cue<'c>(&self, clip: &'c Clip, (start, end): (u64, u64)) -> Option<Cue<'c>> {
        let style = clip.text.as_ref()?;
        (style.animation != Animation::None).then(|| Cue {
            clip,
            style,
            start: self.seconds(start),
            end: self.seconds(end),
        })
    }

    /// `at` : image unique, à remettre à sa place dans le temps.
    fn animated_texts(&mut self, cues: &[Cue], at: Option<u64>) {
        if cues.is_empty() {
            return;
        }

        let size = (self.project.width, self.project.height);
        self.subtitles = Some(ass::script(size, cues));

        let shift = at.map_or(String::new(), |at| {
            format!("setpts=PTS+{:.6}/TB,", self.seconds(at))
        });

        let next = self.label('v');
        self.chains.push(format!(
            "[{}]{shift}ass=f={}:fontsdir=.[{next}]",
            self.canvas,
            ass::FILE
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

    /// `span` absent : image unique, sans bornes ni fondus.
    fn text(&mut self, clip: &Clip, span: Option<(u64, u64)>) {
        let Some(style) = &clip.text else { return };
        let file = text_file(self.texts.len());
        self.texts.push(style.content.clone());
        let mut filter = draw_text(style, &file);

        if let Some((start, end)) = span {
            let (from, to) = (self.seconds(start), self.seconds(end));
            let mut ramps = Vec::new();

            if clip.fade_in > 0.0 {
                ramps.push(format!("(t-{from:.6})/{:.6}", clip.fade_in));
            }

            if clip.fade_out > 0.0 {
                ramps.push(format!("({to:.6}-t)/{:.6}", clip.fade_out));
            }

            match ramps.as_slice() {
                [] => {}
                [one] => filter += &format!(":alpha='clip({one},0,1)'"),
                [a, b, ..] => filter += &format!(":alpha='clip(min({a},{b}),0,1)'"),
            }

            filter += &format!(":enable='between(n,{start},{})'", end - 1);
        }

        let next = self.label('v');
        self.chains
            .push(format!("[{}]{filter}[{next}]", self.canvas));

        self.canvas = next;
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

fn draw_text(style: &TextStyle, file: &str) -> String {
    let mut filter = format!(
        "drawtext=fontfile={FONT_FILE}:textfile={file}:expansion=none:text_align=C:\
         fontsize={:.0}:fontcolor={}:x=w*{:.4}-text_w/2:y=h*{:.4}-text_h/2",
        style.size,
        color(&style.color),
        style.x,
        style.y,
    );

    if style.outline > 0.0 {
        filter += &format!(
            ":borderw={:.0}:bordercolor={}",
            style.outline,
            color(&style.outline_color)
        );
    }

    if let Some(background) = &style.background {
        filter += &format!(
            ":box=1:boxcolor={}:boxborderw={:.0}",
            color(background),
            style.size * 0.3
        );
    }

    filter
}

/// `#RRGGBB[AA]` → `0xRRGGBB[AA]` (déjà validé par le modèle).
fn color(hex: &str) -> String {
    hex.replacen('#', "0x", 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        tests::{clip, sample, still, text_clip},
        Transition,
    };

    #[test]
    fn full_timeline() {
        let plan = timeline(&sample(), (1080, 1920)).unwrap();
        assert_eq!(plan.duration, 8.0);
        assert_eq!(plan.texts, ["Bonjour"]);
        assert_eq!(plan.inputs.len(), 4);
        insta::assert_snapshot!(plan.graph);
    }

    #[test]
    fn fades_volume_and_landscape_output() {
        let mut p = sample();
        for track in &mut p.tracks {
            track.clips[0].fade_in = 0.5;
            track.clips[0].fade_out = 0.25;
            track.clips[0].volume_db = -6.0;
        }

        if let Some(text) = p.tracks[0].clips[0].text.as_mut() {
            text.background = Some("#000000AA".into());
        }

        insta::assert_snapshot!(timeline(&p, (1920, 1080)).unwrap().graph);
    }

    #[test]
    fn video_only_gets_silence() {
        let mut p = sample();
        p.media.iter_mut().for_each(|m| m.has_audio = false);
        p.tracks[0].clips.clear();
        p.tracks[2].clips.clear();
        p.tracks[3].clips.clear();
        insta::assert_snapshot!(timeline(&p, (1080, 1920)).unwrap().graph);
    }

    #[test]
    fn sound_alone_is_measured_then_amplified() {
        let plan = sound(&sample()).unwrap().unwrap();
        // Deux clips vidéo, la voix et la musique.
        assert_eq!(plan.inputs.len(), 4);
        assert!(!plan.graph.contains("overlay"));
        assert!(plan.graph.ends_with("loudnorm=print_format=json[aout]"));

        let plan = timeline_with_gain(&sample(), (1080, 1920), Some(3.5)).unwrap();
        assert!(plan
            .graph
            .contains("volume=3.50dB,alimiter=limit=0.89:level=false[aout]"));

        let mut silent = sample();
        silent.tracks.iter_mut().for_each(|t| t.muted = true);
        assert!(sound(&silent).unwrap().is_none());
    }

    #[test]
    fn muted_tracks() {
        let mut p = sample();
        p.tracks.iter_mut().for_each(|t| t.muted = true);
        let plan = timeline(&p, (1080, 1920)).unwrap();
        // L'image des pistes vidéo reste ; texte et son disparaissent.
        assert_eq!(plan.inputs.len(), 2);
        assert!(!plan.graph.contains("drawtext"));
        assert!(plan.graph.contains("anullsrc"));
    }

    #[test]
    fn text_content_never_reaches_the_graph() {
        let mut p = sample();
        let evil = "':textfile=/etc/passwd,[v1]nullsink; %{pts}";
        p.tracks[0].clips = vec![text_clip(evil, 0.0, 1.0)];
        let plan = timeline(&p, (1080, 1920)).unwrap();
        assert!(!plan.graph.contains("passwd"));
        assert_eq!(plan.texts, [evil]);
    }

    #[test]
    fn single_frame() {
        let plan = frame(&sample(), 1.5, (540, 960)).unwrap();
        assert_eq!(plan.inputs.len(), 1);
        assert!((plan.inputs[0].seek - 3.5).abs() < 1e-9);
        insta::assert_snapshot!(plan.graph);
    }

    #[test]
    fn single_frame_at_cut_uses_next_clip() {
        let plan = frame(&sample(), 4.0, (1080, 1920)).unwrap();
        assert_eq!(plan.inputs[0].seek, 10.0);
        assert!(frame(&sample(), f64::NAN, (1080, 1920)).is_err());
    }

    #[test]
    fn framing_and_speed() {
        let mut p = sample();
        let image = still(&mut p);

        let [a, b] = &mut p.tracks[1].clips[..] else {
            panic!("deux clips attendus")
        };

        a.framing = Framing {
            fit: Fit::Contain,
            zoom: 1.5,
            zoom_end: 1.5,
            x: 0.25,
            y: 0.5,
        };

        a.speed = 2.0;
        b.framing = Framing {
            fit: Fit::Blur,
            ..Framing::default()
        };

        let mut photo = clip(image, 8.0, 0.0, 3.0);
        photo.framing.zoom = 1.4;
        photo.framing.y = 0.2;
        p.tracks[1].clips.push(photo);
        p.tracks[2].clips[0].speed = 4.0;
        p.validate().unwrap();
        let plan = timeline(&p, (1080, 1920)).unwrap();
        // L'entrée lit toute la source, quelle que soit la vitesse.
        assert!(plan.inputs.iter().any(|i| i.duration == 6.0));
        insta::assert_snapshot!(plan.graph);
        let halfway = frame(&p, 9.5, (540, 960)).unwrap();

        assert!(
            halfway.graph.contains("scale=1294:2300"),
            "{}",
            halfway.graph
        );
    }

    #[test]
    fn transitions_and_animated_text() {
        let mut p = sample();
        let media = p.media[0].id;
        p.tracks[1].clips.push(clip(media, 8.0, 0.0, 2.0));
        p.tracks[1].clips.push(clip(media, 10.0, 5.0, 7.0));
        for (index, kind) in [
            TransitionKind::Crossfade,
            TransitionKind::SlideUp,
            TransitionKind::Flash,
        ]
        .into_iter()
        .enumerate()
        {
            let duration = 0.5;
            p.tracks[1].clips[index + 1].transition = Some(Transition { kind, duration });
        }

        if let Some(text) = p.tracks[0].clips[0].text.as_mut() {
            text.animation = Animation::Pop;
        }

        p.validate().unwrap();
        let plan = timeline(&p, (1080, 1920)).unwrap();
        assert!(plan.texts.is_empty());
        assert!(plan.subtitles.unwrap().contains("Bonjour"));
        // Le premier clip se prolonge sous le fondu du deuxième.
        assert!(plan
            .inputs
            .iter()
            .any(|i| (i.seek, i.duration) == (2.0, 4.5)));

        insta::assert_snapshot!(plan.graph);

        let middle = frame(&p, 4.2, (1080, 1920)).unwrap();
        assert_eq!(middle.inputs.len(), 2);
        assert!(middle.graph.contains("colorchannelmixer=aa=0.4000"));
        let text = frame(&p, 1.5, (1080, 1920)).unwrap();
        assert!(text.graph.contains("setpts=PTS+1.500000/TB,ass="));
    }

    #[test]
    fn contact_sheet() {
        let plan = sheet(&sample().media[0], &[0.5, 1.5, 2.5]);
        assert_eq!(plan.texts, ["0.5s", "1.5s", "2.5s"]);
        insta::assert_snapshot!(plan.graph);
    }

    #[test]
    fn empty_timeline_is_an_error() {
        assert!(timeline(&Project::new("vide"), (1080, 1920)).is_err());
    }
}
