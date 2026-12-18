//! Image d'un clip : cadrage, couleurs, transition.

use super::{Builder, Input};
use crate::{
    model::{Clip, Effects, Fit, Framing, Project, TransitionKind},
    render::even,
    Result,
};

/// Grossissement d'un clip qui entre en zoomant.
const ZOOM: f64 = 0.35;

/// Entrée en scène d'un clip. `left` va de 1 (au début) à 0.
#[derive(Default)]
struct Entrance {
    /// Filtres à appliquer à l'image.
    filters: String,
    slide: (Option<String>, Option<String>),
    zoom: Option<String>,

    /// Transition `xfade` qui découpe l'image.
    mask: Option<&'static str>,
}

impl Entrance {
    /// Déplacement ou découpe ; `left` : expression du chemin qui reste, `local` : la même
    /// selon le temps du clip.
    fn moving(kind: TransitionKind, left: &str, local: &str) -> Self {
        let mut entrance = Self::default();

        match kind {
            TransitionKind::SlideLeft => entrance.slide.0 = Some(format!("W*{left}")),
            TransitionKind::SlideRight => entrance.slide.0 = Some(format!("-W*{left}")),
            TransitionKind::SlideUp => entrance.slide.1 = Some(format!("H*{left}")),
            TransitionKind::SlideDown => entrance.slide.1 = Some(format!("-H*{left}")),
            TransitionKind::Zoom => entrance.zoom = Some(format!("(1+{ZOOM}*{local})")),
            TransitionKind::WipeLeft => entrance.mask = Some("wipeleft"),
            TransitionKind::WipeRight => entrance.mask = Some("wiperight"),
            TransitionKind::WipeUp => entrance.mask = Some("wipeup"),
            TransitionKind::WipeDown => entrance.mask = Some("wipedown"),
            TransitionKind::Circle => entrance.mask = Some("circleopen"),
            TransitionKind::Crossfade | TransitionKind::Flash | TransitionKind::Black => {}
        }

        entrance
    }
}

/// Deux grossissements à la fois.
fn times(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a}*{b}")),
        (a, b) => a.or(b),
    }
}

