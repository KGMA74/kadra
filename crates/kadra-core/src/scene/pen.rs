//! Pinceau des scènes : formes, textes, ombres et calques.
//!
//! Tout se dessine dans une unité où le petit côté de l'image vaut 1080.

use std::{
    collections::HashMap,
    f32::consts::TAU,
    sync::{Arc, Mutex, PoisonError},
};

use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, Point, Rect, SpreadMode, Stroke, Transform,
};
use ttf_parser::{Face, GlyphId};

use super::{Align, Files, Theme};
use crate::{fonts, Error, Result};

pub(super) type Rgba = [u8; 4];

pub(super) const WHITE: Rgba = [255, 255, 255, 255];

/// Dessine les lettres que la police choisie n'a pas.
const SPARE: &str = "Inter";

/// Une ombre est floue : dessinée au quart de sa taille, elle ne perd rien.
const SHADOW_SCALE: f32 = 0.25;

/// Interligne, en plus de la hauteur des lettres.
const LINE_GAP: f32 = 10.0;

type ShadowKey = (u32, u32, u32, u32);

/// Ce qui sert à toutes les images d'une scène.
pub(super) struct Kit<'a> {
    pub theme: &'a Theme,
    faces: HashMap<String, Face<'static>>,
    spare: Face<'static>,
    shadows: Mutex<HashMap<ShadowKey, Arc<Pixmap>>>,
    pub files: &'a Files,
}

fn face(name: &str) -> Result<Face<'static>> {
    fonts::scene_font(name)
        .and_then(|data| Face::parse(data, 0).ok())
        .ok_or_else(|| Error::invalid(format!("police illisible : {name}")))
}

impl<'a> Kit<'a> {
    /// `fonts` : polices demandées par les textes, en plus de celles du thème.
    pub fn new(
        theme: &'a Theme,
        files: &'a Files,
        fonts: impl Iterator<Item = &'a str>,
    ) -> Result<Self> {
        let mut faces = HashMap::new();
        let usual = [theme.fonts.bold.as_str(), theme.fonts.medium.as_str()];
        for name in fonts.chain(usual) {
            faces.insert(name.to_owned(), face(name)?);
        }

        Ok(Self {
            theme,
            faces,
            spare: face(SPARE)?,
            shadows: Mutex::default(),
            files,
        })
    }

    /// Couleur du thème, déjà vérifiée à la lecture de la scène.
    pub fn color(&self, name: &str) -> Rgba {
        self.theme.color(name).unwrap_or(WHITE)
    }

    pub fn bold(&self, size: f32, color: Rgba) -> Ink<'_> {
        self.ink(&self.theme.fonts.bold, size, color)
    }

    pub fn medium(&self, size: f32, color: Rgba) -> Ink<'_> {
        self.ink(&self.theme.fonts.medium, size, color)
    }

    pub fn ink(&self, font: &str, size: f32, color: Rgba) -> Ink<'_> {
        Ink {
            face: self.faces.get(font).unwrap_or(&self.spare),
            spare: &self.spare,
            size,
            color,
        }
    }

    /// Dégradé des cartes.
    pub fn card_colors(&self) -> [Rgba; 2] {
        let look = &self.theme.card;
        [&look.from, &look.to].map(|paint| self.theme.paint(paint).unwrap_or(WHITE))
    }

    /// Rectangle arrondi flou, en noir.
    fn shadow(&self, w: f32, h: f32, radius: f32, blur: f32) -> Option<Arc<Pixmap>> {
        let key = [w, h, radius, blur].map(|v| (v * 4.0).round() as u32);
        let key = (key[0], key[1], key[2], key[3]);

        let mut shadows = self.shadows.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(shadow) = shadows.get(&key) {
            return Some(shadow.clone());
        }

        let margin = blur * 3.0;
        let size = |v: f32| ((v + 2.0 * margin) * SHADOW_SCALE).ceil().max(1.0) as u32;
        let mut pixmap = Pixmap::new(size(w), size(h))?;
        let place = Transform::from_scale(SHADOW_SCALE, SHADOW_SCALE);
        let path = rounded(margin, margin, w, h, radius)?;
        pixmap.fill_path(
            &path,
            &solid([0, 0, 0, 255], 1.0),
            FillRule::Winding,
            place,
            None,
        );
        soften(&mut pixmap, blur * SHADOW_SCALE);

        let shadow = Arc::new(pixmap);
        shadows.insert(key, shadow.clone());
        Some(shadow)
    }
}

