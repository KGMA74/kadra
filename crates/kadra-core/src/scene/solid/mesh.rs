//! Formes en volume : plaques épaisses aux bords adoucis, et texte extrudé.
//!
//! x va vers la droite, y vers le bas, z vers la caméra. Chaque forme est centrée sur
//! l'origine.

use std::{f32::consts::FRAC_PI_2, ops::Range};

use lyon_tessellation::{
    geom::point,
    path::{iterator::PathIterator, Path, PathEvent},
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers,
};
use tiny_skia::PathSegment;

use crate::{Error, Result};

/// Segments d'un quart de cercle, et anneaux d'un bord adouci.
const CORNER: usize = 14;
const BEVEL: usize = 4;

/// Les courbes d'une lettre s'écartent au plus d'autant de leur tracé.
const TOLERANCE: f32 = 0.25;

/// En dessous de cet angle, deux côtés d'une lettre forment une courbe et non une arête.
const SMOOTH: f32 = 0.82;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// Triangles d'une forme. L'avant et l'arrière portent une image, la tranche une couleur.
#[derive(Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub front: Range<u32>,
    pub back: Range<u32>,
    pub side: Range<u32>,

    /// Demi-taille dans chaque sens.
    pub reach: [f32; 3],
}

/// Plaque aux coins arrondis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub thickness: f32,

    /// Rayon des bords adoucis.
    pub bevel: f32,

    /// Tranche cannelée, comme une pièce.
    pub reeded: bool,
}

/// Point du contour, et sa direction vers l'extérieur.
type Edge = ([f32; 2], [f32; 2]);

impl Mesh {
    pub fn plate(plate: Plate) -> Self {
        let (w, h) = (plate.width.max(1.0), plate.height.max(1.0));
        let depth = plate.thickness.max(0.5) / 2.0;
        let bevel = plate.bevel.clamp(0.1, depth.min(w.min(h) / 4.0));
        // Un coin plus serré que le bord adouci se retournerait sur lui-même.
        let radius = plate.radius.clamp(bevel, w.min(h) / 2.0);

        let steps = if plate.reeded { CORNER * 4 } else { CORNER };
        let outline = outline(w, h, radius, steps);
        let mut mesh = Self {
            reach: [w / 2.0, h / 2.0, depth],
            ..Self::default()
        };

        // Profil du bord, de l'avant vers l'arrière : retrait, profondeur, normale.
        let turn = |i: usize| (FRAC_PI_2 * i as f32 / BEVEL as f32).sin_cos();
        let mut profile: Vec<(f32, f32, f32, f32)> = (0..=BEVEL)
            .map(|i| {
                let (sin, cos) = turn(i);
                (bevel * (1.0 - sin), depth - bevel * (1.0 - cos), sin, cos)
            })
            .collect();
        let behind: Vec<_> = profile
            .iter()
            .rev()
            .map(|&(inset, z, out, up)| (inset, -z, out, -up))
            .collect();
        profile.extend(behind);

        mesh.front = mesh.lid(&outline, bevel, depth);
        mesh.back = mesh.lid(&outline, bevel, -depth);
        mesh.side = mesh.band(&outline, &profile, plate.reeded);
        mesh
    }

    /// Face plate, en éventail : le contour est convexe.
    fn lid(&mut self, outline: &[Edge], inset: f32, z: f32) -> Range<u32> {
        let first = self.indices.len() as u32;
        let centre = self.vertices.len() as u32;
        let normal = [0.0, 0.0, z.signum()];

        self.vertices.push(Vertex {
            position: [0.0, 0.0, z],
            normal,
        });
        self.vertices.extend(outline.iter().map(|(p, n)| Vertex {
            position: [p[0] - n[0] * inset, p[1] - n[1] * inset, z],
            normal,
        }));

        let count = outline.len() as u32;
        for i in 0..count {
            let (a, b) = (centre + 1 + i, centre + 1 + (i + 1) % count);
            let (a, b) = if z > 0.0 { (a, b) } else { (b, a) };
            self.indices.extend([centre, a, b]);
        }

        first..self.indices.len() as u32
    }

    fn band(
        &mut self,
        outline: &[Edge],
        profile: &[(f32, f32, f32, f32)],
        reeded: bool,
    ) -> Range<u32> {
        let first = self.indices.len() as u32;
        let base = self.vertices.len() as u32;

        for &(inset, z, out, up) in profile {
            for (i, (p, n)) in outline.iter().enumerate() {
                // Une cannelure sur deux penche de l'autre côté : la lumière les détache.
                let lean = match (reeded && out > 0.99, i % 2) {
                    (false, _) => 0.0,
                    (true, 0) => 0.55,
                    (true, _) => -0.55,
                };
                let flat = [n[0] - n[1] * lean, n[1] + n[0] * lean];
                self.vertices.push(Vertex {
                    position: [p[0] - n[0] * inset, p[1] - n[1] * inset, z],
                    normal: unit([flat[0] * out, flat[1] * out, up]),
                });
            }
        }

        let count = outline.len() as u32;
        for ring in 0..profile.len() as u32 - 1 {
            for i in 0..count {
                let next = (i + 1) % count;
                let at = |ring: u32, i: u32| base + ring * count + i;
                let (a, b) = (at(ring, i), at(ring, next));
                let (c, d) = (at(ring + 1, i), at(ring + 1, next));
                self.indices.extend([a, c, b, b, c, d]);
            }
        }

        first..self.indices.len() as u32
    }

