//! Éléments plats mis en perspective : l'élément est dessiné à part, puis recopié sur le plan
//! incliné, pixel par pixel.

use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use super::{
    pen::{soften, Pen},
    solid::gpu::{Gpu, Picture},
    Element,
};
use crate::{Error, Result};

/// Finesse d'une texture : un élément avancé vers la caméra reste net.
const DETAIL: f32 = 1.25;
const MAX_SIDE: f32 = 3000.0;

/// Une ombre est floue : le quart de la taille suffit.
const SHADOW_SCALE: f32 = 0.25;

/// Échantillons par pixel et par sens, au plus : un élément presque de chant écrase beaucoup
/// de pixels de sa texture dans un seul, qui scintillerait s'il n'en prenait qu'un.
const MAX_SAMPLES: f32 = 8.0;

/// Pixels voisins qui partagent la même finesse d'échantillonnage.
const BLOCK: usize = 8;

/// Force du reflet au milieu de la bande.
const SHINE: f32 = 0.25;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Transform3d {
    /// Degrés. Positif : le haut s'éloigne.
    pub rotate_x: f32,
    /// Positif : la droite s'éloigne.
    pub rotate_y: f32,
    /// Sens des aiguilles d'une montre.
    pub rotate_z: f32,

    /// Distance de la caméra, en pixels ; 0 : sans perspective.
    pub perspective: f32,
    pub z: f32,

    /// Écart à sa place, en pixels : droite, bas, vers la caméra. Objets en volume seulement.
    pub position: [f32; 3],

    /// Absente : celle de l'élément s'il en a une.
    pub shadow: Option<CastShadow>,

    /// Reflet qui glisse ; absent : sur une carte seulement.
    pub shine: Option<bool>,

    /// Montré quand l'élément est retourné ; absent, il disparaît.
    pub back: Option<Box<Element>>,
}

