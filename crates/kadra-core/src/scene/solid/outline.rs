//! Tracés à plat devenus volumes : lettres, logos, bouts d'un profil.

use std::ops::Range;

use lyon_tessellation::{
    geom::point,
    path::{iterator::PathIterator, Path, PathEvent},
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers,
};
use tiny_skia::{FillRule, PathSegment};

use super::{
    mesh::{Layer, Mesh, Vertex},
    vector::unit,
};
use crate::{Error, Result};

/// Les courbes s'écartent au plus d'autant de leur tracé.
const TOLERANCE: f32 = 0.25;

/// En dessous de cet angle, deux côtés forment une courbe et non une arête.
const SMOOTH: f32 = 0.82;

/// Points au plus dans un tracé, courbes découpées.
const MAX_POINTS: usize = 40_000;

type Contour = Vec<[f32; 2]>;
type Flat = VertexBuffers<[f32; 2], u32>;

impl Mesh {
    /// Lettres épaisses, à partir de leur tracé.
    pub fn letters(path: &tiny_skia::Path, thickness: f32) -> Result<Self> {
        Self::thick(path, FillRule::Winding, thickness)
    }

    /// Tracé épaissi. `rule` : ce qui est plein quand ses contours se recouvrent.
    pub fn thick(path: &tiny_skia::Path, rule: FillRule, thickness: f32) -> Result<Self> {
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
        let contours = contours(&path);
        if contours.iter().map(Vec::len).sum::<usize>() > MAX_POINTS {
            return Err(Error::invalid("tracé trop compliqué à mettre en volume"));
        }

        let options = match rule {
            FillRule::Winding => FillOptions::non_zero(),
            FillRule::EvenOdd => FillOptions::even_odd(),
        };
        let flat = filled(&path, &options)?;

        let layer = Layer {
            front: mesh.sheet(&flat, depth),
            back: mesh.sheet(&flat, -depth),
            side: mesh.walls(&edges(contours, rule), depth),
            color: None,
        };
        mesh.layers.push(layer);
        Ok(mesh)
    }

    fn sheet(&mut self, flat: &Flat, z: f32) -> Range<u32> {
        let first = self.indices.len() as u32;
        let base = self.vertices.len() as u32;

        self.vertices.extend(flat.vertices.iter().map(|p| Vertex {
            position: [p[0], p[1], z],
            normal: [0.0, 0.0, z.signum()],
        }));

        // Même sens pour tous : c'est lui qui dit quel côté se voit.
        for triangle in ordered(flat, z > 0.0) {
            self.indices.extend(triangle.map(|i| base + i));
        }

        first..self.indices.len() as u32
    }

    /// Parois autour des contours : les extérieurs tournent dans un sens, les trous dans
    /// l'autre.
    fn walls(&mut self, contours: &[Contour], depth: f32) -> Range<u32> {
        let first = self.indices.len() as u32;

        for points in contours {
            let count = points.len();
            let normals: Vec<[f32; 2]> = (0..count)
                .map(|i| {
                    let (a, b) = (points[i], points[(i + 1) % count]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let long = dx.hypot(dy).max(1e-6);
                    [dy / long, -dx / long]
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
                self.indices.extend([0, 1, 2, 2, 1, 3].map(|i| base + i));
            }
        }

        first..self.indices.len() as u32
    }
}

fn filled(path: &Path, options: &FillOptions) -> Result<Flat> {
    let mut flat = Flat::new();
    FillTessellator::new()
        .tessellate_path(
            path,
            &options.with_tolerance(TOLERANCE),
            &mut BuffersBuilder::new(&mut flat, |v: FillVertex| v.position().to_array()),
        )
        .map_err(|error| {
            Error::invalid(format!("tracé impossible à mettre en volume : {error}"))
        })?;
    Ok(flat)
}

/// Triangles tournés dans le même sens ; `direct` : celui d'une aire positive.
fn ordered(flat: &Flat, direct: bool) -> impl Iterator<Item = [u32; 3]> + '_ {
    flat.indices.chunks_exact(3).map(move |triangle| {
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]];
        let points = [a, b, c].map(|i| flat.vertices[i as usize]);
        if (signed_area(&points) > 0.0) == direct {
            [a, b, c]
        } else {
            [a, c, b]
        }
    })
}

/// Triangles d'un polygone, par les numéros de ses points et dans le sens où il tourne.
pub fn triangles_of(polygon: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let mut points = polygon.to_vec();
    points.dedup();
    if points.len() < 3 {
        return Vec::new();
    }

    let mut builder = Path::builder();
    builder.begin(point(points[0][0], points[0][1]));
    for p in &points[1..] {
        builder.line_to(point(p[0], p[1]));
    }
    builder.end(true);

    let Ok(flat) = filled(&builder.build(), &FillOptions::non_zero()) else {
        return Vec::new();
    };
    // Le découpage range les points dans son ordre à lui.
    let nearest = |p: [f32; 2]| {
        let away = |q: &[f32; 2]| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
        let near = polygon
            .iter()
            .enumerate()
            .min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        near.map_or(0, |(index, _)| index)
    };
    let places: Vec<usize> = flat.vertices.iter().map(|p| nearest(*p)).collect();

    ordered(&flat, signed_area(polygon) > 0.0)
        .map(|triangle| triangle.map(|i| places[i as usize]))
        .collect()
}