    /// Lettres épaisses, à partir de leur tracé.
    pub fn letters(path: &tiny_skia::Path, thickness: f32) -> Result<Self> {
        let depth = thickness.max(0.5) / 2.0;
        let bounds = path.bounds();
        let reach = |a: f32, b: f32| a.abs().max(b.abs());
        let mut mesh = Self {
            reach: [
                reach(bounds.left(), bounds.right()),
                reach(bounds.top(), bounds.bottom()),
                depth,
            ],
            ..Self::default()
        };

        let path = lyon_path(path);
        let mut flat: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
        FillTessellator::new()
            .tessellate_path(
                &path,
                &FillOptions::non_zero().with_tolerance(TOLERANCE),
                &mut BuffersBuilder::new(&mut flat, |v: FillVertex| v.position().to_array()),
            )
            .map_err(|error| Error::invalid(format!("texte impossible à extruder : {error}")))?;

        mesh.front = mesh.sheet(&flat, depth);
        mesh.back = mesh.sheet(&flat, -depth);
        mesh.side = mesh.walls(&path, depth);
        Ok(mesh)
    }

    fn sheet(&mut self, flat: &VertexBuffers<[f32; 2], u32>, z: f32) -> Range<u32> {
        let first = self.indices.len() as u32;
        let base = self.vertices.len() as u32;

        self.vertices.extend(flat.vertices.iter().map(|p| Vertex {
            position: [p[0], p[1], z],
            normal: [0.0, 0.0, z.signum()],
        }));

        for triangle in flat.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| triangle[i] as usize);
            let (p, q, r) = (flat.vertices[a], flat.vertices[b], flat.vertices[c]);
            let area = (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);

            // Même sens pour tous : c'est lui qui dit quel côté se voit.
            let [a, b, c] = [a, b, c].map(|i| base + i as u32);
            let ordered = (area > 0.0) == (z > 0.0);
            self.indices
                .extend(if ordered { [a, b, c] } else { [a, c, b] });
        }

        first..self.indices.len() as u32
    }

    fn walls(&mut self, path: &Path, depth: f32) -> Range<u32> {
        let first = self.indices.len() as u32;
        let contours = contours(path);

        // Les contours extérieurs tournent tous dans un sens, les trous dans l'autre.
        let total: f32 = contours.iter().map(|c| signed_area(c)).sum();
        let side = if total >= 0.0 { 1.0 } else { -1.0 };

        for points in &contours {
            let count = points.len();
            let normals: Vec<[f32; 2]> = (0..count)
                .map(|i| {
                    let (a, b) = (points[i], points[(i + 1) % count]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let long = dx.hypot(dy).max(1e-6);
                    [side * dy / long, -side * dx / long]
                })
                .collect();

            for i in 0..count {
                let own = normals[i];
                let joined = |other: [f32; 2]| {
                    if own[0] * other[0] + own[1] * other[1] > SMOOTH {
                        unit([own[0] + other[0], own[1] + other[1], 0.0])
                    } else {
                        [own[0], own[1], 0.0]
                    }
                };
                let start = joined(normals[(i + count - 1) % count]);
                let end = joined(normals[(i + 1) % count]);

                let base = self.vertices.len() as u32;
                let (a, b) = (points[i], points[(i + 1) % count]);
                for (p, normal) in [(a, start), (b, end)] {
                    for z in [depth, -depth] {
                        self.vertices.push(Vertex {
                            position: [p[0], p[1], z],
                            normal,
                        });
                    }
                }

                let quad = if side > 0.0 {
                    [0, 1, 2, 2, 1, 3]
                } else {
                    [0, 2, 1, 2, 3, 1]
                };
                self.indices.extend(quad.map(|i| base + i));
            }
        }

        first..self.indices.len() as u32
    }
}

/// Contour d'un rectangle arrondi, dans le sens des aiguilles d'une montre à l'écran.
fn outline(w: f32, h: f32, radius: f32, steps: usize) -> Vec<Edge> {
    let (cx, cy) = (w / 2.0 - radius, h / 2.0 - radius);
    let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];

    corners
        .iter()
        .enumerate()
        .flat_map(|(quarter, (sx, sy))| {
            // Un cercle partage ses points entre deux quarts : pas de doublon.
            let last = if cx.max(cy) < 1e-3 { steps - 1 } else { steps };
            (0..=last).map(move |i| {
                let (sin, cos) = (FRAC_PI_2 * (quarter as f32 + i as f32 / steps as f32)).sin_cos();
                ([sx * cx + radius * cos, sy * cy + radius * sin], [cos, sin])
            })
        })
        .collect()
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let long = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    v.map(|c| c / long)
}

