//! Objets en volume : carte, téléphone, pièce, plaque et texte épais, seuls ou réunis dans
//! une scène avec sa caméra et son sol.
//!
//! Leurs faces sont dessinées à plat comme le reste, puis posées sur des formes que la carte
//! graphique éclaire. Le résultat revient se placer dans le dessin, à son rang.

use serde::Deserialize;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use super::{
    draw::{Area, Canvas},
    motion::Pose,
    pen::{soften, Pen, Rgba},
    space::{Space, Transform3d},
    Element, Shape,
};
use crate::{Error, Result};

mod build;
pub mod camera;
pub mod curve;
mod form;
pub mod gpu;
mod halo;
pub mod mesh;
mod outline;
mod project;
mod surface;
mod svg;
mod vector;

pub use build::Material;
pub use camera::{Camera, Move, MoveKind};
pub use form::{Form, MAX_PATH};
pub use svg::MAX_LENGTH as MAX_DRAWING;

use build::Solid;
use camera::View;
use gpu::{Item, Mat4, Part};
use project::{flattened, framed, joined, product, projection, window, Moment, Placed, Window};
use vector::{length, sub};

/// Ce qu'on dessine des objets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Lit,
    /// Leur silhouette, sans ceux qui éclairent.
    Shadow,
    /// La lumière seule de ceux qui éclairent.
    Glow,
}

/// Couleur d'une pièce.
pub(super) const GOLD: Rgba = [232, 186, 78, 255];

/// Vers la lumière : en haut, un peu à gauche, devant.
const LIGHT: [f32; 3] = [-0.35, -0.545, 0.762];

/// Une ombre est floue : le quart de la taille suffit.
const SHADOW_SCALE: f32 = 0.25;

/// Temps de pose de part et d'autre d'une image, et angle parcouru pendant ce temps à partir
/// duquel un objet paraît flou.
const SHUTTER: f32 = 1.0 / 180.0;
const FAST: f32 = 1.5;

/// Instants mélangés au plus pour un mouvement vif : chacun est une image entière.
const MAX_MOMENTS: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Card,
    Phone,
    Coin,
    Plane,
}

/// Sol d'une scène en volume : il ne montre que les ombres.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Ground {
    /// Hauteur, en fraction de l'image.
    pub y: f32,
    pub opacity: f32,
    pub blur: f32,
}

impl Default for Ground {
    fn default() -> Self {
        Self {
            y: 0.75,
            opacity: 0.45,
            blur: 26.0,
        }
    }
}

fn channels(color: Rgba) -> [f32; 4] {
    color.map(|c| f32::from(c) / 255.0)
}

impl Element {
    pub(super) fn is_solid(&self) -> bool {
        matches!(
            self.shape,
            Shape::Solid { .. }
                | Shape::ExtrudeText { .. }
                | Shape::Form { .. }
                | Shape::Object { .. }
                | Shape::Scene3d { .. }
        )
    }

    /// Place dans ce qui le contient, à un instant.
    fn placed(&self, pose: &Pose, frame: (f32, f32)) -> Placed {
        let mut space = pose.space.unwrap_or_default();
        space.turn -= pose.rotation;

        let [x, y, z] = self.transform3d.as_ref().map_or([0.0; 3], |t| t.position);
        Placed {
            at: [
                (pose.x - 0.5) * frame.0 + pose.dx + x,
                (pose.y - 0.5) * frame.1 + pose.dy + y,
                space.z + z,
            ],
            space,
            scale: pose.scale.max(0.001),
            within: None,
        }
    }
}

/// Objet d'un seul tenant, et les éléments dans lesquels il est rangé.
#[derive(Clone)]
struct Piece<'a> {
    /// Du plus grand au plus petit ; le dernier est l'objet lui-même.
    chain: Vec<&'a Element>,
    opacity: f32,
    scale: f32,
    progress: f32,
}

