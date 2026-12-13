//! Formes libres : triangles donnés, profil qui tourne, profil qui suit un chemin.

use std::{
    collections::HashMap,
    f32::consts::{FRAC_PI_2, TAU},
};

use super::{
    mesh::{Layer, Mesh, Vertex},
    outline::triangles_of,
    vector::{add, cross, dot, length, scale, sub, unit, Vec3},
};

/// Deux faces qui se rejoignent à moins de 40 degrés forment une courbe ; au-delà, une arête.
const CREASE: f32 = 0.766;

/// Faces regardées au plus autour d'un point.
const AROUND: usize = 256;

/// Morceaux d'un tour complet.
const TURN: f32 = 96.0;

/// Un virage trop serré étirerait le profil sans fin.
const TIGHT: f32 = 0.35;

/// D'où part ce qui tourne, et dans quel sens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Axe vertical, départ face à la caméra.
    Upright,
    /// Axe vers la caméra, départ en haut, dans le sens des aiguilles d'une montre.
    Facing,
}

impl Mesh {
    /// Triangles quelconques. `both` : visibles des deux côtés, quel que soit leur sens ;
    /// sinon ils forment un volume fermé.
    pub fn free(points: &[Vec3], triangles: &[[u32; 3]], both: bool) -> Self {
        let corners: Vec<[Vec3; 3]> = triangles
            .iter()
            .map(|triangle| triangle.map(|i| points[i as usize]))
            .collect();
        // L'aire compte : une petite face ne penche pas la grande d'à côté.
        let faces: Vec<Vec3> = corners
            .iter()
            .map(|[a, b, c]| cross(sub(*b, *a), sub(*c, *a)))
            .collect();

        let reach = points.iter().fold([0.0_f32; 3], |reach, point| {
            [0, 1, 2].map(|i| reach[i].max(point[i].abs()))
        });
        let close = reach.into_iter().fold(1e-3, f32::max) * 1e-5;
        let place = |p: Vec3| p.map(|v| (v / close).round() as i64);

        let mut around: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (index, corners) in corners.iter().enumerate() {
            if length(faces[index]) < 1e-9 {
                continue;
            }
            for corner in corners {
                let list = around.entry(place(*corner)).or_default();
                if list.len() < AROUND {
                    list.push(index);
                }
            }
        }

        // Volume signé : négatif, tout regarde vers l'intérieur.
        let volume: f32 = corners.iter().map(|[a, b, c]| dot(*a, cross(*b, *c))).sum();
        let outwards = if volume < 0.0 && !both { -1.0 } else { 1.0 };

        let mut mesh = Self {
            reach,
            ..Self::default()
        };
        for (index, corners) in corners.iter().enumerate() {
            if length(faces[index]) < 1e-9 {
                continue;
            }

            let own = unit(faces[index]);
            let smoothed = corners.map(|corner| {
                let sum = around[&place(corner)].iter().fold([0.0; 3], |sum, other| {
                    let face = faces[*other];
                    let same = dot(own, unit(face));
                    // Des triangles libres peuvent tourner dans un sens ou dans l'autre.
                    if same > CREASE {
                        add(sum, face)
                    } else if both && same < -CREASE {
                        sub(sum, face)
                    } else {
                        sum
                    }
                });
                unit(if length(sum) > 1e-9 { sum } else { own })
            });

            mesh.triangle(corners, &smoothed, outwards);
            if both {
                mesh.triangle(corners, &smoothed, -1.0);
            }
        }

        let all = 0..mesh.indices.len() as u32;
        mesh.layers.push(Layer {
            side: all,
            ..Layer::default()
        });
        mesh
    }

    fn triangle(&mut self, corners: &[Vec3; 3], normals: &[Vec3; 3], side: f32) {
        let base = self.vertices.len() as u32;
        self.vertices.extend(
            corners
                .iter()
                .zip(normals)
                .map(|(position, normal)| Vertex {
                    position: *position,
                    normal: scale(*normal, side),
                }),
        );
        let order = if side > 0.0 { [0, 1, 2] } else { [0, 2, 1] };
        self.indices.extend(order.map(|i| base + i));
    }