fn lyon_path(path: &tiny_skia::Path) -> Path {
    let mut builder = Path::builder();
    let mut open = false;

    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                if open {
                    builder.end(true);
                }
                builder.begin(point(p.x, p.y));
                open = true;
            }
            PathSegment::LineTo(p) => {
                builder.line_to(point(p.x, p.y));
            }
            PathSegment::QuadTo(a, p) => {
                builder.quadratic_bezier_to(point(a.x, a.y), point(p.x, p.y));
            }
            PathSegment::CubicTo(a, b, p) => {
                builder.cubic_bezier_to(point(a.x, a.y), point(b.x, b.y), point(p.x, p.y));
            }
            PathSegment::Close => {
                if open {
                    builder.end(true);
                }
                open = false;
            }
        }
    }
    if open {
        builder.end(true);
    }

    builder.build()
}

/// Contours d'un tracé, courbes découpées en segments.
fn contours(path: &Path) -> Vec<Vec<[f32; 2]>> {
    let mut all: Vec<Vec<[f32; 2]>> = Vec::new();

    for event in path.iter().flattened(TOLERANCE) {
        match event {
            PathEvent::Begin { at } => all.push(vec![at.to_array()]),
            PathEvent::Line { to, .. } => {
                if let Some(points) = all.last_mut() {
                    points.push(to.to_array());
                }
            }
            _ => {}
        }
    }

    for points in &mut all {
        let near = |a: &mut [f32; 2], b: &mut [f32; 2]| {
            (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
        };
        points.dedup_by(near);
        if points.len() > 1 {
            let (mut first, mut last) = (points[0], points[points.len() - 1]);
            if near(&mut first, &mut last) {
                points.pop();
            }
        }
    }

    all.retain(|points| points.len() > 2);
    all
}

fn signed_area(points: &[[f32; 2]]) -> f32 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f32>()
        / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque triangle regarde du même côté que ses normales, donc vers l'extérieur.
    fn faces_outwards(mesh: &Mesh) {
        for triangle in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
            let side = |p: Vertex| [0, 1, 2].map(|i| p.position[i] - a.position[i]);
            let (u, v) = (side(b), side(c));
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let dot: f32 = (0..3)
                .map(|i| cross[i] * (a.normal[i] + b.normal[i] + c.normal[i]))
                .sum();
            assert!(dot > -1e-2, "{a:?} {b:?} {c:?}");
        }
    }

    const CARD: Plate = Plate {
        width: 780.0,
        height: 490.0,
        radius: 39.0,
        thickness: 14.0,
        bevel: 3.0,
        reeded: false,
    };

    #[test]
    fn plates_are_closed_and_face_outwards() {
        let coin = Plate {
            width: 300.0,
            height: 300.0,
            radius: 150.0,
            thickness: 30.0,
            bevel: 5.0,
            reeded: true,
        };

        for plate in [CARD, coin] {
            let mesh = Mesh::plate(plate);
            faces_outwards(&mesh);

            // Chaque arête est partagée par deux triangles, comparés par position.
            let mut edges = std::collections::HashMap::new();
            let key = |i: u32| {
                mesh.vertices[i as usize]
                    .position
                    .map(|v| (v * 100.0).round() as i32)
            };
            for t in mesh.indices.chunks_exact(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let (a, b) = (key(a), key(b));
                    if a != b {
                        *edges.entry((a, b)).or_insert(0) += 1;
                    }
                }
            }
            for ((a, b), count) in &edges {
                assert_eq!(edges.get(&(*b, *a)), Some(count), "{a:?} {b:?}");
            }

            let most = |axis: usize| {
                let all = mesh.vertices.iter().map(|v| v.position[axis]);
                all.fold(0.0, f32::max)
            };
            assert!((most(0) - plate.width / 2.0).abs() < 0.01);
            assert!((most(2) - plate.thickness / 2.0).abs() < 0.01);
        }
    }

    #[test]
    fn letters_keep_their_holes() {
        // Un carré percé : le trou tourne dans l'autre sens.
        let mut path = tiny_skia::PathBuilder::new();
        for points in [
            [(-50.0, -50.0), (50.0, -50.0), (50.0, 50.0), (-50.0, 50.0)],
            [(-20.0, -20.0), (-20.0, 20.0), (20.0, 20.0), (20.0, -20.0)],
        ] {
            path.move_to(points[0].0, points[0].1);
            points[1..].iter().for_each(|(x, y)| path.line_to(*x, *y));
            path.close();
        }
        let mesh = Mesh::letters(&path.finish().unwrap(), 20.0).unwrap();
        faces_outwards(&mesh);

        let area: f32 = mesh.indices[mesh.front.start as usize..mesh.front.end as usize]
            .chunks_exact(3)
            .map(|t| {
                let points = [0, 1, 2].map(|i| {
                    let p = mesh.vertices[t[i] as usize].position;
                    [p[0], p[1]]
                });
                signed_area(&points).abs()
            })
            .sum();
        assert!((area - 8400.0).abs() < 1.0, "{area}");
        assert_eq!(mesh.side.len(), 8 * 6);
        assert_eq!(mesh.reach, [50.0, 50.0, 10.0]);
    }
}