impl<'a> Piece<'a> {
    const fn empty() -> Self {
        Self {
            chain: Vec::new(),
            opacity: 1.0,
            scale: 1.0,
            progress: 1.0,
        }
    }

    /// Ajoute à `all` ce qui se voit de cet élément.
    fn gather(&self, element: &'a Element, t: f32, all: &mut Vec<Self>) {
        let Some(pose) = element.pose(t) else { return };
        if pose.opacity <= 0.001 || pose.scale <= 0.0 {
            return;
        }

        let mut piece = self.clone();
        piece.chain.push(element);
        piece.opacity *= pose.opacity;
        piece.scale *= pose.scale;
        piece.progress *= pose.progress;

        match &element.shape {
            Shape::Object { children } => {
                for child in children {
                    piece.gather(child, t, all);
                }
            }
            _ => all.push(piece),
        }
    }

    /// Place à l'instant `t`, dans `base`. `now` : instant où tout est visible.
    fn placed(&self, t: f32, now: f32, frame: (f32, f32), base: Option<&Placed>) -> Placed {
        let mut within = base.cloned();
        for element in &self.chain {
            let pose = element.pose(t).or_else(|| element.pose(now));
            let mut own = element.placed(&pose.unwrap_or(Pose::still()), frame);
            own.within = within.map(Box::new);
            within = Some(own);
        }
        within.unwrap_or_default()
    }
}