impl Default for Transform3d {
    fn default() -> Self {
        Self {
            rotate_x: 0.0,
            rotate_y: 0.0,
            rotate_z: 0.0,
            perspective: 1200.0,
            z: 0.0,
            position: [0.0; 3],
            shadow: None,
            shine: None,
            back: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CastShadow {
    pub opacity: f32,
    pub blur: f32,
    pub offset_y: f32,
    pub follow_tilt: bool,
}

impl Default for CastShadow {
    fn default() -> Self {
        Self {
            opacity: 0.45,
            blur: 30.0,
            offset_y: 24.0,
            follow_tilt: true,
        }
    }
}

impl CastShadow {
    /// Où tombe l'ombre d'un élément selon son inclinaison : écart, agrandissement, opacité.
    pub fn fall(&self, space: &Space) -> ((f32, f32), f32, f32) {
        let (mut away, mut spread, mut opacity) = ((0.0, self.offset_y), 1.0, self.opacity);
        if self.follow_tilt {
            let lean = |degrees: f32| degrees.to_radians().sin();
            away.0 -= lean(space.y) * 0.6 * self.offset_y.abs().max(12.0);
            away.1 += lean(space.x) * 0.6 * self.offset_y.abs().max(12.0);

            // Plus l'élément est haut, plus son ombre est large et pâle.
            let height = (space.z / 600.0).clamp(-0.4, 2.0);
            spread += 0.12 * height;
            opacity /= 1.0 + 0.6 * height.max(0.0);
            away.1 *= 1.0 + 0.5 * height;
        }
        (away, spread, opacity)
    }
}

impl Transform3d {
    pub(super) fn numbers(&self) -> Vec<f32> {
        let shadow = self.shadow.unwrap_or_default();
        let [x, y, z] = self.position;
        vec![
            x,
            y,
            z,
            self.rotate_x,
            self.rotate_y,
            self.rotate_z,
            self.perspective,
            self.z,
            shadow.opacity,
            shadow.blur,
            shadow.offset_y,
        ]
    }
}

/// Orientation d'un élément à un instant, en degrés.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Space {
    pub x: f32,
    pub y: f32,
    pub turn: f32,

    /// Avancée vers la caméra, en pixels.
    pub z: f32,
}

type Matrix = [[f64; 3]; 3];

impl Space {
    /// Deux premières colonnes de Rz·Ry·Rx, et la normale du plan.
    pub(super) fn axes(&self) -> Matrix {
        let turn = |degrees: f32| f64::from(degrees).to_radians().sin_cos();
        let ((sx, cx), (sy, cy), (sz, cz)) = (turn(self.x), turn(self.y), turn(self.turn));
        [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ]
    }

    /// L'arrière est tourné vers la caméra.
    pub fn is_turned(&self) -> bool {
        self.axes()[2][2] < 0.0
    }

    /// Passage du plan de l'élément à l'écran, depuis le centre de l'élément.
    fn projection(&self, perspective: f32) -> Matrix {
        let r = self.axes();
        if perspective <= 0.0 {
            return [
                [r[0][0], r[0][1], 0.0],
                [r[1][0], r[1][1], 0.0],
                [0.0, 0.0, 1.0],
            ];
        }

        let p = f64::from(perspective);
        // Un élément ne traverse pas la caméra.
        let z = f64::from(self.z).min(p * 0.9);
        [
            [p * r[0][0], p * r[0][1], 0.0],
            [p * r[1][0], p * r[1][1], 0.0],
            [-r[2][0], -r[2][1], p - z],
        ]
    }

    /// Orientation entre deux instants, `part` allant de 0 à 1.
    pub fn towards(&self, other: &Self, part: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Self {
            x: mix(self.x, other.x),
            y: mix(self.y, other.y),
            turn: mix(self.turn, other.turn),
            z: mix(self.z, other.z),
        }
    }

    /// Plus grand écart d'angle avec un autre instant.
    pub fn distance(&self, other: &Self) -> f32 {
        (self.x - other.x)
            .abs()
            .max((self.y - other.y).abs())
            .max((self.turn - other.turn).abs())
    }
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn inverse(m: &Matrix) -> Option<Matrix> {
    let minor = |i: usize, j: usize| {
        let (a, b) = ((i + 1) % 3, (i + 2) % 3);
        let (c, d) = ((j + 1) % 3, (j + 2) % 3);
        m[a][c] * m[b][d] - m[a][d] * m[b][c]
    };
    let det: f64 = (0..3).map(|j| m[0][j] * minor(0, j)).sum();
    if !det.is_finite() || det.abs() < 1e-9 {
        return None;
    }

    Some([0, 1, 2].map(|i| [0, 1, 2].map(|j| minor(j, i) / det)))
}

fn apply(m: &Matrix, x: f64, y: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * x + m[i][1] * y + m[i][2])
}

/// Élément dessiné à plat, son centre au milieu de l'image.
pub(super) struct Texture {
    /// Couleurs prémultipliées, l'alpha dans l'octet de poids fort.
    pixels: Vec<u32>,
    width: usize,
    height: usize,
    /// Pixels de la texture pour une unité de dessin.
    scale: f32,
    /// Taille de l'élément, sans la marge.
    size: (f32, f32),

    /// La même sur la carte graphique, envoyée au premier besoin.
    sent: OnceLock<Picture>,
}

impl Texture {
    /// `zoom` : pixels de l'image finale pour une unité de dessin.
    pub fn draw(
        kit: &super::pen::Kit,
        size: (f32, f32),
        margin: f32,
        zoom: f32,
        draw: impl FnOnce(&mut Pen) -> Result<()>,
    ) -> Result<Self> {
        let wide = (size.0.max(size.1) + 2.0 * margin).max(1.0);
        let scale = (zoom * DETAIL).clamp(0.01, MAX_SIDE / wide);
        // Deux pixels vides au bord : il se lisse tout seul en se recopiant.
        let side = |v: f32| (((v + 2.0 * margin) * scale).ceil() as u32 + 4).min(4096);
        let mut pixmap = Pixmap::new(side(size.0), side(size.1))
            .ok_or_else(|| Error::invalid("taille d'image impossible"))?;

        let centre = (pixmap.width() as f32 / 2.0, pixmap.height() as f32 / 2.0);
        let place = Transform::from_translate(centre.0, centre.1).pre_scale(scale, scale);
        draw(&mut Pen::new(&mut pixmap, place, kit))?;

        Ok(Self::new(&pixmap, scale, size))
    }

    fn new(pixmap: &Pixmap, scale: f32, size: (f32, f32)) -> Self {
        let pixels = pixmap.data().chunks_exact(4);
        Self {
            pixels: pixels
                .map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
                .collect(),
            width: pixmap.width() as usize,
            height: pixmap.height() as usize,
            scale,
            size,
            sent: OnceLock::new(),
        }
    }

    pub fn picture(&self, gpu: &Gpu) -> &Picture {
        self.sent.get_or_init(|| {
            let bytes: Vec<u8> = self.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            gpu.picture(&bytes, (self.width as u32, self.height as u32))
        })
    }

    /// Part de la texture que couvre une unité de dessin.
    pub fn span(&self) -> (f32, f32) {
        (
            self.scale / self.width as f32,
            self.scale / self.height as f32,
        )
    }

    /// Silhouette floue, en noir.
    pub fn shadow(&self, blur: f32) -> Option<Self> {
        let margin = blur.max(1.0) * 3.0;
        let scale = SHADOW_SCALE.min(self.scale);
        let side = |v: usize| (v as f32 / self.scale + 2.0 * margin) * scale;
        let mut pixmap = Pixmap::new(
            side(self.width).ceil().max(1.0) as u32,
            side(self.height).ceil().max(1.0) as u32,
        )?;

        // Moyenne des pixels que couvre chaque pixel réduit.
        let ratio = self.scale / scale;
        let (w, h) = (pixmap.width(), pixmap.height());
        let origin = |small: u32, large: usize| large as f32 / 2.0 - small as f32 / 2.0 * ratio;
        let (left, top) = (origin(w, self.width), origin(h, self.height));
        let steps = (ratio / 2.0).ceil().clamp(1.0, 8.0) as u32;
        let (stride, tall) = (self.width as i64, self.height as i64);

        for (index, pixel) in pixmap.data_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = (index as u32 % w, index as u32 / w);
            let mut sum = 0_u32;
            for j in 0..steps {
                for i in 0..steps {
                    let at = |v: u32, s: u32| (v as f32 + (s as f32 + 0.5) / steps as f32) * ratio;
                    let px = (left + at(x, i)).floor() as i64;
                    let py = (top + at(y, j)).floor() as i64;
                    if (0..stride).contains(&px) && (0..tall).contains(&py) {
                        sum += self.pixels[(py * stride + px) as usize] >> 24;
                    }
                }
            }
            pixel[3] = (sum / (steps * steps)) as u8;
        }
        soften(&mut pixmap, blur * scale);

        Some(Self::new(&pixmap, scale, self.size))
    }

    /// Couleur prémultipliée en un point, bords transparents.
    #[inline]
    fn sample(&self, x: f32, y: f32) -> u32 {
        let (x, y) = (x - 0.5, y - 0.5);
        // Presque de chant, un point peut tomber à l'infini : comparer avant de convertir.
        let inside = |v: f32, side: usize| v >= 0.0 && v + 1.0 < side as f32;
        if !inside(x, self.width) || !inside(y, self.height) {
            return 0;
        }

        // Positions en 256es de pixel.
        let (x, y) = ((x * 256.0) as usize, (y * 256.0) as usize);
        let at = (y >> 8) * self.width + (x >> 8);
        let (fx, fy) = ((x & 255) as u32, (y & 255) as u32);
        let line = |at: usize| match self.pixels.get(at..at + 2) {
            Some(&[a, b]) => mix(a, b, fx),
            _ => 0,
        };
        mix(line(at), line(at + self.width), fy)
    }
}

/// Mélange deux couleurs, deux composantes à la fois. `part` : celle de `b`, sur 256.
#[inline]
fn mix(a: u32, b: u32, part: u32) -> u32 {
    const HALF: u32 = 0x00ff_00ff;
    if a == b {
        return a;
    }
    let rest = 256 - part;
    let low = ((a & HALF) * rest + (b & HALF) * part) >> 8 & HALF;
    let high = ((a >> 8) & HALF) * rest + ((b >> 8) & HALF) * part;
    low | (high & !HALF)
}
/// Face posée dans l'espace.
pub(super) struct Standing<'a> {
    pub texture: Arc<Texture>,
    pub space: Space,
    pub look: &'a Transform3d,

