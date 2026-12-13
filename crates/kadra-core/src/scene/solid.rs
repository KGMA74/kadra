//! Objets en volume : carte, téléphone, pièce, plaque et texte épais, seuls ou réunis dans
//! une scène avec sa caméra et son sol.
//!
//! Leurs faces sont dessinées à plat comme le reste, puis posées sur des formes que la carte
//! graphique éclaire. Le résultat revient se placer dans le dessin, à son rang.

use std::sync::Arc;

use serde::Deserialize;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use super::{
    draw::{length, Area, Canvas},
    motion::Pose,
    pen::{blend, soften, Pen, Rgba},
    space::{Space, Texture, Transform3d},
    Element, Shape,
};
use crate::{Error, Result};

pub mod camera;
pub mod gpu;
pub mod mesh;
mod project;

pub use camera::{Camera, Move, MoveKind};

use camera::View;
use gpu::{Item, Mat4, Part};
use mesh::{Mesh, Plate};
use project::{flattened, framed, joined, product, projection, window, Moment, Placed, Window};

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

/// Façon dont une matière prend la lumière.
#[derive(Clone, Copy)]
struct Finish {
    ambient: f32,
    diffuse: f32,
    gloss: f32,
    sharpness: f32,
    metal: f32,
}

/// De face, la somme vaut 1 : les couleurs du dessin sont gardées.
const PLASTIC: Finish = Finish {
    ambient: 0.62,
    diffuse: 0.5,
    gloss: 0.4,
    sharpness: 48.0,
    metal: 0.0,
};
/// Un écran s'éclaire lui-même.
const GLASS: Finish = Finish {
    ambient: 0.84,
    diffuse: 0.21,
    gloss: 0.3,
    sharpness: 110.0,
    metal: 0.0,
};
const METAL: Finish = Finish {
    ambient: 0.7,
    diffuse: 0.4,
    gloss: 0.5,
    sharpness: 36.0,
    metal: 1.0,
};
const MATTE: Finish = Finish {
    ambient: 0.7,
    diffuse: 0.4,
    gloss: 0.14,
    sharpness: 24.0,
    metal: 0.0,
};

/// Objet prêt à dessiner.
struct Solid {
    shape: Arc<gpu::Shape>,
    front: Option<Arc<Texture>>,
    back: Option<Arc<Texture>>,

    /// Couleur de la tranche, et celle des faces sans image.
    edge: Rgba,
    face: Rgba,
    finish: Finish,
    edge_finish: Finish,
    opacity: f32,
}

fn channels(color: Rgba) -> [f32; 4] {
    color.map(|c| f32::from(c) / 255.0)
}

impl Element {
    pub(super) fn is_solid(&self) -> bool {
        matches!(
            self.shape,
            Shape::Solid { .. } | Shape::ExtrudeText { .. } | Shape::Scene3d { .. }
        )
    }
}

