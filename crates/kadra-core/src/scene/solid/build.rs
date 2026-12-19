//! Fabrication d'un objet en volume : sa forme, ses faces, ses couleurs et sa matière.

use std::sync::Arc;

use serde::Deserialize;

use super::{
    super::{
        draw::{length, Area, Canvas},
        pen::{blend, Rgba},
        space::Texture,
        Element, Shape,
    },
    gpu,
    mesh::{Mesh, Plate},
    Body, GOLD,
};
use crate::{Error, Result};

/// Matière que Claude peut choisir.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    #[default]
    Plastic,
    Glass,
    Metal,
    Matte,
    /// Éclaire au lieu d'être éclairée.
    Light,
}

impl Material {
    fn finish(self) -> Finish {
        match self {
            Self::Plastic => PLASTIC,
            Self::Glass => GLASS,
            Self::Metal => METAL,
            Self::Matte => MATTE,
            Self::Light => LIT,
        }
    }
}

/// Façon dont une matière prend la lumière.
#[derive(Clone, Copy)]
pub struct Finish {
    pub ambient: f32,
    pub diffuse: f32,
    pub gloss: f32,
    pub sharpness: f32,
    pub metal: f32,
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

const LIT: Finish = Finish {
    ambient: 1.0,
    diffuse: 0.0,
    gloss: 0.0,
    sharpness: 1.0,
    metal: 0.0,
};

/// Objet prêt à dessiner.
pub struct Solid {
    pub shape: Arc<gpu::Shape>,
    pub front: Option<Arc<Texture>>,
    pub back: Option<Arc<Texture>>,

    /// Couleur de la tranche, si elle est connue, et celle des faces sans image.
    pub edge: Option<Rgba>,
    pub face: Rgba,

    /// Les morceaux d'un dessin gardent leurs couleurs.
    pub own: bool,

    /// Un objet qui éclaire ne porte pas d'ombre.
    pub shines: bool,
    pub finish: Finish,
    pub edge_finish: Finish,
    pub opacity: f32,
}

impl Canvas<'_> {
    /// `zoom` : finesse de ses faces ; `progress` : ce qui en est déjà construit. Rien si
    /// l'objet n'a encore rien à montrer.
    pub(super) fn build(
        &self,
        element: &Element,
        (opacity, zoom, progress): (f32, f32, f32),
        area: Area,
        t: f32,
    ) -> Result<Option<Solid>> {
        let key = std::ptr::from_ref(element) as usize;

        let solid = match &element.shape {
            Shape::Solid {
                body,
                thickness,
                front,
                back,
                edge,
            } => {
                let size = self.natural(element, area);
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
                Solid {
                    shape,
                    front: Some(skin(front)?),
                    back: back.as_deref().map(skin).transpose()?,
                    edge: Some(edge),
                    face: edge,
                    own: true,
                    shines: false,
                    finish,
                    edge_finish,
                    opacity,
                }
            }

            Shape::ExtrudeText {
                text,
                depth,
                edge,
                finish,
                ..
            } => {
                let ink = self.ink(element, area);
                let depth = length(depth.unwrap_or(0.22 * ink.size), area);
                let shape = self.shape(key, || {
                    let path = ink
                        .outline(text)
                        .ok_or_else(|| Error::invalid("un texte extrudé ne peut pas être vide"))?;
                    Mesh::letters(&path, depth)
                })?;

                let finish = finish.unwrap_or(Material::Matte);
                self.plain(shape, ink.color, edge.as_deref(), finish, opacity)
            }

            Shape::Form { form, finish, edge } => {
                let make = |part: f32| {
                    let drawing = form.drawing().map(|name| self.drawing(name)).transpose()?;
                    form.mesh(part, drawing, |value| length(value, area))
                };
                let shape = if form.grows() && progress < 1.0 {
                    if progress <= 0.0 {
                        return Ok(None);
                    }
                    // En construction, la forme change à chaque image.
                    let mesh = make(progress)?;
                    if mesh.indices.is_empty() {
                        return Ok(None);
                    }
                    Arc::new(self.gpu()?.shape(mesh))
                } else {
                    self.shape(key, || make(1.0))?
                };

                let color = element.color.as_deref().unwrap_or("accent");
                let mut solid = self.plain(
                    shape,
                    self.kit.color(color),
                    edge.as_deref(),
                    *finish,
                    opacity,
                );
                // Une couleur demandée remplace celles du dessin.
                solid.own = element.color.is_none();
                solid
            }

            _ => return Err(Error::invalid("cet élément n'est pas un objet en volume")),
        };

        Ok(Some(solid))
    }

    /// Objet sans image.
    fn plain(
        &self,
        shape: Arc<gpu::Shape>,
        face: Rgba,
        edge: Option<&str>,
        material: Material,
        opacity: f32,
    ) -> Solid {
        Solid {
            shape,
            front: None,
            back: None,
            edge: edge.map(|color| self.kit.color(color)),
            face,
            own: true,
            shines: material == Material::Light,
            finish: material.finish(),
            edge_finish: material.finish(),
            opacity,
        }
    }

    pub(in crate::scene) fn plate(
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
}

impl Solid {
    /// Couleurs d'un morceau : ses faces, puis sa tranche.
    pub fn colors(&self, layer: &super::mesh::Layer) -> [Rgba; 2] {
        let face = layer.color.filter(|_| self.own).unwrap_or(self.face);
        // Une face plate se détache de sa tranche ; une forme ronde n'a qu'une couleur.
        let edge = if layer.front.is_empty() || self.shines {
            face
        } else {
            blend(face, [0, 0, 0, 255], 0.45)
        };
        [face, self.edge.unwrap_or(edge)]
    }
}