    /// Profil `[rayon, hauteur]` qui tourne autour d'un axe. `looped` : le profil se referme
    /// sur lui-même, comme celui d'un anneau ; sinon il rejoint l'axe à ses deux bouts.
    pub fn lathe(profile: &[[f32; 2]], degrees: f32, axis: Axis, looped: bool) -> Self {
        let mut profile = profile.to_vec();
        if !looped {
            if let (Some(first), Some(last)) = (profile.first(), profile.last()) {
                let (first, last) = ([0.0, first[1]], [0.0, last[1]]);
                profile.insert(0, first);
                profile.push(last);
            }
        }

        let turn = (degrees / 360.0).clamp(0.0, 1.0);
        let whole = turn >= 0.999;
        let steps = (TURN * turn).ceil().max(3.0) as usize;
        let rings: Vec<Vec<Vec3>> = (0..if whole { steps } else { steps + 1 })
            .map(|i| {
                let angle = TAU * turn * i as f32 / steps as f32;
                let (sin, cos) = match axis {
                    Axis::Upright => (angle + FRAC_PI_2).sin_cos(),
                    Axis::Facing => (angle - FRAC_PI_2).sin_cos(),
                };
                let place = |[r, y]: &[f32; 2]| match axis {
                    Axis::Upright => [r * cos, *y, r * sin],
                    Axis::Facing => [r * cos, r * sin, *y],
                };
                profile.iter().map(place).collect()
            })
            .collect();

        Self::skin(&rings, &profile, whole, true)
    }

    /// Profil qui suit un chemin. `level` : il reste droit, comme le tablier d'un pont ;
    /// sinon il tourne avec le chemin. Fermé, le chemin finit là où il commence.
    pub fn sweep(path: &[Vec3], profile: &[[f32; 2]], level: bool, closed: bool) -> Self {
        let path = if closed && path.len() > 3 {
            &path[..path.len() - 1]
        } else {
            path
        };
        let count = path.len();
        let closed = closed && count > 2;
        if count < 2 {
            return Self::default();
        }

        let before = |i: usize| match i {
            0 if closed => sub(path[0], path[count - 1]),
            0 => sub(path[1], path[0]),
            _ => sub(path[i], path[i - 1]),
        };
        let after = |i: usize| match i {
            _ if i + 1 < count => sub(path[i + 1], path[i]),
            _ if closed => sub(path[0], path[i]),
            _ => before(i),
        };

        // Côté du profil en chaque point, sans torsion d'un point à l'autre.
        const UP: Vec3 = [0.0, -1.0, 0.0];
        let mut sides: Vec<Vec3> = Vec::with_capacity(count);
        let mut directions = Vec::with_capacity(count);
        for i in 0..count {
            let (come, go) = (unit(before(i)), unit(after(i)));
            let both = add(come, go);
            let along = if length(both) > 0.1 { unit(both) } else { go };

            let upright = cross(UP, along);
            let carried = sides.last().map(|side| {
                let side = sub(*side, scale(along, dot(*side, along)));
                unit(side)
            });
            let side = match carried {
                _ if level && length(upright) > 0.15 => unit(upright),
                Some(side) => side,
                None if length(upright) > 0.15 => unit(upright),
                None => unit(cross([1.0, 0.0, 0.0], along)),
            };
            sides.push(side);
            directions.push((along, come, go));
        }

        // Une boucle revient au départ un peu tournée : l'écart se répartit sur tout le tour.
        let twist = match closed && !level {
            true => {
                let (along, ..) = directions[0];
                let last = sides[count - 1];
                let last = unit(sub(last, scale(along, dot(last, along))));
                dot(cross(last, sides[0]), along).atan2(dot(last, sides[0]))
            }
            false => 0.0,
        };

        let rings: Vec<Vec<Vec3>> = (0..count)
            .map(|i| {
                let (along, come, go) = directions[i];
                let (sin, cos) = (twist * i as f32 / count as f32).sin_cos();
                let down = cross(sides[i], along);
                let side = sub(scale(sides[i], cos), scale(down, sin));
                let down = cross(side, along);

                // Dans un angle, le profil s'étire pour garder son épaisseur des deux côtés.
                let bend = sub(go, come);
                let stretch = 1.0 / dot(along, go).max(TIGHT) - 1.0;
                let bend = (length(bend) > 1e-4).then(|| unit(bend));

                let place = |[a, b]: &[f32; 2]| {
                    let mut away = add(scale(side, *a), scale(down, *b));
                    if let Some(bend) = bend {
                        away = add(away, scale(bend, dot(away, bend) * stretch));
                    }
                    add(path[i], away)
                };
                profile.iter().map(place).collect()
            })
            .collect();

        Self::skin(&rings, profile, closed, false)
    }