impl Canvas<'_> {
    /// Objet seul : la caméra lui fait face, et son ombre tombe derrière lui, comme pour un
    /// élément plat mis en perspective. `pen` est à sa place.
    pub(super) fn solid(
        &self,
        pen: &mut Pen,
        element: &Element,
        space: Space,
        area: Area,
        t: f32,
    ) -> Result<()> {
        let usual = Transform3d::default();
        let look = element.transform3d.as_ref().unwrap_or(&usual);
        let zoom = pen.place.sx.hypot(pen.place.ky).max(0.01);
        let solids = [self.build(element, 1.0, zoom, area, t)?];

        let still = |space: Space| Placed {
            at: [0.0, 0.0, space.z.min(look.perspective.max(1.0) * 0.9)],
            space,
            scale: 1.0,
        };
        let at = |t: f32| element.pose(t).and_then(|pose| pose.space);
        let before = at(t - SHUTTER).unwrap_or(space);
        let after = at(t + SHUTTER).unwrap_or(space);
        let view = View::facing(look.perspective);
        let moments: Vec<Moment> = shutter(before.distance(&after))
            .map(|part| Moment {
                view,
                placed: vec![still(match part {
                    Some(part) => before.towards(&after, part),
                    None => space,
                })],
            })
            .collect();

        let shadow = look.shadow.unwrap_or_default();
        if shadow.opacity > 0.0 {
            let (away, spread, opacity) = shadow.fall(&space);
            let place = pen
                .place
                .pre_translate(away.0, away.1)
                .pre_scale(spread, spread);
            let pixels = |place| projection(&view, place);
            self.darken(
                pen,
                &solids,
                &[still(space)],
                pixels,
                place,
                (shadow.blur, opacity),
            )?;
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

        let zoom = pen.place.sx.hypot(pen.place.ky).max(0.01);
        let start = element.start();
        let place = |pose: &Pose| Placed {
            at: [
                (pose.x - 0.5) * area.frame.0 + pose.dx,
                (pose.y - 0.5) * area.frame.1 + pose.dy,
                pose.space.map_or(0.0, |space| space.z),
            ],
            space: {
                let mut space = pose.space.unwrap_or_default();
                space.turn -= pose.rotation;
                space
            },
            scale: pose.scale.max(0.001),
        };

        let shown: Vec<(&Element, Pose)> = children
            .iter()
            .filter_map(|child| Some((child, child.pose(t)?)))
            .filter(|(_, pose)| pose.opacity > 0.001 && pose.scale > 0.0)
            .collect();
        if shown.is_empty() {
            return Ok(());
        }

        let at = |t: f32| -> Moment {
            Moment {
                view: camera.view(t, start, area.frame),
                placed: shown
                    .iter()
                    .map(|(child, pose)| place(&child.pose(t).unwrap_or(*pose)))
                    .collect(),
            }
        };
        let now = at(t);

        // Du plus loin au plus proche : un objet à demi effacé laisse voir ceux de derrière.
        let eye = now.view.eye();
        let away = |placed: &Placed| -> f32 {
            (0..3).map(|i| (placed.at[i] - eye[i]).powi(2)).sum::<f32>()
        };
        let mut order: Vec<usize> = (0..shown.len()).collect();
        order.sort_by(|a, b| away(&now.placed[*b]).total_cmp(&away(&now.placed[*a])));
        let sorted = |moment: Moment| Moment {
            view: moment.view,
            placed: order.iter().map(|i| moment.placed[*i]).collect(),
        };

        let solids = order
            .iter()
            .map(|index| {
                let (child, pose) = &shown[*index];
                self.build(child, pose.opacity, zoom * pose.scale, area, t)
            })
            .collect::<Result<Vec<_>>>()?;

        let (before, after) = (sorted(at(t - SHUTTER)), sorted(at(t + SHUTTER)));
        let now = sorted(now);
        let turned = before
            .placed
            .iter()
            .zip(&after.placed)
            .map(|(a, b)| a.space.distance(&b.space))
            .fold(0.0, f32::max);
        let swing = turned
            .max((before.view.yaw - after.view.yaw).abs())
            .max((before.view.pitch - after.view.pitch).abs());

        let moments: Vec<Moment> = shutter(swing)
            .map(|part| match part {
                None => Moment {
                    view: now.view,
                    placed: now.placed.clone(),
                },
                Some(part) => Moment {
                    view: camera.view(t - SHUTTER + 2.0 * SHUTTER * part, start, area.frame),
                    placed: before
                        .placed
                        .iter()
                        .zip(&after.placed)
                        .map(|(a, b)| Placed::between(a, b, part))
                        .collect(),
                },
            })
            .collect();

        if let Some(ground) = ground.filter(|ground| ground.opacity > 0.0) {
            let flat = flattened((ground.y - 0.5) * area.frame.1);
            let pixels = |place| product(&projection(&now.view, place), &flat);
            let look = (ground.blur, ground.opacity);
            self.darken(pen, &solids, &now.placed, pixels, pen.place, look)?;
        }
        self.show(pen, &solids, &moments)
    }

    fn build(
        &self,
        element: &Element,
        opacity: f32,
        zoom: f32,
        area: Area,
        t: f32,
    ) -> Result<Solid> {
        let key = std::ptr::from_ref(element) as usize;
        let size = self.natural(element, area);

        match &element.shape {
            Shape::Solid {
                body,
                thickness,
                front,
                back,
                edge,
            } => {
                let plate = self.plate(*body, size, *thickness, front);
                let shape = self.shape(key, || Ok(Mesh::plate(plate)))?;
                let skin = |face: &Element| -> Result<Arc<Texture>> {
                    self.texture(face, 1.0, zoom, Some(size), area, t)
                };
                let (finish, edge_finish) = match body {
                    Body::Card => (PLASTIC, PLASTIC),
                    Body::Phone => (GLASS, METAL),
                    Body::Coin => (METAL, METAL),
                    Body::Plane => (MATTE, MATTE),
                };

                let edge = match edge {
                    Some(color) => self.kit.color(color),
                    None => self.edge(*body, element),
                };
                Ok(Solid {
                    shape,
                    front: Some(skin(front)?),
                    back: back.as_deref().map(skin).transpose()?,
                    edge,
                    face: edge,
                    finish,
                    edge_finish,
                    opacity,
                })
            }

            Shape::ExtrudeText {
                text, depth, edge, ..
            } => {
                let ink = self.ink(element, area);
                let depth = length(depth.unwrap_or(0.22 * ink.size), area);
                let shape = self.shape(key, || {
                    let path = ink
                        .outline(text)
                        .ok_or_else(|| Error::invalid("un texte extrudé ne peut pas être vide"))?;
                    Mesh::letters(&path, depth)
                })?;

                let side = match edge {
                    Some(color) => self.kit.color(color),
                    None => blend(ink.color, [0, 0, 0, 255], 0.45),
                };
                Ok(Solid {
                    shape,
                    front: None,
                    back: None,
                    edge: side,
                    face: ink.color,
                    finish: MATTE,
                    edge_finish: MATTE,
                    opacity,
                })
            }

            _ => Err(Error::invalid(
                "une scène en volume ne contient que card3d, phone3d, coin, plane et \
                 extrude_text",
            )),
        }
    }

    fn plate(
        &self,
        body: Body,
        (width, height): (f32, f32),
        thickness: Option<f32>,
        front: &Element,
    ) -> Plate {
        let (radius, usual, bevel) = match body {
            Body::Card => (
                self.kit.theme.radius.card_ratio * width,
                width * 0.018,
                width * 0.004,
            ),
            Body::Phone => (78.0, 52.0, 12.0),
            Body::Coin => (width / 2.0, width * 0.1, width * 0.014),
            Body::Plane => {
                let radius = match &front.shape {
                    Shape::Board { radius, .. } => *radius,
                    _ => 0.0,
                };
                (radius, 14.0, 2.5)
            }
        };

        Plate {
            width,
            height,
            radius,
            thickness: thickness.unwrap_or(usual).clamp(1.0, 2000.0),
            bevel,
            reeded: body == Body::Coin,
        }
    }

    /// Couleur de la tranche, d'après celle de l'objet.
    fn edge(&self, body: Body, element: &Element) -> Rgba {
        let own = element.color.as_deref().map(|color| self.kit.color(color));
        match body {
            Body::Card => {
                let [from, to] = self.kit.card_colors();
                blend(own.unwrap_or(blend(from, to, 0.5)), [255; 4], 0.18)
            }
            Body::Phone => own.unwrap_or([92, 96, 108, 255]),
            Body::Coin => blend(own.unwrap_or(GOLD), [0, 0, 0, 255], 0.12),
            Body::Plane => blend(
                own.unwrap_or_else(|| self.kit.color("on_accent")),
                [255; 4],
                0.2,
            ),
        }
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
        let drawn = self.render(solids, placed, &pixels, [0.0; 3], area, true)?;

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
            drawn = self.render(solids, &moment.placed, pixels, eye, area, false)?;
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
        Ok(())
    }

    fn render(
        &self,
        solids: &[Solid],
        placed: &[Placed],
        pixels: &Mat4,
        eye: [f32; 3],
        area: Window,
        shade: bool,
    ) -> Result<Vec<u8>> {
        let gpu = self.gpu()?;
        let clip = framed(pixels, area);
        let mut parts = Vec::new();

        for (solid, placed) in solids.iter().zip(placed) {
            let mesh = &solid.shape.mesh;
            let faces = [
                (&mesh.side, None, solid.edge, solid.edge_finish, 1.0),
                (
                    &mesh.back,
                    solid.back.as_ref(),
                    solid.face,
                    solid.finish,
                    -1.0,
                ),
                (
                    &mesh.front,
                    solid.front.as_ref(),
                    solid.face,
                    solid.finish,
                    1.0,
                ),
            ];
            for (range, texture, color, finish, side) in faces {
                let picture = match shade {
                    true => None,
                    false => texture.map(|texture| texture.picture(gpu)),
                };
                let span = texture.map_or((0.0, 0.0), |texture| texture.span());
                parts.push(Part {
                    shape: &solid.shape,
                    range: range.clone(),
                    item: Item {
                        clip,
                        model: placed.model(),
                        eye: [eye[0], eye[1], eye[2], 1.0],
                        light: [LIGHT[0], LIGHT[1], LIGHT[2], 0.0],
                        color: channels(color),
                        finish: [
                            finish.ambient,
                            finish.diffuse,
                            finish.gloss,
                            finish.sharpness,
                        ],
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

        gpu.draw((area.width, area.height), &parts, shade)
    }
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
