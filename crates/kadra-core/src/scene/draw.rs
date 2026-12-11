//! Dessin d'une scène, image par image.

use std::f32::consts::TAU;

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point,
    SpreadMode, Stroke, Transform,
};

use super::{parse_color, Align, Element, Grow, Pose, Scene, Shape};
use crate::{fonts, Error, Result};

/// Police des textes sans police choisie, si le système l'a.
const SYSTEM_BOLD: &str = "C:/Windows/Fonts/arialbd.ttf";
const FALLBACK: &str = "Archivo Black";

/// Dessine chaque image (RGBA, opaque) et la passe à `sink` ; `sink` retourne
/// `false` pour arrêter.
pub fn render_frames(
    scene: &Scene,
    width: u32,
    height: u32,
    fps: u32,
    mut sink: impl FnMut(&[u8]) -> bool,
) -> Result<()> {
    scene.validate()?;

    let canvas = Canvas::new(scene, width, height)?;
    let frames = (scene.duration * fps as f32).ceil() as usize;

    for frame in 0..frames {
        let pixmap = canvas.draw(frame as f32 / fps as f32)?;
        if !sink(pixmap.data()) {
            break;
        }
    }

    Ok(())
}

struct Canvas<'a> {
    scene: &'a Scene,
    width: f32,
    height: f32,
    background: Paint<'static>,
    fonts: Vec<(Option<String>, Vec<u8>)>,
}

impl<'a> Canvas<'a> {
    fn new(scene: &'a Scene, width: u32, height: u32) -> Result<Self> {
        let top = color(&scene.background, 1.0)?;
        let mut background = Paint::default();
        background.set_color(top);

        if let Some(bottom) = &scene.background_to {
            let stops = vec![
                GradientStop::new(0.0, top),
                GradientStop::new(1.0, color(bottom, 1.0)?),
            ];
            let (start, end) = (Point::from_xy(0.0, 0.0), Point::from_xy(0.0, height as f32));
            if let Some(shader) =
                LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
            {
                background.shader = shader;
            }
        }

        // Chaque police n'est lue qu'une fois.
        let mut fonts: Vec<(Option<String>, Vec<u8>)> = Vec::new();
        for element in &scene.elements {
            let name = match &element.shape {
                Shape::Text { font, .. } | Shape::Counter { font, .. } => font.clone(),
                _ => continue,
            };

            if !fonts.iter().any(|(known, _)| *known == name) {
                let data = font_data(name.as_deref());
                fonts.push((name, data));
            }
        }

        Ok(Self {
            scene,
            width: width as f32,
            height: height as f32,
            background,
            fonts,
        })
    }

    fn draw(&self, t: f32) -> Result<Pixmap> {
        let mut pixmap = Pixmap::new(self.width as u32, self.height as u32)
            .ok_or_else(|| Error::invalid("taille d'image impossible"))?;

        let all = tiny_skia::Rect::from_xywh(0.0, 0.0, self.width, self.height);
        if let Some(all) = all {
            pixmap.fill_rect(all, &self.background, Transform::identity(), None);
        }

        for element in &self.scene.elements {
            if let Some(pose) = element.pose(t) {
                self.element(&mut pixmap, element, pose)?;
            }
        }

        Ok(pixmap)
    }

