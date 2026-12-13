//! Formes que Claude décrit : volumes simples, profils qui tournent ou suivent un chemin,
//! tracés épaissis, triangles calculés.

use serde::Deserialize;
use tiny_skia::Transform;

use super::{
    curve::{curve, cut},
    mesh::{Layer, Mesh, Plate},
    surface::{ring, rounded, Axis},
    svg,
    vector::Vec3,
};
use crate::{Error, Result};

/// Points d'une forme, au plus : au-delà, la scène deviendrait trop lourde à décrire.
const MAX_POINTS: usize = 20_000;
const MAX_INDICES: usize = 120_000;
pub const MAX_PATH: usize = 500;

/// Points d'un profil rond.
const ROUND: usize = 28;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Form {
    Box {
        #[serde(default = "usual")]
        width: f32,
        #[serde(default = "usual")]
        height: f32,
        #[serde(default = "usual")]
        depth: f32,
        #[serde(default)]
        bevel: Option<f32>,
    },

    Sphere {
        #[serde(default = "half")]
        radius: f32,
    },

    Cylinder {
        #[serde(default = "half")]
        radius: f32,
        #[serde(default = "usual")]
        height: f32,
        #[serde(default)]
        bevel: Option<f32>,
    },

    Cone {
        #[serde(default = "half")]
        radius: f32,
        /// Rayon du haut ; nul, c'est une pointe.
        #[serde(default)]
        top: f32,
        #[serde(default = "usual")]
        height: f32,
        #[serde(default)]
        bevel: Option<f32>,
    },

    /// Anneau face à la caméra.
    Torus {
        #[serde(default = "half")]
        radius: f32,
        #[serde(default)]
        thickness: Option<f32>,
        #[serde(default = "turn")]
        angle: f32,
    },

    /// Profil `[rayon, hauteur]` qui tourne autour de l'axe vertical.
    Lathe {
        profile: Vec<[f32; 2]>,
        #[serde(default = "turn")]
        angle: f32,
        #[serde(default)]
        smooth: bool,
    },

    /// Profil qui suit un chemin : rond (`radius`), plat (`width` et `height`) ou donné.
    Sweep {
        path: Vec<Vec3>,
        #[serde(default)]
        radius: Option<f32>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
        #[serde(default)]
        profile: Vec<[f32; 2]>,
        #[serde(default = "yes")]
        smooth: bool,
        #[serde(default)]
        closed: bool,
    },

    /// Tracé épaissi : le `d` d'un tracé, ou un dessin SVG entier.
    Extrude {
        #[serde(default)]
        path: Option<String>,
        /// Le dessin lui-même, ou le nom de son fichier dans le projet.
        #[serde(default)]
        svg: Option<String>,
        /// Plus grand côté.
        #[serde(default = "logo")]
        size: f32,
        #[serde(default)]
        depth: Option<f32>,
    },

    Mesh {
        positions: Vec<Vec3>,
        indices: Vec<u32>,
        /// Plus grand côté ; la forme est alors aussi recentrée.
        #[serde(default)]
        size: Option<f32>,
    },
}

fn usual() -> f32 {
    300.0
}

fn half() -> f32 {
    150.0
}

fn logo() -> f32 {
    500.0
}

fn turn() -> f32 {
    360.0
}

fn yes() -> bool {
    true
}