/// Police, taille et couleur d'un texte.
#[derive(Clone, Copy)]
pub(super) struct Ink<'a> {
    face: &'a Face<'static>,
    spare: &'a Face<'static>,
    pub size: f32,
    pub color: Rgba,
}

fn caption_ink(font: &str, size: f64) -> Option<(Face<'static>, Face<'static>, f32)> {
    let face = Face::parse(fonts::bundled(font)?.data, 0).ok()?;
    let spare = Face::parse(fonts::scene_font(SPARE)?, 0).ok()?;
    Some((face, spare, size as f32))
}

pub(crate) fn caption_width(font: &str, size: f64, line: &str) -> Option<f64> {
    let (face, spare, size) = caption_ink(font, size)?;
    let ink = Ink {
        face: &face,
        spare: &spare,
        size,
        color: WHITE,
    };
    Some(f64::from(ink.width(line)))
}

/// Enveloppe des glyphes du texte centré, sans les espaces en bord de ligne.
pub(crate) fn caption_bounds(font: &str, size: f64, text: &str) -> Option<[f64; 4]> {
    let (face, spare, size) = caption_ink(font, size)?;
    let ink = Ink {
        face: &face,
        spare: &spare,
        size,
        color: WHITE,
    };
    let path = ink.outline(text)?;
    let b = path.compute_tight_bounds()?;
    Some([b.left(), b.top(), b.right(), b.bottom()].map(f64::from))
}

impl Ink<'_> {
    /// Police qui a cette lettre, la lettre, et l'échelle de la police.
    fn glyph(&self, c: char) -> Option<(&Face<'static>, GlyphId, f32)> {
        [self.face, self.spare].into_iter().find_map(|face| {
            let glyph = face.glyph_index(c)?;
            Some((face, glyph, self.size / f32::from(face.units_per_em())))
        })
    }

    fn advance(&self, c: char) -> f32 {
        self.glyph(c).map_or(0.0, |(face, glyph, scale)| {
            f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * scale
        })
    }

    /// Largeur d'une ligne.
    pub fn width(&self, line: &str) -> f32 {
        line.chars().map(|c| self.advance(c)).sum()
    }

    /// Largeur et hauteur d'un texte de plusieurs lignes.
    pub fn block(&self, text: &str) -> (f32, f32) {
        let width = text.split('\n').map(|l| self.width(l)).fold(0.0, f32::max);
        (width, text.split('\n').count() as f32 * self.line_height())
    }

    pub fn line_height(&self) -> f32 {
        self.size * 1.05 + LINE_GAP * (self.size / 50.0).min(1.0)
    }

    /// Hauteur d'une capitale.
    pub fn cap(&self) -> f32 {
        let units = f32::from(self.face.units_per_em());
        let cap = self.face.capital_height().filter(|cap| *cap > 0);
        cap.map_or(0.7, |cap| f32::from(cap) / units) * self.size
    }

    /// Tracé d'un texte centré sur l'origine, comme `Pen::text`.
    pub fn outline(self, text: &str) -> Option<Path> {
        let lines: Vec<&str> = text.split('\n').collect();
        let tall = self.cap() + (lines.len() - 1) as f32 * self.line_height();
        let mut path = PathBuilder::new();

        for (index, line) in lines.into_iter().enumerate() {
            let baseline = self.cap() - tall / 2.0 + index as f32 * self.line_height();
            trace(&mut path, line, self, 0.0, baseline, Align::Center);
        }
        path.finish()
    }

    /// Plus petit, pour tenir dans cette largeur.
    pub fn fit(mut self, text: &str, width: f32) -> Self {
        let natural = self.block(text).0;
        if natural > width && width > 0.0 {
            self.size *= width / natural;
        }
        self
    }
}

