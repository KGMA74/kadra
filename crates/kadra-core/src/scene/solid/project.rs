//! De la scène en volume aux pixels : place des objets, caméra, sol, zone à dessiner.

use tiny_skia::Transform;

use super::{super::space::Space, build::Solid, camera::View, gpu::Mat4};

/// Vers où tombent les ombres sur le sol.
const FALL: [f32; 3] = [0.1, 1.0, -0.16];

/// Place d'un objet dans la scène.
#[derive(Clone)]
pub struct Placed {
    pub at: [f32; 3],
    pub space: Space,
    pub scale: f32,

    /// Ce dont il fait partie : il bouge avec.
    pub within: Option<Box<Placed>>,
}

impl Default for Placed {
    fn default() -> Self {
        Self {
            at: [0.0; 3],
            space: Space::default(),
            scale: 1.0,
            within: None,
        }
    }
}

impl Placed {
    /// Passage de l'objet à la scène, par colonnes.
    pub fn model(&self) -> Mat4 {
        let axes = self.space.axes();
        let column = |j: usize| {
            let [x, y, z] = [0, 1, 2].map(|i| axes[i][j] as f32 * self.scale);
            [x, y, z, 0.0]
        };
        let [x, y, z] = self.at;
        let own = [column(0), column(1), column(2), [x, y, z, 1.0]];
        match &self.within {
            Some(within) => product(&within.model(), &own),
            None => own,
        }
    }

    /// Angle parcouru jusqu'à une autre place.
    pub fn turned(&self, other: &Self) -> f32 {
        let own = self.space.distance(&other.space);
        match (&self.within, &other.within) {
            (Some(a), Some(b)) => own + a.turned(b),
            _ => own,
        }
    }

    pub fn between(a: &Self, b: &Self, part: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Self {
            at: [0, 1, 2].map(|i| mix(a.at[i], b.at[i])),
            space: a.space.towards(&b.space, part),
            scale: mix(a.scale, b.scale),
            within: match (&a.within, &b.within) {
                (Some(a), Some(b)) => Some(Box::new(Self::between(a, b, part))),
                _ => None,
            },
        }
    }
}

/// Instant dessiné : la caméra et la place de chaque objet.
pub struct Moment {
    pub view: View,
    pub placed: Vec<Placed>,
}

/// Zone de l'image, en pixels.
#[derive(Clone, Copy)]
pub struct Window {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

impl Window {
    /// Avec cette marge, sans sortir de l'image.
    pub fn widened(self, margin: u32, size: (u32, u32)) -> Self {
        let (left, top) = (
            self.left.saturating_sub(margin),
            self.top.saturating_sub(margin),
        );
        Self {
            left,
            top,
            width: (self.left + self.width + margin).min(size.0) - left,
            height: (self.top + self.height + margin).min(size.1) - top,
        }
    }
}

pub fn product(a: &Mat4, b: &Mat4) -> Mat4 {
    [0, 1, 2, 3].map(|j| [0, 1, 2, 3].map(|i| (0..4).map(|k| a[k][i] * b[j][k]).sum()))
}

pub(super) fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2] + m[3][i])
}

/// Passage de la scène aux pixels : x et y sont à diviser par la dernière valeur, la
/// distance à la caméra. La troisième est la profondeur, de 0 à 1 une fois divisée.
pub fn projection(view: &View, place: Transform) -> Mat4 {
    let turn = view.rotation();
    let (near, far) = (view.distance * 0.04, view.distance * 3.0 + 6000.0);

    // Lignes : droite, bas, distance à la caméra.
    let row = |i: usize| {
        let axis = turn[i].map(|v| v as f32);
        let away: f32 = (0..3).map(|k| axis[k] * view.target[k]).sum();
        [axis[0], axis[1], axis[2], -away]
    };
    let (right, down, front) = (row(0), row(1), row(2));
    let deep = [-front[0], -front[1], -front[2], view.distance - front[3]];

    [0, 1, 2, 3].map(|j| {
        let (x, y) = (view.focal * right[j], view.focal * down[j]);
        let last = if j == 3 { near } else { 0.0 };
        [
            place.sx * x + place.kx * y + place.tx * deep[j],
            place.ky * x + place.sy * y + place.ty * deep[j],
            (deep[j] - last) * far / (far - near),
            deep[j],
        ]
    })
}

/// Pixels d'une zone vers l'espace de la carte graphique.
pub fn framed(pixels: &Mat4, window: Window) -> Mat4 {
    let (w, h) = (window.width as f32, window.height as f32);
    pixels.map(|[x, y, z, d]| {
        [
            (x - window.left as f32 * d) * 2.0 / w - d,
            d - (y - window.top as f32 * d) * 2.0 / h,
            z,
            d,
        ]
    })
}

/// Écrase la scène sur le sol, dans le sens de la lumière.
pub fn flattened(ground: f32) -> Mat4 {
    let [x, y, z] = FALL;
    [
        [1.0, 0.0, 0.0, 0.0],
        [-x / y, 0.0, -z / y, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [ground * x / y, ground, ground * z / y, 1.0],
    ]
}

/// Zone où tombent des objets, avec un peu de marge.
pub fn window(
    pixels: &Mat4,
    solids: &[Solid],
    placed: &[Placed],
    size: (u32, u32),
) -> Option<Window> {
    let (mut least, mut most) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);

    for (solid, placed) in solids.iter().zip(placed) {
        let matrix = product(pixels, &placed.model());
        let reach = solid.shape.mesh.reach;
        for corner in 0..8 {
            let sign = |bit: usize| if corner >> bit & 1 == 0 { -1.0 } else { 1.0 };
            let [x, y, _, d] = apply(&matrix, [0, 1, 2].map(|i| reach[i] * sign(i)));
            // Trop près de la caméra, un coin se projette n'importe où : tout garder.
            if d < 1.0 {
                return Some(Window {
                    left: 0,
                    top: 0,
                    width: size.0,
                    height: size.1,
                });
            }
            for (axis, value) in [x / d, y / d].into_iter().enumerate() {
                least[axis] = least[axis].min(value);
                most[axis] = most[axis].max(value);
            }
        }
    }

    let start = |axis: usize, limit: u32| (least[axis] - 2.0).clamp(0.0, limit as f32) as u32;
    let end = |axis: usize, limit: u32| (most[axis] + 3.0).clamp(0.0, limit as f32) as u32;
    let (left, top) = (start(0, size.0), start(1, size.1));
    let (right, bottom) = (end(0, size.0), end(1, size.1));
    (left < right && top < bottom).then_some(Window {
        left,
        top,
        width: right - left,
        height: bottom - top,
    })
}

pub fn joined(a: Window, b: Window) -> Window {
    let (left, top) = (a.left.min(b.left), a.top.min(b.top));
    Window {
        left,
        top,
        width: (a.left + a.width).max(b.left + b.width) - left,
        height: (a.top + a.height).max(b.top + b.height) - top,
    }
}