impl Canvas<'_> {
    /// Objet seul : la caméra lui fait face, et son ombre tombe derrière lui, comme pour un
    /// élément plat mis en perspective. `pen` est à sa place.
    pub(super) fn solid(
        &self,
        pen: &mut Pen,
        element: &Element,
        (pose, space): (Pose, Space),
        area: Area,
        t: f32,
    ) -> Result<()> {
        let usual = Transform3d::default();
        let look = element.transform3d.as_ref().unwrap_or(&usual);

        // Sa place, sa taille et son opacité sont déjà celles du pinceau.
        let root = Piece {
            progress: pose.progress,
            ..Piece::empty()
        };
        let mut pieces = Vec::new();
        let leaf = match &element.shape {
            Shape::Object { children } => {
                for child in children {
                    root.gather(child, t, &mut pieces);
                }
                None
            }
            _ => {
                pieces.push(root);
                Some(element)
            }
        };
        let (solids, pieces) = self.built(pen, pieces, leaf, area, t)?;
        if solids.is_empty() {
            return Ok(());
        }

        let still = |space: Space| {
            let [x, y, z] = look.position;
            let z = (space.z + z).min(look.perspective.max(1.0) * 0.9);
            Placed {
                at: [x, y, z],
                space,
                scale: 1.0,
                within: None,
            }
        };
        let at = |moment: f32| -> Vec<Placed> {
            let space = element.pose(moment).and_then(|pose| pose.space);
            let base = still(space.or(pose.space).unwrap_or_default());
            pieces
                .iter()
                .map(|piece| piece.placed(moment, t, area.frame, Some(&base)))
                .collect()
        };

        let view = View::facing(look.perspective);
        let now = at(t);
        let moments = blurred(&now, &at(t - SHUTTER), &at(t + SHUTTER), 0.0, |_| view);

        let shadow = look.shadow.unwrap_or_default();
        if shadow.opacity > 0.0 {
            let (away, spread, opacity) = shadow.fall(&space);
            let place = pen
                .place
                .pre_translate(away.0, away.1)
                .pre_scale(spread, spread);
            let pixels = |place| projection(&view, place);
            let look = (shadow.blur, opacity);
            self.darken(pen, &solids, &now, pixels, place, look)?;
        }
        self.show(pen, &solids, &moments)
    }

    /// Plusieurs objets devant la même caméra. `pen` est au centre de la scène.
    pub(super) fn stage(&self, pen: &mut Pen, element: &Element, area: Area, t: f32) -> Result<()> {
        let Shape::Scene3d {
            camera,
            ground,
            children,
        } = &element.shape
        else {
            return Ok(());
        };

        let start = element.start();
        let view = |t: f32| camera.view(t, start, area.frame);
        let mut pieces = Vec::new();
        for child in children {
            Piece::empty().gather(child, t, &mut pieces);
        }

        // Du plus loin au plus proche : un objet à demi effacé laisse voir ceux de derrière.
        let eye = view(t).eye();
        let away = |piece: &Piece| -> f32 {
            let [x, y, z, _] = piece.placed(t, t, area.frame, None).model()[3];
            length(sub([x, y, z], eye))
        };
        pieces.sort_by(|a, b| away(b).total_cmp(&away(a)));

        let (solids, pieces) = self.built(pen, pieces, None, area, t)?;
        if solids.is_empty() {
            return Ok(());
        }

        let at = |moment: f32| -> Vec<Placed> {
            pieces
                .iter()
                .map(|piece| piece.placed(moment, t, area.frame, None))
                .collect()
        };
        let now = at(t);
        let (before, after) = (view(t - SHUTTER), view(t + SHUTTER));
        let swing = (before.yaw - after.yaw)
            .abs()
            .max((before.pitch - after.pitch).abs());
        let moments = blurred(&now, &at(t - SHUTTER), &at(t + SHUTTER), swing, |part| {
            view(t + SHUTTER * (2.0 * part - 1.0))
        });

        if let Some(ground) = ground.filter(|ground| ground.opacity > 0.0) {
            let flat = flattened((ground.y - 0.5) * area.frame.1);
            let pixels = |place| product(&projection(&view(t), place), &flat);
            let look = (ground.blur, ground.opacity);
            self.darken(pen, &solids, &now, pixels, pen.place, look)?;
        }
        self.show(pen, &solids, &moments)
    }

    /// Fabrique les objets, sans ceux qui n'ont encore rien à montrer. `leaf` : l'objet
    /// quand il est seul, hors de toute chaîne.
    fn built<'a>(
        &self,
        pen: &Pen,
        pieces: Vec<Piece<'a>>,
        leaf: Option<&Element>,
        area: Area,
        t: f32,
    ) -> Result<(Vec<Solid>, Vec<Piece<'a>>)> {
        let zoom = pen.place.sx.hypot(pen.place.ky).max(0.01);
        let (mut solids, mut kept) = (Vec::new(), Vec::new());

        for piece in pieces {
            let Some(element) = piece.chain.last().copied().or(leaf) else {
                continue;
            };
            let look = (piece.opacity, zoom * piece.scale, piece.progress);
            if let Some(solid) = self.build(element, look, area, t)? {
                solids.push(solid);
                kept.push(piece);
            }
        }
        Ok((solids, kept))
    }

    /// Objets en ombre, flous, sous le reste. `look` : flou et opacité.
    fn darken(
        &self,
        pen: &mut Pen,
        solids: &[Solid],
        placed: &[Placed],
        pixels: impl Fn(Transform) -> Mat4,
        place: Transform,
        (blur, opacity): (f32, f32),
    ) -> Result<()> {
        let small = |side: u32| ((side as f32 * SHADOW_SCALE).ceil() as u32).max(1);
        let size = (small(pen.pixmap.width()), small(pen.pixmap.height()));
        let pixels = pixels(place.post_scale(SHADOW_SCALE, SHADOW_SCALE));
        let blur = blur.clamp(0.0, 200.0) * place.sx.hypot(place.ky) * SHADOW_SCALE;
        let Some(area) = window(&pixels, solids, placed, size) else {
            return Ok(());
        };
        let area = area.widened((blur * 3.0).ceil() as u32 + 1, size);
        let drawn = self.render(solids, placed, &pixels, [0.0; 3], area, Look::Shadow)?;

        let mut shadow = pixmap(drawn, (area.width, area.height))?;
        soften(&mut shadow, blur);

        let paint = PixmapPaint {
            opacity: (opacity * pen.alpha).clamp(0.0, 1.0),
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        let grow = Transform::from_scale(1.0 / SHADOW_SCALE, 1.0 / SHADOW_SCALE)
            .pre_translate(area.left as f32, area.top as f32);
        pen.pixmap
            .draw_pixmap(0, 0, shadow.as_ref(), &paint, grow, None);
        Ok(())
    }

    /// Objets éclairés ; plusieurs instants se mélangent en un flou de mouvement.
    fn show(&self, pen: &mut Pen, solids: &[Solid], moments: &[Moment]) -> Result<()> {
        let size = (pen.pixmap.width(), pen.pixmap.height());
        let ready: Vec<(Mat4, &Moment, Window)> = moments
            .iter()
            .filter_map(|moment| {
                let pixels = projection(&moment.view, pen.place);
                let window = window(&pixels, solids, &moment.placed, size)?;
                Some((pixels, moment, window))
            })
            .collect();
        let Some(area) = ready.iter().map(|(.., window)| *window).reduce(joined) else {
            return Ok(());
        };

        let mut drawn = Vec::new();
        let mut sum: Vec<u16> = Vec::new();
        for (pixels, moment, _) in &ready {
            let eye = moment.view.eye();
            drawn = self.render(solids, &moment.placed, pixels, eye, area, Look::Lit)?;
            if moments.len() > 1 {
                sum.resize(drawn.len(), 0);
                for (sum, value) in sum.iter_mut().zip(&drawn) {
                    *sum += u16::from(*value);
                }
            }
        }
        if moments.len() > 1 {
            let count = moments.len() as u16;
            drawn = sum
                .into_iter()
                .map(|v| ((v + count / 2) / count) as u8)
                .collect();
        }

        let paint = PixmapPaint {
            opacity: pen.alpha.clamp(0.0, 1.0),
            ..PixmapPaint::default()
        };
        let picture = pixmap(drawn, (area.width, area.height))?;
        pen.pixmap.draw_pixmap(
            area.left as i32,
            area.top as i32,
            picture.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );

        // Au milieu du mouvement.
        match moments.get(moments.len() / 2) {
            Some(moment) if solids.iter().any(|solid| solid.shines) => {
                self.glow(pen, solids, moment)
            }
            _ => Ok(()),
        }
    }

    fn render(
        &self,
        solids: &[Solid],
        placed: &[Placed],
        pixels: &Mat4,
        eye: [f32; 3],
        area: Window,
        look: Look,
    ) -> Result<Vec<u8>> {
        let gpu = self.gpu()?;
        let clip = framed(pixels, area);
        let mut parts = Vec::new();

        for (solid, placed) in solids.iter().zip(placed) {
            if look == Look::Shadow && solid.shines {
                continue;
            }

            let model = placed.model();
            let faces = solid.shape.mesh.layers.iter().flat_map(|layer| {
                let [face, edge] = solid.colors(layer);
                let (front, back) = (solid.front.as_ref(), solid.back.as_ref());
                [
                    (&layer.side, None, edge, solid.edge_finish, 1.0),
                    (&layer.back, back, face, solid.finish, -1.0),
                    (&layer.front, front, face, solid.finish, 1.0),
                ]
            });
            for (range, texture, color, finish, side) in faces {
                if range.is_empty() {
                    continue;
                }
                let picture = match look {
                    Look::Lit => texture.map(|texture| texture.picture(gpu)),
                    _ => None,
                };
                let (color, gloss) = match look {
                    Look::Glow if !solid.shines => ([0, 0, 0, 255], 0.0),
                    _ => (color, finish.gloss),
                };
                let span = texture.map_or((0.0, 0.0), |texture| texture.span());
                parts.push(Part {
                    shape: &solid.shape,
                    range: range.clone(),
                    item: Item {
                        clip,
                        model,
                        eye: [eye[0], eye[1], eye[2], 1.0],
                        light: [LIGHT[0], LIGHT[1], LIGHT[2], 0.0],
                        color: channels(color),
                        finish: [finish.ambient, finish.diffuse, gloss, finish.sharpness],
                        extra: [
                            finish.metal,
                            solid.opacity,
                            f32::from(u8::from(picture.is_some())),
                            side,
                        ],
                        span: [span.0, span.1, 0.0, 0.0],
                    },
                    picture,
                });
            }
        }

        gpu.draw((area.width, area.height), &parts, look == Look::Shadow)
    }
}