/// Garde les contours qui séparent le plein du vide, et les fait tourner dans le bon sens.
fn edges(contours: Vec<Contour>, rule: FillRule) -> Vec<Contour> {
    let full = |turns: i32| match rule {
        FillRule::Winding => turns != 0,
        FillRule::EvenOdd => turns % 2 != 0,
    };
    let boxes: Vec<[f32; 4]> = contours.iter().map(|points| surrounding(points)).collect();

    let kept: Vec<Option<bool>> = contours
        .iter()
        .enumerate()
        .map(|(index, points)| {
            let (a, b) = (points[0], points[1]);
            let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let outside: i32 = contours
                .iter()
                .zip(&boxes)
                .enumerate()
                .filter(|(other, (_, around))| *other != index && holds(around, middle))
                .map(|(_, (points, _))| turns(points, middle))
                .sum();
            let own = if signed_area(points) > 0.0 { 1 } else { -1 };

            let (before, after) = (full(outside), full(outside + own));
            (before != after).then_some(after)
        })
        .collect();

    contours
        .into_iter()
        .zip(kept)
        .filter_map(|(mut points, inside)| {
            if (signed_area(&points) > 0.0) != inside? {
                points.reverse();
            }
            Some(points)
        })
        .collect()
}

fn surrounding(points: &[[f32; 2]]) -> [f32; 4] {
    let start = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    points.iter().fold(start, |[l, t, r, b], [x, y]| {
        [l.min(*x), t.min(*y), r.max(*x), b.max(*y)]
    })
}

fn holds([left, top, right, bottom]: &[f32; 4], [x, y]: [f32; 2]) -> bool {
    (*left..=*right).contains(&x) && (*top..=*bottom).contains(&y)
}

/// Nombre de tours que fait un contour autour d'un point.
fn turns(points: &[[f32; 2]], [x, y]: [f32; 2]) -> i32 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| {
            let side = (b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1]);
            match (a[1] <= y, b[1] <= y) {
                (true, false) if side > 0.0 => 1,
                (false, true) if side < 0.0 => -1,
                _ => 0,
            }
        })
        .sum()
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
fn contours(path: &Path) -> Vec<Contour> {
    let mut all: Vec<Contour> = Vec::new();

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
    use super::{super::mesh::tests::faces_outwards, *};

    /// Carré centré, dans un sens ou dans l'autre.
    fn square(path: &mut tiny_skia::PathBuilder, half: f32, direct: bool) {
        let mut points = [(-half, -half), (half, -half), (half, half), (-half, half)];
        if !direct {
            points.reverse();
        }
        path.move_to(points[0].0, points[0].1);
        points[1..].iter().for_each(|(x, y)| path.line_to(*x, *y));
        path.close();
    }

    fn squares(sides: &[(f32, bool)]) -> tiny_skia::Path {
        let mut path = tiny_skia::PathBuilder::new();
        for (half, direct) in sides {
            square(&mut path, *half, *direct);
        }
        path.finish().unwrap()
    }

    fn front_area(mesh: &Mesh) -> f32 {
        let front = &mesh.layers[0].front;
        mesh.indices[front.start as usize..front.end as usize]
            .chunks_exact(3)
            .map(|t| {
                let points = [0, 1, 2].map(|i| {
                    let p = mesh.vertices[t[i] as usize].position;
                    [p[0], p[1]]
                });
                signed_area(&points).abs()
            })
            .sum()
    }

    #[test]
    fn letters_keep_their_holes() {
        // Un carré percé, quel que soit le sens de l'ensemble.
        for direct in [true, false] {
            let path = squares(&[(50.0, direct), (20.0, !direct)]);
            let mesh = Mesh::letters(&path, 20.0).unwrap();
            faces_outwards(&mesh);

            assert!((front_area(&mesh) - 8400.0).abs() < 1.0);
            assert_eq!(mesh.layers[0].side.len(), 8 * 6);
            assert_eq!(mesh.reach, [50.0, 50.0, 10.0]);
        }
    }

    #[test]
    fn a_logo_says_what_is_full() {
        // Deux carrés dans le même sens : pleins, ou percés avec la règle paire-impaire.
        let path = squares(&[(50.0, true), (20.0, true)]);
        let full = Mesh::thick(&path, FillRule::Winding, 20.0).unwrap();
        assert!((front_area(&full) - 10_000.0).abs() < 1.0);
        assert_eq!(full.layers[0].side.len(), 4 * 6);

        let holed = Mesh::thick(&path, FillRule::EvenOdd, 20.0).unwrap();
        faces_outwards(&holed);
        assert!((front_area(&holed) - 8400.0).abs() < 1.0);
        assert_eq!(holed.layers[0].side.len(), 8 * 6);
    }

    #[test]
    fn polygons_become_triangles() {
        // En creux : un éventail déborderait.
        let arrow = [[0.0, 0.0], [10.0, 5.0], [0.0, 10.0], [4.0, 5.0]];
        let triangles = triangles_of(&arrow);
        assert_eq!(triangles.len(), 2);
        let area: f32 = triangles
            .iter()
            .map(|t| signed_area(&t.map(|i| arrow[i])))
            .sum();
        assert!((area - signed_area(&arrow)).abs() < 1e-3);
        assert!(triangles_of(&arrow[..2]).is_empty());
    }
}