impl Form {
    pub fn numbers(&self) -> Vec<f32> {
        let some = |value: &Option<f32>| value.unwrap_or(0.0);
        match self {
            Self::Box {
                width,
                height,
                depth,
                bevel,
            } => vec![*width, *height, *depth, some(bevel)],
            Self::Sphere { radius } => vec![*radius],
            Self::Cylinder {
                radius,
                height,
                bevel,
            } => vec![*radius, *height, some(bevel)],
            Self::Cone {
                radius,
                top,
                height,
                bevel,
            } => vec![*radius, *top, *height, some(bevel)],
            Self::Torus {
                radius,
                thickness,
                angle,
            } => vec![*radius, some(thickness), *angle],
            Self::Lathe { profile, angle, .. } => {
                profile.iter().flatten().copied().chain([*angle]).collect()
            }
            Self::Sweep {
                path,
                radius,
                width,
                height,
                profile,
                ..
            } => path
                .iter()
                .flatten()
                .chain(profile.iter().flatten())
                .copied()
                .chain([some(radius), some(width), some(height)])
                .collect(),
            Self::Extrude { size, depth, .. } => vec![*size, some(depth)],
            Self::Mesh {
                positions, size, ..
            } => positions
                .iter()
                .flatten()
                .copied()
                .chain([some(size)])
                .collect(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        // Des points qui tiennent dans deux pixels ne se verraient pas.
        let visible = |most: f32| {
            if most > 2.0 {
                return Ok(());
            }
            Err(Error::invalid(
                "les points d'une forme sont en pixels, par exemple 300 : ceux-ci sont trop \
                 petits pour être vus",
            ))
        };
        let farthest =
            |points: &mut dyn Iterator<Item = f32>| points.fold(0.0, |m: f32, v| m.max(v.abs()));

        match self {
            Self::Lathe { profile, .. } => {
                if !(2..=MAX_PATH).contains(&profile.len()) {
                    return Err(Error::invalid(format!(
                        "un profil a de 2 à {MAX_PATH} points"
                    )));
                }
                if profile.iter().any(|[radius, _]| *radius < 0.0) {
                    return Err(Error::invalid(
                        "un profil est fait de [rayon, hauteur], rayon positif",
                    ));
                }
                visible(farthest(&mut profile.iter().flatten().copied()))
            }

            Self::Sweep { path, profile, .. } => {
                if !(2..=MAX_PATH).contains(&path.len()) {
                    return Err(Error::invalid(format!(
                        "un chemin a de 2 à {MAX_PATH} points"
                    )));
                }
                if !profile.is_empty() && !(3..=MAX_PATH).contains(&profile.len()) {
                    return Err(Error::invalid(format!(
                        "un profil a de 3 à {MAX_PATH} points"
                    )));
                }
                visible(farthest(&mut path.iter().flatten().copied()))
            }

            Self::Extrude { path, svg, .. } => {
                if path.is_some() == svg.is_some() {
                    return Err(Error::invalid("extrude prend path ou svg, pas les deux"));
                }
                let long = path.iter().chain(svg).map(String::len).max();
                if long.unwrap_or(0) > svg::MAX_LENGTH {
                    return Err(Error::invalid("un dessin SVG fait 1 Mo au plus"));
                }
                Ok(())
            }

            Self::Mesh {
                positions,
                indices,
                size,
            } => {
                if !(3..=MAX_POINTS).contains(&positions.len()) {
                    return Err(Error::invalid(format!(
                        "positions a de 3 à {MAX_POINTS} points"
                    )));
                }
                if indices.is_empty() || indices.len() % 3 != 0 || indices.len() > MAX_INDICES {
                    return Err(Error::invalid(format!(
                        "indices va par trois, un triangle à la fois, {MAX_INDICES} au plus"
                    )));
                }
                if let Some(wrong) = indices.iter().find(|i| **i as usize >= positions.len()) {
                    return Err(Error::invalid(format!(
                        "indices cite le point {wrong}, mais positions s'arrête à {}",
                        positions.len() - 1
                    )));
                }
                match size {
                    Some(_) => Ok(()),
                    None => visible(farthest(&mut positions.iter().flatten().copied())),
                }
            }

            _ => Ok(()),
        }
    }

    /// Fichier de dessin à lire dans le projet.
    pub fn drawing(&self) -> Option<&str> {
        match self {
            Self::Extrude { svg: Some(svg), .. } if !svg.trim_start().starts_with('<') => Some(svg),
            _ => None,
        }
    }

    /// Largeur et hauteur approchées, pour la ranger dans une pile. `length` : taille donnée
    /// en fraction ou en pixels, vers des pixels.
    pub fn extent(&self, length: impl Fn(f32) -> f32) -> (f32, f32) {
        let widest = |values: &mut dyn Iterator<Item = f32>| {
            2.0 * values.fold(0.0, |most: f32, v| most.max(v.abs()))
        };
        match self {
            Self::Box { width, height, .. } => (length(*width), length(*height)),
            Self::Sphere { radius } => (2.0 * length(*radius), 2.0 * length(*radius)),
            Self::Cylinder { radius, height, .. } => (2.0 * length(*radius), length(*height)),
            Self::Cone {
                radius,
                top,
                height,
                ..
            } => (2.0 * length(*radius).max(length(*top)), length(*height)),
            Self::Torus {
                radius, thickness, ..
            } => {
                let side = 2.0 * length(*radius) + tube(length(*radius), thickness.map(&length));
                (side, side)
            }
            Self::Lathe { profile, .. } => (
                widest(&mut profile.iter().map(|p| p[0])),
                widest(&mut profile.iter().map(|p| p[1])),
            ),
            Self::Sweep { path, .. } => (
                widest(&mut path.iter().map(|p| p[0])),
                widest(&mut path.iter().map(|p| p[1])),
            ),
            Self::Extrude { size, .. } => (length(*size), length(*size)),
            Self::Mesh {
                positions, size, ..
            } => match size {
                Some(size) => (length(*size), length(*size)),
                None => (
                    widest(&mut positions.iter().map(|p| p[0])),
                    widest(&mut positions.iter().map(|p| p[1])),
                ),
            },
        }
    }

    /// La forme ne se construit peu à peu que si elle a un début et une fin.
    pub fn grows(&self) -> bool {
        matches!(
            self,
            Self::Torus { .. } | Self::Lathe { .. } | Self::Sweep { .. } | Self::Mesh { .. }
        )
    }

    /// `part` : ce qui est déjà construit, de 0 à 1. `drawing` : contenu du fichier demandé.
    pub fn mesh(
        &self,
        part: f32,
        drawing: Option<&str>,
        length: impl Fn(f32) -> f32,
    ) -> Result<Mesh> {
        let size = |value: f32| length(value).clamp(1.0, 8000.0);

        Ok(match self {
            Self::Box {
                width,
                height,
                depth,
                bevel,
            } => {
                let (width, height, depth) = (size(*width), size(*height), size(*depth));
                let least = width.min(height).min(depth);
                let bevel = bevel.map_or(least * 0.04, &length).clamp(0.2, least * 0.45);
                let mut mesh = Mesh::plate(Plate {
                    width,
                    height,
                    radius: bevel,
                    thickness: depth,
                    bevel,
                    reeded: false,
                });
                // Toutes ses faces ont la même couleur.
                mesh.layers = vec![Layer {
                    side: 0..mesh.indices.len() as u32,
                    ..Layer::default()
                }];
                mesh
            }

            Self::Sphere { radius } => {
                let radius = size(*radius);
                let steps = 48;
                let profile: Vec<[f32; 2]> = (0..=steps)
                    .map(|i| {
                        let angle = std::f32::consts::PI * i as f32 / steps as f32;
                        [radius * angle.sin().max(0.0), -radius * angle.cos()]
                    })
                    .collect();
                Mesh::lathe(&profile, 360.0, Axis::Upright, false)
            }

            Self::Cylinder {
                radius,
                height,
                bevel,
            } => pillar(
                size(*radius),
                size(*radius),
                size(*height),
                bevel.map(&length),
            ),
            Self::Cone {
                radius,
                top,
                height,
                bevel,
            } => {
                let top = length(*top).clamp(0.0, 8000.0);
                pillar(top, size(*radius), size(*height), bevel.map(&length))
            }

            Self::Torus {
                radius,
                thickness,
                angle,
            } => {
                let radius = size(*radius);
                let half = tube(radius, thickness.map(&length)) / 2.0;
                let profile: Vec<[f32; 2]> = ring(half, ROUND)
                    .iter()
                    .map(|[x, y]| [radius + x, *y])
                    .collect();
                Mesh::lathe(&profile, angle * part, Axis::Facing, true)
            }

            Self::Lathe {
                profile,
                angle,
                smooth,
            } => {
                let line: Vec<Vec3> = profile.iter().map(|[r, y]| [*r, *y, 0.0]).collect();
                let line: Vec<[f32; 2]> = curve(&line, *smooth, false)
                    .iter()
                    .map(|p| [p[0].max(0.0), p[1]])
                    .collect();
                Mesh::lathe(&line, angle * part, Axis::Upright, false)
            }

            Self::Sweep {
                path,
                radius,
                width,
                height,
                profile,
                smooth,
                closed,
            } => {
                let path = cut(&curve(path, *smooth, *closed), part);
                let flat = width.is_some() || height.is_some();
                let outline = if !profile.is_empty() {
                    profile.clone()
                } else if flat {
                    let wide = size(width.or(*height).unwrap_or(40.0)) / 2.0;
                    let tall = size(height.unwrap_or(14.0)) / 2.0;
                    vec![[-wide, -tall], [wide, -tall], [wide, tall], [-wide, tall]]
                } else {
                    ring(size(radius.unwrap_or(16.0)), ROUND)
                };

                // Un tube est rond : rien à garder droit.
                let level = flat || !profile.is_empty();
                Mesh::sweep(&path, &outline, level, *closed && part >= 1.0)
            }

            Self::Extrude {
                path,
                svg,
                size: side,
                depth,
            } => {
                let drawn = match (path, svg) {
                    (Some(path), _) => svg::read_path(path)?,
                    (_, Some(svg)) => svg::read(drawing.unwrap_or(svg))?,
                    _ => return Err(Error::invalid("extrude prend path ou svg, pas les deux")),
                };
                let side = size(*side);
                let depth = depth.map_or(side * 0.14, &length).clamp(1.0, 4000.0);
                logo_mesh(drawn, side, depth, path.is_none())?
            }

            Self::Mesh {
                positions,
                indices,
                size: side,
            } => {
                let points = match side {
                    Some(side) => fitted(positions, size(*side)),
                    None => positions.clone(),
                };
                let triangles: Vec<[u32; 3]> = indices
                    .chunks_exact(3)
                    .map(|t| [t[0], t[1], t[2]])
                    .collect();
                let built = (triangles.len() as f32 * part).ceil() as usize;
                Mesh::free(&points, &triangles[..built.min(triangles.len())], true)
            }
        })
    }
}

/// Épaisseur d'un anneau.
fn tube(radius: f32, thickness: Option<f32>) -> f32 {
    thickness.unwrap_or(radius * 0.4).clamp(1.0, radius * 1.98)
}

/// Cylindre ou cône, debout.
fn pillar(top: f32, bottom: f32, height: f32, bevel: Option<f32>) -> Mesh {
    let usual = 0.05 * bottom.max(top).min(height);
    let half = height / 2.0;
    let mut corners = vec![[0.0, -half], [top, -half], [bottom, half], [0.0, half]];
    // Une pointe n'a pas de dessus.
    if top < 0.5 {
        corners.remove(1);
    }
    let profile = rounded(&corners, bevel.unwrap_or(usual).max(0.0));
    Mesh::lathe(&profile, 360.0, Axis::Upright, false)
}

/// Points recentrés, leur plus grand côté ramené à `side`.
fn fitted(points: &[Vec3], side: f32) -> Vec<Vec3> {
    let least = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).fold(f32::INFINITY, f32::min));
    let most = [0, 1, 2].map(|i| {
        points
            .iter()
            .map(|p| p[i])
            .fold(f32::NEG_INFINITY, f32::max)
    });
    let widest = (0..3).map(|i| most[i] - least[i]).fold(1e-6, f32::max);
    points
        .iter()
        .map(|p| [0, 1, 2].map(|i| (p[i] - (least[i] + most[i]) / 2.0) * side / widest))
        .collect()
}