/// Instants dont la moyenne donne un flou de mouvement ; un seul si rien ne tourne vite.
/// `swing` : angle que parcourt la caméra.
fn blurred(
    now: &[Placed],
    before: &[Placed],
    after: &[Placed],
    swing: f32,
    view: impl Fn(f32) -> View,
) -> Vec<Moment> {
    let turned = before
        .iter()
        .zip(after)
        .map(|(a, b)| a.turned(b))
        .fold(swing, f32::max);

    shutter(turned)
        .map(|part| match part {
            None => Moment {
                view: view(0.5),
                placed: now.to_vec(),
            },
            Some(part) => Moment {
                view: view(part),
                placed: before
                    .iter()
                    .zip(after)
                    .map(|(a, b)| Placed::between(a, b, part))
                    .collect(),
            },
        })
        .collect()
}

/// Instants à mélanger pour un angle parcouru pendant la pose : un seul s'il est petit.
fn shutter(swing: f32) -> impl Iterator<Item = Option<f32>> {
    let count = if swing > FAST {
        (swing / FAST * 1.5).ceil().clamp(3.0, MAX_MOMENTS) as usize
    } else {
        1
    };
    (0..count).map(move |i| (count > 1).then(|| (i as f32 + 0.5) / count as f32))
}

fn pixmap(pixels: Vec<u8>, size: (u32, u32)) -> Result<Pixmap> {
    tiny_skia::IntSize::from_wh(size.0, size.1)
        .and_then(|size| Pixmap::from_vec(pixels, size))
        .ok_or_else(|| Error::invalid("taille d'image impossible"))
}