pub(super) struct Pen<'a> {
    pub pixmap: &'a mut Pixmap,
    pub place: Transform,
    pub alpha: f32,
    pub kit: &'a Kit<'a>,
}

impl<'a> Pen<'a> {
    pub fn new(pixmap: &'a mut Pixmap, place: Transform, kit: &'a Kit<'a>) -> Self {
        Self {
            pixmap,
            place,
            alpha: 1.0,
            kit,
        }
    }

    /// Même pinceau, posé ailleurs.
    pub fn at(&mut self, place: Transform, alpha: f32) -> Pen<'_> {
        Pen {
            pixmap: self.pixmap,
            place: self.place.pre_concat(place),
            alpha: self.alpha * alpha,
            kit: self.kit,
        }
    }

    pub fn moved(&mut self, x: f32, y: f32) -> Pen<'_> {
        self.at(Transform::from_translate(x, y), 1.0)
    }

    /// Dessine à part puis pose le tout, coupé à `window` s'il est donné. Sans calque, les
    /// parties d'un élément à demi effacé se verraient les unes à travers les autres.
    pub fn layer(
        &mut self,
        window: Option<Path>,
        draw: impl FnOnce(&mut Pen) -> Result<()>,
    ) -> Result<()> {
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        let mut layer = Pixmap::new(width, height)
            .ok_or_else(|| Error::invalid("taille d'image impossible"))?;
        draw(&mut Pen::new(&mut layer, self.place, self.kit))?;

        if let Some(window) = window {
            let mut mask = tiny_skia::Mask::new(width, height)
                .ok_or_else(|| Error::invalid("taille d'image impossible"))?;
            mask.fill_path(&window, FillRule::Winding, true, self.place);
            layer.apply_mask(&mask);
        }

        let paint = PixmapPaint {
            opacity: self.alpha.clamp(0.0, 1.0),
            ..PixmapPaint::default()
        };
        self.pixmap
            .draw_pixmap(0, 0, layer.as_ref(), &paint, Transform::identity(), None);
        Ok(())
    }

    pub fn fill(&mut self, path: Option<Path>, color: Rgba) {
        if let Some(path) = path {
            let paint = solid(color, self.alpha);
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, self.place, None);
        }
    }

    pub fn stroke(&mut self, path: Option<Path>, color: Rgba, width: f32) {
        if let Some(path) = path {
            let stroke = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            let paint = solid(color, self.alpha);
            self.pixmap
                .stroke_path(&path, &paint, &stroke, self.place, None);
        }
    }

    /// Remplit d'un dégradé de `from` à `to`.
    pub fn gradient(&mut self, path: Option<Path>, from: (Point, Rgba), to: (Point, Rgba)) {
        let Some(path) = path else { return };

        let stops = vec![
            GradientStop::new(0.0, tint(from.1, self.alpha)),
            GradientStop::new(1.0, tint(to.1, self.alpha)),
        ];
        let mut paint = solid(from.1, self.alpha);
        let identity = Transform::identity();
        if let Some(shader) = LinearGradient::new(from.0, to.0, stops, SpreadMode::Pad, identity) {
            paint.shader = shader;
        }
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, self.place, None);
    }

    /// Ombre d'un rectangle arrondi centré.
    pub fn shadow(&mut self, size: (f32, f32), radius: f32, look: Shadow) {
        let Some(shadow) = self.kit.shadow(size.0, size.1, radius, look.blur) else {
            return;
        };

        let margin = look.blur * 3.0;
        let place = self
            .place
            .pre_translate(-size.0 / 2.0 - margin, -size.1 / 2.0 - margin + look.drop)
            .pre_scale(1.0 / SHADOW_SCALE, 1.0 / SHADOW_SCALE);
        let paint = PixmapPaint {
            opacity: (look.alpha * self.alpha).clamp(0.0, 1.0),
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        self.pixmap
            .draw_pixmap(0, 0, shadow.as_ref().as_ref(), &paint, place, None);
    }

    /// Ligne de texte posée sur `baseline`.
    pub fn line(&mut self, text: &str, ink: Ink, x: f32, baseline: f32, align: Align) {
        let mut path = PathBuilder::new();
        trace(&mut path, text, ink, x, baseline, align);
        self.fill(path.finish(), ink.color);
    }

    /// Ligne de texte dont les capitales sont centrées sur `middle`.
    pub fn centred(&mut self, text: &str, ink: Ink, x: f32, middle: f32, align: Align) {
        self.line(text, ink, x, middle + ink.cap() / 2.0, align);
    }

    /// Texte de plusieurs lignes centré en hauteur sur l'origine. `shown` : nombre de
    /// lettres déjà écrites, la mise en page ne bouge pas pendant que le texte s'écrit.
    pub fn text(&mut self, text: &str, ink: Ink, align: Align, shown: Option<usize>) {
        let lines: Vec<&str> = text.split('\n').collect();
        let tall = ink.cap() + (lines.len() - 1) as f32 * ink.line_height();
        let mut left = shown.unwrap_or(usize::MAX);
        let mut path = PathBuilder::new();

        for (index, line) in lines.into_iter().enumerate() {
            let baseline = ink.cap() - tall / 2.0 + index as f32 * ink.line_height();
            let x = match align {
                Align::Left => 0.0,
                Align::Center => -ink.width(line) / 2.0,
                Align::Right => -ink.width(line),
            };
            let written: String = line.chars().take(left).collect();
            trace(&mut path, &written, ink, x, baseline, Align::Left);

            // Le saut de ligne compte pour un caractère.
            left = left.saturating_sub(line.chars().count() + 1);
        }

        self.fill(path.finish(), ink.color);
    }

    /// Disque avec une coche ou une croix.
    pub fn mark(&mut self, x: f32, y: f32, radius: f32, ok: bool, colors: (Rgba, Rgba)) {
        let (disc, sign) = colors;
        self.fill(PathBuilder::from_circle(x, y, radius), disc);

        let mut path = PathBuilder::new();
        let mut line = |points: &[(f32, f32)]| {
            for (i, (dx, dy)) in points.iter().enumerate() {
                let (px, py) = (x + dx * radius, y + dy * radius);
                if i == 0 {
                    path.move_to(px, py);
                } else {
                    path.line_to(px, py);
                }
            }
        };

        if ok {
            line(&[(-0.42, 0.02), (-0.1, 0.34), (0.44, -0.3)]);
        } else {
            line(&[(-0.33, -0.33), (0.33, 0.33)]);
            line(&[(0.33, -0.33), (-0.33, 0.33)]);
        }
        self.stroke(path.finish(), sign, radius * 0.21);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Shadow {
    pub blur: f32,
    /// Décalage vers le bas.
    pub drop: f32,
    pub alpha: f32,
}

fn tint([r, g, b, a]: Rgba, alpha: f32) -> Color {
    let alpha = f32::from(a) * alpha.clamp(0.0, 1.0);
    Color::from_rgba8(r, g, b, alpha.round() as u8)
}

fn solid(color: Rgba, alpha: f32) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color(tint(color, alpha));
    paint
}

/// Même couleur, plus ou moins opaque.
pub(super) fn faded([r, g, b, a]: Rgba, alpha: f32) -> Rgba {
    [r, g, b, (f32::from(a) * alpha).round() as u8]
}

pub(super) fn blend(a: Rgba, b: Rgba, x: f32) -> Rgba {
    let x = x.clamp(0.0, 1.0);
    [0, 1, 2, 3].map(|i| {
        let (a, b) = (f32::from(a[i]), f32::from(b[i]));
        (a + (b - a) * x).round() as u8
    })
}

/// Flou d'une ombre, dont seule l'opacité compte.
pub(super) fn soften(pixmap: &mut Pixmap, sigma: f32) {
    smear(pixmap, sigma, 3, 1.0);
}

/// Trois moyennes glissantes d'un canal, presque un flou gaussien d'écart type `sigma`, puis
/// multiplié par `gain`.
pub(super) fn smear(pixmap: &mut Pixmap, sigma: f32, channel: usize, gain: f32) {
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    let pixels = pixmap.data().chunks(4);
    let mut values: Vec<f32> = pixels.map(|p| f32::from(p[channel])).collect();
    let reach = ((4.0 * sigma * sigma + 1.0).sqrt() / 2.0 - 0.5).round() as usize;

    let pass = |values: &mut [f32], start: usize, step: usize, count: usize| {
        let line: Vec<f32> = (0..count).map(|i| values[start + i * step]).collect();
        let mut sum: f32 = line.iter().take(reach).sum();
        for i in 0..count {
            sum += line.get(i + reach).copied().unwrap_or(0.0);
            values[start + i * step] = sum / (2 * reach + 1) as f32;
            if i >= reach {
                sum -= line[i - reach];
            }
        }
    };

    for _ in 0..3 {
        (0..h).for_each(|y| pass(&mut values, y * w, 1, w));
        (0..w).for_each(|x| pass(&mut values, x, w, h));
    }

    for (pixel, value) in pixmap.data_mut().chunks_mut(4).zip(values) {
        pixel[channel] = (value * gain).round().clamp(0.0, 255.0) as u8;
    }
}

fn trace(path: &mut PathBuilder, text: &str, ink: Ink, x: f32, baseline: f32, align: Align) {
    let mut x = match align {
        Align::Left => x,
        Align::Center => x - ink.width(text) / 2.0,
        Align::Right => x - ink.width(text),
    };

    for c in text.chars() {
        if let Some((face, glyph, scale)) = ink.glyph(c) {
            let mut outline = Outline {
                builder: path,
                x,
                y: baseline,
                scale,
            };
            face.outline_glyph(glyph, &mut outline);
        }
        x += ink.advance(c);
    }
}

/// Lettres d'une police (y vers le haut) vers l'image (y vers le bas).
struct Outline<'a> {
    builder: &'a mut PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}

impl Outline<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.builder.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.builder.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.builder.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.builder.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

/// Rectangle aux coins arrondis.
pub(super) fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }

    let r = radius.clamp(0.0, w.min(h) / 2.0);
    if r <= 0.0 {
        return Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    let k = r * 0.447_715; // 1 − 0,5523 : la courbe de Bézier qui imite le quart de cercle.

    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + k, x + k, y, x + r, y);
    path.close();
    path.finish()
}