/// Tracés épaissis, centrés. Ceux qui en recouvrent d'autres ressortent un peu : à la même
/// hauteur, leurs faces se mêleraient.
fn logo_mesh(drawn: Vec<svg::Drawn>, side: f32, depth: f32, colored: bool) -> Result<Mesh> {
    let bounds = drawn.iter().map(|d| d.path.bounds()).reduce(|a, b| {
        let (left, top) = (a.left().min(b.left()), a.top().min(b.top()));
        let (right, bottom) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
        tiny_skia::Rect::from_ltrb(left, top, right, bottom).unwrap_or(a)
    });
    let Some(bounds) = bounds else {
        return Err(Error::invalid(
            "un dessin vide ne peut pas être mis en volume",
        ));
    };
    let zoom = side / bounds.width().max(bounds.height()).max(1e-6);
    let (x, y) = (
        (bounds.left() + bounds.right()) / 2.0,
        (bounds.top() + bounds.bottom()) / 2.0,
    );
    let place = Transform::from_scale(zoom, zoom).pre_translate(-x, -y);

    let mut mesh = Mesh::default();
    let mut below: Vec<(tiny_skia::Rect, u16)> = Vec::new();
    for shape in drawn {
        let Some(path) = shape.path.transform(place) else {
            continue;
        };
        let bounds = path.bounds();
        let level = below
            .iter()
            .filter(|(other, _)| other.intersect(&bounds).is_some())
            .map(|(_, level)| level + 1)
            .max()
            .unwrap_or(0);
        below.push((bounds, level));

        let raise = (side * 0.012).clamp(0.5, 8.0) * f32::from(level);
        let mut part = Mesh::thick(&path, shape.rule, depth + 2.0 * raise)?;
        if colored {
            for layer in &mut part.layers {
                layer.color = Some(shape.color);
            }
        }
        mesh.join(part);
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        super::mesh::tests::{faces_outwards, is_closed},
        *,
    };

    fn form(value: serde_json::Value) -> Form {
        serde_json::from_value(value).unwrap()
    }

    fn mesh(value: serde_json::Value) -> Mesh {
        let form = form(value);
        form.validate().unwrap();
        form.mesh(1.0, None, |v| if v.abs() <= 2.0 { v * 1080.0 } else { v })
            .unwrap()
    }

    fn reach(value: serde_json::Value) -> [f32; 3] {
        mesh(value).reach.map(f32::round)
    }

    #[test]
    fn simple_volumes_have_their_size() {
        let cases = [
            (
                json!({ "kind": "box", "width": 400, "height": 0.1, "depth": 60 }),
                [200.0, 54.0, 30.0],
            ),
            (json!({ "kind": "sphere", "radius": 120 }), [120.0; 3]),
            (
                json!({ "kind": "cylinder", "radius": 50, "height": 300 }),
                [50.0, 150.0, 50.0],
            ),
            (
                json!({ "kind": "cone", "radius": 80, "height": 200, "bevel": 0 }),
                [80.0, 100.0, 80.0],
            ),
            (
                json!({ "kind": "torus", "radius": 150, "thickness": 40 }),
                [170.0, 170.0, 20.0],
            ),
        ];
        for (value, wanted) in cases {
            let mesh = mesh(value.clone());
            faces_outwards(&mesh);
            is_closed(&mesh);
            assert_eq!(mesh.reach.map(f32::round), wanted, "{value}");
        }
    }

    #[test]
    fn shapes_made_to_order() {
        let vase = json!({ "kind": "lathe", "smooth": true, "profile":
            [[0, 200], [90, 200], [140, 60], [50, -120], [80, -200]] });
        let bridge = json!({ "kind": "sweep", "width": 120, "height": 20, "path":
            [[-400, 100, 0], [0, -80, 0], [400, 100, 0]] });
        for value in [vase, bridge] {
            let mesh = mesh(value);
            faces_outwards(&mesh);
            is_closed(&mesh);
        }

        // Un cube écrit à la main, agrandi.
        let cube = json!({ "kind": "mesh", "size": 300,
            "positions": [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]],
            "indices": [0,1,2, 0,2,3, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 2,3,7, 2,7,6, 1,2,6, 1,6,5,
                        0,3,7, 0,7,4] });
        assert_eq!(reach(cube), [150.0; 3]);
    }

    #[test]
    fn a_path_is_built_little_by_little() {
        let form = form(json!({ "kind": "sweep", "radius": 10, "smooth": false,
            "path": [[0, 0, 0], [400, 0, 0]] }));
        assert!(form.grows());
        let built = |part: f32| form.mesh(part, None, |v| v).unwrap();
        assert_eq!(built(0.25).reach[0].round(), 100.0);
        assert_eq!(built(1.0).reach[0].round(), 400.0);
        is_closed(&built(0.25));
        assert!(built(0.0).indices.is_empty());
    }

    #[test]
    fn logos_are_centred_and_stacked() {
        let logo = mesh(json!({ "kind": "extrude", "size": 400, "depth": 60, "svg":
            "<svg xmlns='http://www.w3.org/2000/svg' width='200' height='100'>\
             <rect width='200' height='100' fill='#0000ff'/>\
             <circle cx='100' cy='50' r='20' fill='#ffffff'/></svg>" }));
        assert_eq!(logo.reach.map(f32::round), [200.0, 100.0, 35.0]);
        let colors: Vec<_> = logo.layers.iter().map(|l| l.color).collect();
        assert_eq!(colors, [Some([0, 0, 255, 255]), Some([255; 4])]);

        let plain = mesh(json!({ "kind": "extrude", "path": "M0 0 L100 0 L50 80 Z" }));
        assert_eq!(plain.layers[0].color, None);
        assert_eq!(plain.reach[0].round(), 250.0);
    }

    #[test]
    fn impossible_shapes_are_explained() {
        let refused = |value: serde_json::Value| form(value).validate().unwrap_err().to_string();
        let points = json!([[0, 0, 0], [100, 0, 0], [0, 100, 0]]);
        let wrong = json!({ "kind": "mesh", "positions": points, "indices": [0, 1, 3] });
        assert!(refused(wrong).contains("cite le point 3"));
        let wrong = json!({ "kind": "mesh", "positions": points, "indices": [0, 1] });
        assert!(refused(wrong).contains("va par trois"));
        let tiny = json!({ "kind": "sweep", "path": [[0, 0, 0], [1, 1, 0]] });
        assert!(refused(tiny).contains("en pixels"));
        assert!(refused(json!({ "kind": "extrude" })).contains("path ou svg"));
    }
}