    /// Relie des contours successifs. `whole` : le dernier rejoint le premier ; sinon les deux
    /// bouts sont fermés. `open` : le profil a un début et une fin, posés sur l'axe.
    fn skin(rings: &[Vec<Vec3>], profile: &[[f32; 2]], whole: bool, open: bool) -> Self {
        let (tall, wide) = (rings.len(), profile.len());
        let points: Vec<Vec3> = rings.iter().flatten().copied().collect();
        let at = |ring: usize, i: usize| ((ring % tall) * wide + i % wide) as u32;
        let mut triangles = Vec::new();

        let touches_axis = open && profile.first().is_some_and(|p| p[0].abs() < 1e-6);
        let seams = if touches_axis { wide - 1 } else { wide };
        for ring in 0..if whole { tall } else { tall - 1 } {
            for i in 0..seams {
                let (a, b) = (at(ring, i), at(ring, i + 1));
                let (c, d) = (at(ring + 1, i), at(ring + 1, i + 1));
                triangles.push([a, c, b]);
                triangles.push([b, c, d]);
            }
        }

        if !whole {
            // Dans le même sens que les parois : le contour y passe à l'envers au départ.
            for [a, b, c] in triangles_of(profile) {
                let last = tall - 1;
                triangles.push([at(0, a), at(0, b), at(0, c)]);
                triangles.push([at(last, a), at(last, c), at(last, b)]);
            }
        }

        Self::free(&points, &triangles, false)
    }
}

/// Arrondit les angles d'une ligne brisée. `bevel` : longueur prise de chaque côté.
pub fn rounded(points: &[[f32; 2]], bevel: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 6;
    let mut round = Vec::new();

    for (i, point) in points.iter().enumerate() {
        let (Some(before), Some(after)) = (
            i.checked_sub(1).and_then(|i| points.get(i)),
            points.get(i + 1),
        ) else {
            round.push(*point);
            continue;
        };

        let towards = |other: &[f32; 2]| {
            let (x, y) = (other[0] - point[0], other[1] - point[1]);
            let long = x.hypot(y).max(1e-6);
            let part = bevel.min(long / 2.0) / long;
            [point[0] + x * part, point[1] + y * part]
        };
        let (a, b) = (towards(before), towards(after));
        round.extend((0..=STEPS).map(|step| {
            let t = step as f32 / STEPS as f32;
            let mix = |axis: usize| {
                (1.0 - t).powi(2) * a[axis] + 2.0 * t * (1.0 - t) * point[axis] + t * t * b[axis]
            };
            [mix(0), mix(1)]
        }));
    }
    round
}