    /// Le dos se lit à l'endroit.
    pub mirrored: bool,
    pub shine: bool,
}

impl Pen<'_> {
    /// Pose la moyenne de ces faces : une seule, ou quelques instants d'un mouvement vif.
    pub fn stand(&mut self, faces: &[Standing]) {
        let placed: Vec<(Matrix, &Standing)> = faces
            .iter()
            .map(|face| (self.placed(face, (0.0, 0.0), 1.0), face))
            .collect();
        self.blend(&placed);
    }

    /// Ombre de la face, sur le plan de la scène.
    pub fn cast(&mut self, shadow: &Standing, look: CastShadow) {
        let (away, spread, opacity) = look.fall(&shadow.space);

        // Dessinée en petit puis agrandie : elle est floue.
        let full = self.place;
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        let small = |side: u32| (side as f32 * SHADOW_SCALE).ceil().max(1.0) as u32;
        let Some(mut pixmap) = Pixmap::new(small(width), small(height)) else {
            return;
        };
        let place = full.post_scale(SHADOW_SCALE, SHADOW_SCALE);
        let mut pen = Pen::new(&mut pixmap, place, self.kit);
        let matrix = pen.placed(shadow, away, spread);
        pen.blend(&[(matrix, shadow)]);

        let paint = PixmapPaint {
            opacity: (opacity * self.alpha).clamp(0.0, 1.0),
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        let grow = Transform::from_scale(1.0 / SHADOW_SCALE, 1.0 / SHADOW_SCALE);
        self.pixmap
            .draw_pixmap(0, 0, pixmap.as_ref(), &paint, grow, None);
    }
    /// Passage de la texture à l'image finale.
    fn placed(&self, face: &Standing, away: (f32, f32), spread: f32) -> Matrix {
        let texture = &face.texture;
        let k = 1.0 / f64::from(texture.scale);
        let flip = if face.mirrored { -k } else { k };
        let half = |side: usize| side as f64 / 2.0;
        let flat = [
            [flip, 0.0, -flip * half(texture.width)],
            [0.0, k, -k * half(texture.height)],
            [0.0, 0.0, 1.0],
        ];

        let t = self
            .place
            .pre_translate(away.0, away.1)
            .pre_scale(spread, spread);
        let place = [
            [t.sx, t.kx, t.tx].map(f64::from),
            [t.ky, t.sy, t.ty].map(f64::from),
            [0.0, 0.0, 1.0],
        ];
        let standing = face.space.projection(face.look.perspective);
        product(&place, &product(&standing, &flat))
    }

    fn blend(&mut self, faces: &[(Matrix, &Standing)]) {
        let (width, height) = (self.pixmap.width() as usize, self.pixmap.height() as usize);
        let boxes = faces
            .iter()
            .map(|(matrix, face)| bounds(matrix, &face.texture, width, height));
        let Some((left, top, right, bottom)) =
            boxes.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        else {
            return;
        };
        if left >= right || top >= bottom {
            return;
        }

        // De chant, une face n'a pas d'inverse : rien à voir.
        let plans: Vec<Plan> = faces
            .iter()
            .filter_map(|(matrix, face)| Plan::new(matrix, face))
            .collect();
        let alpha = self.alpha.clamp(0.0, 1.0) / faces.len() as f32;
        let mut line = vec![[0.0_f32; 4]; right - left];
        let rows = self.pixmap.data_mut().chunks_exact_mut(width * 4);

        for (y, row) in rows.enumerate().take(bottom).skip(top) {
            line.fill([0.0; 4]);
            for plan in &plans {
                plan.copy(&mut line, left, y);
            }

            let target = row[left * 4..right * 4].chunks_exact_mut(4);
            for (pixel, color) in target.zip(&line) {
                if color[3] <= 0.0 {
                    continue;
                }
                let under = 1.0 - color[3] * alpha / 255.0;
                for (below, value) in pixel.iter_mut().zip(color) {
                    *below = (value * alpha + f32::from(*below) * under + 0.5) as u8;
                }
            }
        }
    }
}
/// Rectangle de l'image où tombe une texture.
fn bounds(
    m: &Matrix,
    texture: &Texture,
    width: usize,
    height: usize,
) -> (usize, usize, usize, usize) {
    let (w, h) = (texture.width as f64, texture.height as f64);
    let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| apply(m, x, y));
    // Un coin derrière la caméra se projette n'importe où : tout regarder.
    if corners.iter().any(|c| c[2] <= 1e-6) {
        return (0, 0, width, height);
    }

    let along = |axis: usize, limit: usize| {
        let values = corners.map(|c| c[axis] / c[2]);
        let least = values.iter().copied().fold(f64::INFINITY, f64::min);
        let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let edge = |v: f64| v.clamp(0.0, limit as f64) as usize;
        (edge((least - 1.0).floor()), edge((most + 1.0).ceil()))
    };
    let ((left, right), (top, bottom)) = (along(0, width), along(1, height));
    (left, top, right, bottom)
}