    fn element(&self, pixmap: &mut Pixmap, element: &Element, pose: Pose) -> Result<()> {
        if pose.opacity <= 0.0 || pose.scale <= 0.0 {
            return Ok(());
        }

        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color(color(&element.color, pose.opacity)?);

        let transform = Transform::from_translate(pose.x * self.width, pose.y * self.height)
            .pre_rotate(pose.rotation)
            .pre_scale(pose.scale, pose.scale);

        let w = self.width;
        let p = pose.progress.clamp(0.0, 1.0);

        match &element.shape {
            Shape::Text {
                text,
                size,
                font,
                align,
            } => {
                let visible = (p * text.chars().count() as f32).round() as usize;
                let shown: String = text.chars().take(visible).collect();
                let path = self.text(font, &shown, size * w, *align, text);
                fill(pixmap, path, &paint, transform);
            }

            Shape::Counter {
                from,
                to,
                decimals,
                prefix,
                suffix,
                size,
                font,
                ..
            } => {
                let value = from + (to - from) * p as f64;
                let decimals = *decimals as usize;
                let label = format!("{prefix}{value:.decimals$}{suffix}");
                let path = self.text(font, &label, size * w, Align::Center, &label);
                fill(pixmap, path, &paint, transform);
            }

            Shape::Rect {
                width,
                height,
                radius,
                stroke,
                grow,
            } => {
                let (rw, rh) = (width * w, height * w);
                let (x, y, rw, rh) = match grow {
                    Grow::Up => (-rw / 2.0, rh / 2.0 - rh * p, rw, rh * p),
                    Grow::Right => (-rw / 2.0, -rh / 2.0, rw * p, rh),
                };

                let path = rounded(x, y, rw, rh, radius * w);
                paint_shape(pixmap, path, &paint, transform, stroke.map(|s| s * w));
            }

            Shape::Circle { radius, stroke } => {
                let path = arc(radius * w, p, stroke.is_none());
                paint_shape(pixmap, path, &paint, transform, stroke.map(|s| s * w));
            }

            Shape::Line { x2, y2, width } => {
                if p <= 0.0 {
                    return Ok(());
                }

                let dx = (x2 - element.x) * self.width * p;
                let dy = (y2 - element.y) * self.height * p;
                let mut line = PathBuilder::new();
                line.move_to(0.0, 0.0);
                line.line_to(dx, dy);
                paint_shape(pixmap, line.finish(), &paint, transform, Some(width * w));
            }
        }

        Ok(())
    }

    /// Contour des lettres, lignes centrées verticalement sur l'origine. `full` est le
    /// texte entier : la mise en page ne bouge pas pendant qu'il s'écrit.
    fn text(
        &self,
        font: &Option<String>,
        text: &str,
        size: f32,
        align: Align,
        full: &str,
    ) -> Option<Path> {
        let data = &self.fonts.iter().find(|(name, _)| name == font)?.1;
        let face = ttf_parser::Face::parse(data, 0).ok()?;
        let scale = size / face.units_per_em() as f32;

        let ascent = face.ascender() as f32 * scale;
        let descent = -face.descender() as f32 * scale;
        let line_height = size * 1.15;

        let full_lines: Vec<&str> = full.split('\n').collect();
        let block = line_height * full_lines.len() as f32;
        let first = -block / 2.0 + (line_height - ascent - descent) / 2.0 + ascent;

        let mut builder = PathBuilder::new();
        let mut remaining = text.chars().count();

        for (index, line) in full_lines.iter().enumerate() {
            let width: f32 = line.chars().map(|c| advance(&face, c) * scale).sum();
            let mut x = match align {
                Align::Left => 0.0,
                Align::Center => -width / 2.0,
                Align::Right => -width,
            };
            let baseline = first + index as f32 * line_height;

            for c in line.chars() {
                if remaining == 0 {
                    break;
                }
                remaining -= 1;

                if let Some(glyph) = face.glyph_index(c) {
                    let mut outline = Outline {
                        builder: &mut builder,
                        x,
                        y: baseline,
                        scale,
                    };
                    face.outline_glyph(glyph, &mut outline);
                }

                x += advance(&face, c) * scale;
            }

            // Le saut de ligne compte pour un caractère.
            remaining = remaining.saturating_sub(1);
        }

        builder.finish()
    }
}

fn advance(face: &ttf_parser::Face, c: char) -> f32 {
    face.glyph_index(c)
        .and_then(|g| face.glyph_hor_advance(g))
        .unwrap_or(0) as f32
}