/// Cercle ou arc, en points. Un cercle entier ne répète pas son premier point.
pub fn ring(radius: f32, steps: usize) -> Vec<[f32; 2]> {
    (0..steps)
        .map(|i| {
            let (sin, cos) = (TAU * i as f32 / steps as f32).sin_cos();
            [radius * cos, radius * sin]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        super::mesh::tests::{faces_outwards, is_closed},
        *,
    };

    fn volume(mesh: &Mesh) -> f32 {
        mesh.indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize].position);
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    fn near(value: f32, wanted: f32, part: f32) {
        assert!((value / wanted - 1.0).abs() < part, "{value} {wanted}");
    }

    #[test]
    fn turned_profiles_are_closed() {
        let half = |steps: usize| -> Vec<[f32; 2]> {
            (0..=steps)
                .map(|i| {
                    let (sin, cos) = (TAU / 2.0 * i as f32 / steps as f32).sin_cos();
                    [100.0 * sin, -100.0 * cos]
                })
                .collect()
        };
        let sphere = Mesh::lathe(&half(48), 360.0, Axis::Upright, false);
        near(volume(&sphere), 4.0 / 3.0 * TAU / 2.0 * 1e6, 0.01);

        // Un demi-tour a deux faces plates.
        let slice = Mesh::lathe(&half(48), 180.0, Axis::Upright, false);
        near(volume(&slice), 2.0 / 3.0 * TAU / 2.0 * 1e6, 0.01);

        let tube: Vec<[f32; 2]> = ring(20.0, 24)
            .iter()
            .map(|[x, y]| [100.0 + x, *y])
            .collect();
        let torus = Mesh::lathe(&tube, 360.0, Axis::Facing, true);
        near(volume(&torus), TAU / 2.0 * 400.0 * TAU * 100.0, 0.02);
        let arc = Mesh::lathe(&tube, 90.0, Axis::Facing, true);
        near(volume(&arc), TAU / 2.0 * 100.0 * TAU * 100.0, 0.02);

        for mesh in [sphere, slice, torus, arc] {
            faces_outwards(&mesh);
            is_closed(&mesh);
        }
    }

    #[test]
    fn a_profile_follows_a_path() {
        let deck = [[-40.0, -5.0], [40.0, -5.0], [40.0, 5.0], [-40.0, 5.0]];
        let straight = Mesh::sweep(&[[-200.0, 0.0, 0.0], [200.0, 0.0, 0.0]], &deck, true, false);
        near(volume(&straight), 80.0 * 10.0 * 400.0, 0.001);
        // À plat : large dans la profondeur, mince en hauteur.
        assert_eq!(straight.reach.map(f32::round), [200.0, 5.0, 40.0]);

        // Un angle droit garde son épaisseur.
        let corner = [[0.0, 0.0, 0.0], [200.0, 0.0, 0.0], [200.0, 200.0, 0.0]];
        let pipe = Mesh::sweep(&corner, &ring(10.0, 24), false, false);
        near(volume(&pipe), TAU / 2.0 * 100.0 * 400.0, 0.03);

        let path: Vec<Vec3> = (0..=60)
            .map(|i| {
                let (sin, cos) = (TAU * i as f32 / 60.0).sin_cos();
                [200.0 * cos, 60.0 * (2.0 * sin), 200.0 * sin]
            })
            .collect();
        let hoop = Mesh::sweep(&path, &ring(15.0, 24), false, true);

        for mesh in [straight, pipe, hoop] {
            faces_outwards(&mesh);
            is_closed(&mesh);
        }
    }

    #[test]
    fn free_triangles_are_seen_from_both_sides() {
        let points = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        // Le deuxième triangle tourne à l'envers du premier, comme le ferait une erreur.
        let sheet = Mesh::free(&points, &[[0, 1, 2], [0, 3, 2]], true);
        faces_outwards(&sheet);
        assert_eq!(sheet.indices.len(), 12);
        let towards = |side: f32| {
            let facing = |v: &&Vertex| (v.normal[2] - side).abs() < 1e-4;
            sheet.vertices.iter().filter(facing).count()
        };
        assert_eq!((towards(1.0), towards(-1.0)), (6, 6));
    }

    #[test]
    fn corners_are_rounded() {
        let line = rounded(&[[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]], 10.0);
        assert_eq!(
            (line[0], line[line.len() - 1]),
            ([0.0, 0.0], [100.0, 100.0])
        );
        assert!(line.contains(&[90.0, 0.0]) && line.contains(&[100.0, 10.0]));
        assert!(!line.contains(&[100.0, 0.0]));
    }
}