impl Builder<'_> {
    /// Une seule image d'un clip ; `entering` : avancement de sa transition.
    pub(super) fn still(&mut self, clip: &Clip, at: u64, entering: Option<f64>) -> Result<()> {
        let Some(media_id) = clip.media_id else {
            return Ok(());
        };
        if self.is_scene(clip) {
            self.grade_footage();
        }

        let (start, end) = self.span(clip);
        // Garde une marge : rien à décoder après la dernière image.
        let last = self.project.media(media_id)?.duration - 2.0 / f64::from(self.project.fps);
        let local = self.seconds(at - start);
        let seek = clip.in_point + local * clip.speed;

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
        let mut entrance = Entrance::default();

        if let (Some(transition), Some(p)) = (clip.transition, entering) {
            let left = format!("{:.6}", (1.0 - p).powi(3));
            entrance = Entrance::moving(transition.kind, &left, &left);

            match transition.kind {
                TransitionKind::Crossfade | TransitionKind::Zoom => {
                    entrance.filters = format!(",format=yuva420p,colorchannelmixer=aa={p:.4}");
                }

                TransitionKind::Flash | TransitionKind::Black => {
                    let white = match transition.kind {
                        TransitionKind::Flash => 255.0 * (1.0 - p),
                        _ => 0.0,
                    };

                    let light = format!("'val*{p:.4}+{white:.4}'");
                    entrance.filters =
                        format!(",lutrgb=r={light}:g={light}:b={light},format=yuv420p");
                }

                _ => {}
            }
        }

        let look = look(&clip.effects, &clip.framing, self.project.height);
        let mut chain = format!("{picture}{look}");
        if let (Some(name), Some(p)) = (entrance.mask, entering) {
            chain = self.masked(&chain, name, 1.0, -p);
        }

        chain += &entrance.filters;
        entrance.zoom = times(entrance.zoom, self.finishing(clip, Some(local)));
        let centered = clip.is_transformed() || entrance.zoom.is_some();
        chain += &self.shape(clip, 1, Some(local), entrance.zoom);
        let position = self.position(clip, 0.0, Some(local), entrance.slide, centered);

        let layer = self.label('c');
        self.chains.push(format!("{chain}[{layer}]"));
        self.overlay(&layer, &position);

        Ok(())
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

            Fit::Overlay => format!(
                "{source},{contain},format=yuva420p,\
                 pad={w}:{h}:(ow-iw)*{x:.4}:(oh-ih)*{y:.4}:color=black@0,{crop},setsar=1"
            ),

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

    /// Découvre l'image de `chain` par une transition `xfade`, depuis le vide.
    fn masked(&mut self, chain: &str, name: &str, length: f64, offset: f64) -> String {
        let fps = self.project.fps;
        let (picture, copy, nothing) = (self.label('s'), self.label('s'), self.label('s'));

        // Le vide a les couleurs de l'image : seule sa transparence change.
        self.chains.push(format!(
            "{chain},fps={fps},settb=AVTB,format=yuva444p,split=2[{picture}][{copy}]"
        ));
        self.chains.push(format!("[{copy}]lutyuv=a=0[{nothing}]"));

        format!(
            "[{nothing}][{picture}]xfade=transition={name}:duration={length:.6}:\
             offset={offset:.6},format=yuva420p"
        )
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
    pub(super) fn video(
        &mut self,
        clip: &Clip,
        input: usize,
        (start, end): (u64, u64),
        extra: u64,
    ) {
        if self.is_scene(clip) {
            self.grade_footage();
        }

        let count = end - start;
        let shown = count + extra;
        let duration = self.seconds(count);
        let from = self.seconds(start);
        let length = self.seconds(self.transition_frames(clip));
        let mut entrance = Entrance::default();

        if let Some(transition) = clip.transition {
            let left = format!("pow(1-min((t-{from:.6})/{length:.6},1),3)");
            let local = format!("pow(1-min(t/{length:.6},1),3)");
            entrance = Entrance::moving(transition.kind, &left, &local);

            let fade = format!("fade=t=in:st=0:d={length:.6}");
            entrance.filters = match transition.kind {
                TransitionKind::Crossfade | TransitionKind::Zoom => {
                    format!(",format=yuva420p,{fade}:alpha=1")
                }
                TransitionKind::Flash => format!(",{fade}:color=white"),
                TransitionKind::Black => format!(",{fade}:color=black"),
                _ => String::new(),
            };
        }

        // Un clip posé par-dessus d'autres se fond dans ce qu'il y a dessous, pas au noir.
        let see_through = if clip.is_floating() { ":alpha=1" } else { "" };
        let mut fades = String::new();
        if clip.is_floating() && (clip.fade_in > 0.0 || clip.fade_out > 0.0) {
            fades += ",format=yuva420p";
        }

        if clip.fade_in > 0.0 {
            fades += &format!(",fade=t=in:st=0:d={:.6}{see_through}", clip.fade_in);
        }

        if clip.fade_out > 0.0 {
            let at = (duration - clip.fade_out).max(0.0);
            fades += &format!(",fade=t=out:st={at:.6}:d={:.6}{see_through}", clip.fade_out);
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

        let look = look(&clip.effects, framing, height);
        // tpad prolonge la dernière image : une source plus courte d'une image ne
        // laisse pas de flash noir à la coupe.
        let mut chain =
            format!("{picture},tpad=stop=-1:stop_mode=clone,trim=end_frame={shown}{motion}{look}");

        if let Some(name) = entrance.mask {
            chain = self.masked(&chain, name, length, 0.0);
        }

        entrance.zoom = times(entrance.zoom, self.finishing(clip, None));
        let centered = clip.is_transformed() || entrance.zoom.is_some();
        chain += &format!("{}{fades}", entrance.filters);
        chain += &self.shape(clip, shown, None, entrance.zoom);
        let position = self.position(clip, from, None, entrance.slide, centered);

        let layer = self.label('c');
        self.chains
            .push(format!("{chain},setpts=PTS-STARTPTS+{from:.6}/TB[{layer}]"));

        let last = start + shown - 1;
        self.overlay(
            &layer,
            &format!("{position}:enable='between(n,{start},{last})'"),
        );
    }
}

/// Retouche des couleurs et flou.
fn look(effects: &Effects, framing: &Framing, height: u32) -> String {
    if *effects == Effects::default() {
        return String::new();
    }

    let (rgb, yuv) = match framing.fit {
        Fit::Overlay => ("rgba", "yuva420p"),
        _ => ("rgb24", "yuv420p"),
    };

    let mut out = format!(",format={rgb}");
    let (slopes, offset) = effects.levels();
    if (slopes, offset) != Effects::default().levels() {
        let [r, g, b] =
            slopes.map(|slope| format!("'clip(val*{slope:.4}{:+.3},0,255)'", offset * 255.0));
        out += &format!(",lutrgb=r={r}:g={g}:b={b}");
    }

    if effects.saturation != 1.0 {
        // La même matrice que le filtre `saturate` de la webview.
        let s = effects.saturation;
        let luma = [("r", 0.213), ("g", 0.715), ("b", 0.072)];

        let cells: Vec<String> = ["r", "g", "b"]
            .iter()
            .flat_map(|to| {
                luma.map(|(from, weight)| {
                    let own = if *to == from { s } else { 0.0 };
                    format!("{to}{from}={:.4}", weight * (1.0 - s) + own)
                })
            })
            .collect();

        out += &format!(",colorchannelmixer={}", cells.join(":"));
    }

    out += &format!(",format={yuv}");
    if effects.blur > 0.0 {
        out += &format!(
            ",gblur=sigma={:.2}",
            effects.blur * 0.04 * f64::from(height)
        );
    }

    out
}