/// Face prête à être recopiée : pour chaque pixel de l'image, d'où il vient dans la texture.
struct Plan<'a> {
    texture: &'a Texture,
    back: Matrix,
    shine: Option<Shine>,
}

impl<'a> Plan<'a> {
    fn new(matrix: &Matrix, face: &'a Standing) -> Option<Self> {
        Some(Self {
            texture: &face.texture,
            back: inverse(matrix)?,
            shine: face.shine.then(|| Shine::new(face)),
        })
    }

    /// Ajoute à `line` ce que la ligne `y` de l'image montre à partir de `left`.
    fn copy(&self, line: &mut [[f32; 4]], left: usize, y: usize) {
        let (w, h) = (self.texture.width as f32, self.texture.height as f32);

        // Un pixel à droite ajoute toujours la même chose : la division seule reste à faire.
        let across = [0, 1, 2].map(|i| self.back[i][0] as f32);
        let down = [0, 1, 2].map(|i| self.back[i][1] as f32);

        for (block, pixels) in line.chunks_mut(BLOCK).enumerate() {
            let x = (left + block * BLOCK) as f64 + 0.5;
            let start = apply(&self.back, x, y as f64 + 0.5).map(|v| v as f32);
            let at = |column: usize| {
                let [a, b, c] = [0, 1, 2].map(|i| start[i] + across[i] * column as f32);
                (a / c, b / c, c)
            };

            // Déplacement dans la texture quand on avance d'un pixel à l'écran : presque le
            // même d'un bout à l'autre de quelques pixels.
            let (mx, my, mc) = at(pixels.len() / 2);
            let step = |v: [f32; 3]| ((v[0] - mx * v[2]) / mc, (v[1] - my * v[2]) / mc);
            let (right, under) = (step(across), step(down));
            let reach = |v: (f32, f32)| v.0.abs().max(v.1.abs());
            let around = (reach(right) + reach(under)) * BLOCK as f32 + 1.0;
            let outside = mx < -around || my < -around || mx > w + around || my > h + around;
            if mc > 0.0 && outside {
                continue;
            }

            let count = |v: (f32, f32)| (reach(v) - 0.35).ceil().clamp(1.0, MAX_SAMPLES);
            let (columns, rows) = (count(right), count(under));
            let weight = 1.0 / (columns * rows);

            for (column, pixel) in pixels.iter_mut().enumerate() {
                let (tx, ty, c) = at(column);
                if c <= 0.0 {
                    continue;
                }

                let mut color = [0.0_f32; 4];
                for j in 0..rows as u32 {
                    let v = (j as f32 + 0.5) / rows - 0.5;
                    for i in 0..columns as u32 {
                        let u = (i as f32 + 0.5) / columns - 0.5;
                        let sample = self.texture.sample(
                            tx + right.0 * u + under.0 * v,
                            ty + right.1 * u + under.1 * v,
                        );
                        for (sum, byte) in color.iter_mut().zip(sample.to_le_bytes()) {
                            *sum += f32::from(byte);
                        }
                    }
                }
                if color[3] <= 0.0 {
                    continue;
                }

                let light = match &self.shine {
                    Some(shine) => shine.at(tx / w - 0.5, ty / h - 0.5),
                    None => 0.0,
                };
                let white = color[3] * light;
                for (sum, value) in pixel[..3].iter_mut().zip(color) {
                    *sum += (value * (1.0 - light) + white) * weight;
                }
                pixel[3] += color[3] * weight;
            }
        }
    }
}
/// Bande claire en diagonale, qui traverse l'élément quand il tourne.
struct Shine {
    middle: f32,
    mirror: f32,
    slope: f32,
}