fn font_data(name: Option<&str>) -> Vec<u8> {
    let bundled = |name: &str| fonts::bundled(name).map(|font| font.data.to_vec());

    match name {
        Some(name) if name != fonts::DEFAULT => bundled(name),
        _ => std::fs::read(SYSTEM_BOLD).ok(),
    }
    .or_else(|| bundled(FALLBACK))
    .unwrap_or_default()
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

fn color(text: &str, opacity: f32) -> Result<Color> {
    let [r, g, b, a] = parse_color(text)?;
    let alpha = (a as f32 * opacity.clamp(0.0, 1.0)).round() as u8;
    Ok(Color::from_rgba8(r, g, b, alpha))
}

fn fill(pixmap: &mut Pixmap, path: Option<Path>, paint: &Paint, transform: Transform) {
    if let Some(path) = path {
        pixmap.fill_path(&path, paint, FillRule::Winding, transform, None);
    }
}

/// Remplie, ou contour seul si `stroke` donne son épaisseur.
fn paint_shape(
    pixmap: &mut Pixmap,
    path: Option<Path>,
    paint: &Paint,
    transform: Transform,
    stroke: Option<f32>,
) {
    let Some(path) = path else { return };

    match stroke {
        Some(width) => {
            let stroke = Stroke {
                width,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, paint, &stroke, transform, None);
        }
        None => pixmap.fill_path(&path, paint, FillRule::Winding, transform, None),
    }
}

/// Rectangle aux coins arrondis.
fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }

    let r = radius.clamp(0.0, w.min(h) / 2.0);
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

/// Cercle, ou part de cercle depuis midi dans le sens des aiguilles d'une montre.
fn arc(radius: f32, progress: f32, pie: bool) -> Option<Path> {
    if radius <= 0.0 || progress <= 0.0 {
        return None;
    }

    if progress >= 1.0 {
        return PathBuilder::from_circle(0.0, 0.0, radius);
    }

    let steps = (progress * 180.0).ceil().max(2.0) as usize;
    let point = |i: usize| {
        let angle = -TAU / 4.0 + TAU * progress * i as f32 / steps as f32;
        (radius * angle.cos(), radius * angle.sin())
    };

    let mut path = PathBuilder::new();
    if pie {
        path.move_to(0.0, 0.0);
        let (x, y) = point(0);
        path.line_to(x, y);
    } else {
        let (x, y) = point(0);
        path.move_to(x, y);
    }

    for i in 1..=steps {
        let (x, y) = point(i);
        path.line_to(x, y);
    }

    if pie {
        path.close();
    }

    path.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    }

    #[test]
    fn draws_backgrounds_shapes_and_text() {
        let scene: Scene = serde_json::from_value(serde_json::json!({
            "duration": 1,
            "background": "#000000",
            "background_to": "#0000ff",
            "elements": [
                { "type": "rect", "x": 0.25, "y": 0.25, "width": 0.2, "height": 0.2, "color": "#ff0000" },
                { "type": "circle", "x": 0.75, "y": 0.25, "radius": 0.1, "color": "#00ff00", "start": 0.5 },
                { "type": "counter", "from": 0, "to": 88, "y": 0.7, "count": 0.01, "font": "Archivo Black" },
            ]
        }))
        .unwrap();

        let mut frames = Vec::new();
        render_frames(&scene, 200, 200, 4, |frame| {
            frames.push(frame.to_vec());
            true
        })
        .unwrap();

        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].len(), 200 * 200 * 4);

        // Le rectangle, puis le cercle qui n'arrive qu'à 0,5 s.
        assert_eq!(pixel(&frames[0], 200, 50, 50), [255, 0, 0, 255]);
        assert_eq!(pixel(&frames[0], 200, 150, 50)[1], 0);
        assert_eq!(pixel(&frames[2], 200, 150, 50), [0, 255, 0, 255]);

        // Le dégradé descend vers le bleu.
        assert!(pixel(&frames[0], 200, 5, 195)[2] > 240);
        assert!(pixel(&frames[0], 200, 5, 5)[2] < 15);

        // Le compteur écrit quelque chose de blanc autour de son centre.
        let white = (40..160)
            .flat_map(|x| (120..160).map(move |y| (x, y)))
            .filter(|(x, y)| pixel(&frames[3], 200, *x, *y)[0] > 200)
            .count();
        assert!(white > 100, "{white}");
    }

    #[test]
    fn rings_and_lines_draw_progressively() {
        let ring = arc(10.0, 0.25, false).unwrap();
        let bounds = ring.bounds();
        assert!(bounds.left() >= -0.01 && bounds.top() <= -9.9);
        assert!(arc(10.0, 0.0, true).is_none());
        assert!(rounded(0.0, 0.0, 0.0, 5.0, 1.0).is_none());
    }
}