/// Rectangle arrondi centré sur l'origine.
pub(super) fn plate(w: f32, h: f32, radius: f32) -> Option<Path> {
    rounded(-w / 2.0, -h / 2.0, w, h, radius)
}

/// Cercle, ou part de cercle depuis midi dans le sens des aiguilles d'une montre.
pub(super) fn arc(radius: f32, progress: f32, pie: bool) -> Option<Path> {
    if radius <= 0.0 || progress <= 0.0 {
        return None;
    }

    if progress >= 1.0 {
        return PathBuilder::from_circle(0.0, 0.0, radius);
    }

    let steps = (progress * 180.0).ceil().max(2.0) as usize;
    let mut points: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let angle = -TAU / 4.0 + TAU * progress * i as f32 / steps as f32;
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    if pie {
        points.push((0.0, 0.0));
    }

    polygon(&points, pie)
}

fn polygon(points: &[(f32, f32)], closed: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    path.move_to(first.0, first.1);
    rest.iter().for_each(|(x, y)| path.line_to(*x, *y));
    if closed {
        path.close();
    }
    path.finish()
}

/// Partie d'une ellipse qui tient dans un rectangle arrondi centré sur l'origine.
pub(super) fn ellipse_in_plate(
    centre: (f32, f32),
    radii: (f32, f32),
    size: (f32, f32),
    radius: f32,
) -> Option<Path> {
    const STEPS: usize = 180;
    let turn = |i: usize, n: usize| (TAU * i as f32 / n as f32).sin_cos();

    let mut shape: Vec<(f32, f32)> = (0..STEPS)
        .map(|i| {
            let (sin, cos) = turn(i, STEPS);
            (centre.0 + radii.0 * cos, centre.1 + radii.1 * sin)
        })
        .collect();

    // Bord du rectangle, dans le sens des aiguilles d'une montre à l'écran.
    let (cx, cy) = (size.0 / 2.0 - radius, size.1 / 2.0 - radius);
    let edge: Vec<(f32, f32)> = (0..48)
        .map(|i| {
            // Un demi-pas de décalage : aucun point ne tombe entre deux coins.
            let (sin, cos) = (TAU * (i as f32 + 0.5) / 48.0).sin_cos();
            (
                cx.copysign(cos) + radius * cos,
                cy.copysign(sin) + radius * sin,
            )
        })
        .collect();

    // Les deux formes sont convexes : chaque côté du rectangle retire ce qui dépasse.
    for (i, a) in edge.iter().enumerate() {
        let b = edge[(i + 1) % edge.len()];
        let side = |p: &(f32, f32)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
        let mut kept = Vec::with_capacity(shape.len() + 1);

        for (j, p) in shape.iter().enumerate() {
            let q = shape[(j + 1) % shape.len()];
            let (sp, sq) = (side(p), side(&q));
            if sp >= 0.0 {
                kept.push(*p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let x = sp / (sp - sq);
                kept.push((p.0 + (q.0 - p.0) * x, p.1 + (q.1 - p.1) * x));
            }
        }
        shape = kept;
    }

    polygon(&shape, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_and_plates() {
        let bounds = arc(10.0, 0.25, false).unwrap().bounds();
        assert!(bounds.left() >= -0.01 && bounds.top() <= -9.9);
        assert!(arc(10.0, 0.0, true).is_none());
        assert!(rounded(0.0, 0.0, 0.0, 5.0, 1.0).is_none());
    }

    #[test]
    fn the_ellipse_stays_in_the_plate() {
        let path = ellipse_in_plate((40.0, -20.0), (40.0, 35.0), (100.0, 60.0), 8.0).unwrap();
        let bounds = path.bounds();
        assert!(bounds.right() <= 50.01 && bounds.top() >= -30.01);
        assert!(bounds.left() < 5.0 && bounds.bottom() > 14.0);
    }

    #[test]
    fn shadows_are_soft_and_kept() {
        let theme = Theme::default();
        let files = Files::default();
        let kit = Kit::new(&theme, &files, std::iter::empty()).unwrap();
        let shadow = kit.shadow(400.0, 200.0, 20.0, 30.0).unwrap();
        let alpha = |x: u32, y: u32| shadow.pixel(x, y).unwrap().alpha();

        let (w, h) = (shadow.width(), shadow.height());
        assert!(alpha(w / 2, h / 2) > 230);
        assert!(alpha(0, 0) < 3);
        // Au bord du rectangle, la moitié.
        let edge = alpha(w / 2, (90.0 * SHADOW_SCALE) as u32);
        assert!((100..160).contains(&edge), "{edge}");
        assert_eq!(kit.shadows.lock().unwrap().len(), 1);
        kit.shadow(400.0, 200.0, 20.0, 30.0).unwrap();
        assert_eq!(kit.shadows.lock().unwrap().len(), 1);
    }

    #[test]
    fn unknown_letters_use_the_spare_font() {
        let theme = Theme::default();
        let files = Files::default();
        let kit = Kit::new(&theme, &files, std::iter::empty()).unwrap();
        let ink = kit.bold(50.0, WHITE);
        assert!(ink.width("Ж") > 10.0);
        assert!(ink.fit("Un texte bien trop long", 100.0).size < 50.0);
        assert_eq!(ink.fit("a", 100.0).size, 50.0);
    }
}