impl Shine {
    fn new(face: &Standing) -> Self {
        // Angle ramené entre −90 et 90° : le dos brille comme l'avant.
        let angle = (face.space.y + 90.0).rem_euclid(180.0) - 90.0;
        Self {
            middle: -0.8 + angle / 16.0 + face.space.x / 40.0,
            mirror: if face.mirrored { -1.0 } else { 1.0 },
            slope: 0.45 * face.texture.size.1 / face.texture.size.0.max(1.0),
        }
    }

    /// Part de blanc en un point, donné depuis le centre en fraction de la taille.
    fn at(&self, x: f32, y: f32) -> f32 {
        let away = (self.mirror * x + self.slope * y - self.middle) / 0.16;
        if away.abs() > 2.6 {
            return 0.0;
        }
        SHINE * (-away * away).exp()
    }
}
#[cfg(test)]
impl Texture {
    pub(super) fn green_bounds(&self) -> [f32; 4] {
        let mut bounds = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for (index, pixel) in self.pixels.iter().enumerate() {
            let [r, g, b, a] = pixel.to_le_bytes();
            if g <= r || g <= b || a < 128 {
                continue;
            }
            let x = ((index % self.width) as f32 + 0.5 - self.width as f32 / 2.0) / self.scale;
            let y = ((index / self.width) as f32 + 0.5 - self.height as f32 / 2.0) / self.scale;
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        bounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{
        pen::{plate, Kit},
        Theme,
    };

    fn turned(x: f32, y: f32) -> Space {
        Space {
            x,
            y,
            ..Space::default()
        }
    }

    #[test]
    fn planes_turn_towards_and_away() {
        assert!(!turned(0.0, 0.0).is_turned());
        assert!(!turned(0.0, 89.0).is_turned() && turned(0.0, 91.0).is_turned());
        assert!(turned(180.0, 0.0).is_turned() && !turned(180.0, 180.0).is_turned());

        // À droite, plus loin, donc plus petit ; à gauche, l'inverse.
        let m = turned(0.0, 40.0).projection(1200.0);
        let at = |x: f64, y: f64| {
            let [a, b, c] = apply(&m, x, y);
            (a / c, b / c)
        };
        assert!(at(300.0, 200.0).1 < 200.0 && at(-300.0, 200.0).1 > 200.0);
        assert_eq!(at(0.0, 0.0), (0.0, 0.0));

        let m = product(&m, &[[2.0, 0.3, 5.0], [0.0, 1.0, 7.0], [0.0, 0.0, 1.0]]);
        let same = product(&m, &inverse(&m).unwrap());
        for (i, row) in same.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                let wanted = if i == j { 1.0 } else { 0.0 };
                assert!((value - wanted).abs() < 1e-9, "{same:?}");
            }
        }
        assert!(inverse(&turned(0.0, 90.0).projection(0.0)).is_none_or(|m| m[0][0].abs() > 1e6));
    }