// Intersection du segment texte-caméra avec la boîte dans le repère de l’objet.
fn hides(m: &Mat4, half: [f32; 3], eye: [f32; 3], p: [f32; 4]) -> bool {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for i in 0..3 {
        let norm = (0..3).map(|j| m[i][j] * m[i][j]).sum::<f32>();
        let dot = |q: &[f32]| (0..3).map(|j| (q[j] - m[3][j]) * m[i][j]).sum::<f32>() / norm;
        let start = dot(&p);
        let delta = dot(&eye) - start;
        if delta.abs() < 1e-6 {
            if start.abs() > half[i] {
                return false;
            }
            continue;
        }
        let a = (-half[i] - start) / delta;
        let b = (half[i] - start) / delta;
        lo = lo.max(a.min(b));
        hi = hi.min(a.max(b));
        if hi <= lo {
            return false;
        }
    }
    true
}

impl Canvas<'_> {
    /// Part cachée de chaque texte de plaque, instant par instant (pas : `STEP`).
    pub(super) fn inspect_stage(&self, e: &Element, area: Area, shares: &mut Vec<Hidden>) {
        let Shape::Scene3d {
            camera, children, ..
        } = &e.shape
        else {
            for child in e.children() {
                self.inspect_stage(child, area, shares);
            }
            return;
        };
        let duration = self.scene.duration.unwrap_or(1.);
        let step = (duration / 240.).max(STEP);
        let count = (duration / step).ceil().clamp(1., 240.) as usize;
        for i in 0..count {
            let t = i as f32 * step;
            if e.pose(t).is_none() {
                continue;
            }
            let eye = camera.view(t, e.start(), area.frame).eye();
            let mut pieces = Vec::new();
            for child in children {
                Piece::empty().gather(child, t, &mut pieces);
            }
            let mut blockers = Vec::new();
            let mut labels = Vec::new();
            for piece in pieces {
                let Some(item) = piece.chain.last() else {
                    continue;
                };
                let m = piece.placed(t, t, area.frame, None).model();
                let (w, h) = self.natural(item, area);
                if let Shape::Solid {
                    body,
                    thickness,
                    front,
                    ..
                } = &item.shape
                {
                    let d = self.plate(*body, (w, h), *thickness, front).thickness;
                    blockers.push((m, [w / 2., h / 2., d / 2.], *item));
                }
                match &item.shape {
                    Shape::Solid {
                        front, thickness, ..
                    } if matches!(front.shape, Shape::Board { .. }) => {
                        let local = Area {
                            frame: (w, h),
                            on_screen: false,
                        };
                        for child in front.children() {
                            let Shape::Text { text, .. } = &child.shape else {
                                continue;
                            };
                            let Some(pose) = child.pose(t) else { continue };
                            let (tw, th) = self.natural(child, local);
                            let centre = [
                                (pose.x - 0.5) * w + pose.dx,
                                (pose.y - 0.5) * h + pose.dy,
                                thickness.unwrap_or(14.) / 2.,
                            ];
                            // La profondeur varie d’une extrémité à l’autre.
                            for i in 0..32 {
                                let mut p = centre;
                                p[0] += ((i as f32 + 0.5) / 32. - 0.5) * tw * pose.scale;
                                for y in [-0.18, 0., 0.18] {
                                    p[1] = centre[1] + y * th * pose.scale;
                                    labels.push((text, project::apply(&m, p), *item));
                                }
                            }
                        }
                    }
                    Shape::Form { form, .. } => {
                        // La boîte d’un tube courbe englobe surtout du vide.
                        let depth = match form {
                            Form::Sweep { .. } => continue,
                            Form::Box { depth, .. } => super::draw::length(*depth, area),
                            _ => w.min(h),
                        };
                        blockers.push((m, [w / 2., h / 2., depth / 2.], *item));
                    }
                    _ => {}
                }
            }
            // Points cachés sur points mesurés, par texte.
            let mut counts: Vec<(&String, usize, usize)> = Vec::new();
            for (text, p, owner) in labels {
                let hidden = blockers
                    .iter()
                    .any(|(m, h, item)| !std::ptr::eq(*item, owner) && hides(m, *h, eye, p));
                match counts.iter_mut().find(|(t, ..)| *t == text) {
                    Some((_, seen, covered)) => {
                        *seen += 1;
                        *covered += usize::from(hidden);
                    }
                    None => counts.push((text, 1, usize::from(hidden))),
                }
            }

            for (text, seen, covered) in counts {
                let share = covered as f32 / seen as f32;
                let index = match shares.iter().position(|h| &h.text == text) {
                    Some(index) => index,
                    None => {
                        shares.push(Hidden {
                            text: text.clone(),
                            shares: Vec::new(),
                        });
                        shares.len() - 1
                    }
                };
                shares[index].shares.push((t, share));
            }
        }
    }
}

/// Pas d'échantillonnage du masquage, en secondes.
pub(super) const STEP: f32 = 0.25;

/// Part d'un texte de plaque cachée par un objet plus proche, à chaque instant mesuré.
#[derive(Debug)]
pub(crate) struct Hidden {
    pub text: String,
    pub shares: Vec<(f32, f32)>,
}

impl Hidden {
    /// Plus longue durée pendant laquelle au moins `share` du texte reste caché.
    pub fn longest(&self, share: f32) -> f32 {
        let (mut best, mut run): (f32, Option<f32>) = (0.0, None);
        let mut last = f32::NEG_INFINITY;
        for &(t, s) in &self.shares {
            // Une plaque absente un instant interrompt le passage.
            let continuous = t - last <= STEP * 1.5;
            last = t;
            if s >= share {
                let start = match run {
                    Some(start) if continuous => start,
                    _ => t,
                };
                run = Some(start);
                best = best.max(t - start + STEP);
            } else {
                run = None;
            }
        }
        best
    }
}