    /// Rouge à gauche, bleu à droite, sur fond vide.
    fn stood(space: Space, mirrored: bool) -> Pixmap {
        let theme = Theme::default();
        let files = crate::scene::Files::default();
        let kit = Kit::new(&theme, &files, std::iter::empty()).unwrap();
        let texture = Texture::draw(&kit, (200.0, 100.0), 4.0, 1.0, |pen| {
            pen.fill(plate(200.0, 100.0, 0.0), [255, 0, 0, 255]);
            pen.moved(50.0, 0.0)
                .fill(plate(100.0, 100.0, 0.0), [0, 0, 255, 255]);
            Ok(())
        })
        .unwrap();

        let mut pixmap = Pixmap::new(300, 300).unwrap();
        let place = tiny_skia::Transform::from_translate(150.0, 150.0);
        let look = Transform3d::default();
        Pen::new(&mut pixmap, place, &kit).stand(&[Standing {
            texture: Arc::new(texture),
            space,
            look: &look,
            mirrored,
            shine: false,
        }]);
        pixmap
    }

    fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let p = pixmap.pixel(x, y).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    }

    #[test]
    fn a_flat_copy_changes_nothing() {
        let flat = stood(Space::default(), false);
        assert_eq!(pixel(&flat, 100, 150), [255, 0, 0, 255]);
        assert_eq!(pixel(&flat, 200, 150), [0, 0, 255, 255]);
        assert_eq!(pixel(&flat, 150, 110)[3], 255);
        assert_eq!(pixel(&flat, 150, 90)[3], 0);
        assert_eq!(pixel(&flat, 40, 150)[3], 0);
    }

    #[test]
    fn tilted_edges_are_smooth() {
        let tilted = stood(turned(10.0, 45.0), false);
        // Sur le bord du haut, en biais, il y a des pixels à demi couverts.
        let partial = tilted
            .pixels()
            .iter()
            .filter(|p| (20..236).contains(&p.alpha()))
            .count();
        assert!((60..1200).contains(&partial), "{partial}");
        // Plus étroit qu'à plat.
        let wide = (0..300)
            .filter(|x| pixel(&tilted, *x, 150)[3] > 128)
            .count();
        assert!((120..165).contains(&wide), "{wide}");
    }

    #[test]
    fn the_back_reads_the_right_way_round() {
        // Retourné sans miroir, le rouge passe à droite ; avec, il reste à gauche.
        let plain = stood(turned(0.0, 180.0), false);
        assert_eq!(pixel(&plain, 200, 150), [255, 0, 0, 255]);
        let readable = stood(turned(0.0, 180.0), true);
        assert_eq!(pixel(&readable, 100, 150), [255, 0, 0, 255]);

        let edge = stood(turned(0.0, 90.0), false);
        assert!(edge.pixels().iter().filter(|p| p.alpha() > 40).count() < 400);
        for step in 0..60 {
            stood(
                turned(0.001 * step as f32, 89.97 + 0.001 * step as f32),
                false,
            );
        }
    }

    #[test]
    fn shadows_keep_the_shape() {
        let theme = Theme::default();
        let files = crate::scene::Files::default();
        let kit = Kit::new(&theme, &files, std::iter::empty()).unwrap();
        let texture = Texture::draw(&kit, (400.0, 200.0), 4.0, 1.0, |pen| {
            pen.fill(plate(400.0, 200.0, 0.0), [255, 255, 255, 255]);
            Ok(())
        })
        .unwrap();
        let shadow = texture.shadow(20.0).unwrap();
        let alpha = |x: usize, y: usize| shadow.pixels[y * shadow.width + x] >> 24;
        let middle = (shadow.width / 2, shadow.height / 2);
        assert!(alpha(middle.0, middle.1) > 240 && alpha(0, 0) < 3);
        assert_eq!(shadow.pixels[0] & 0x00ff_ffff, 0);
    }
}
