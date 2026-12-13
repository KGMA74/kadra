//! Dessin d'une scène, image par image : mise en page des conteneurs, puis chaque élément à
//! sa place.

use std::num::NonZeroUsize;

use tiny_skia::{PathBuilder, Pixmap, PixmapPaint, Transform};

use super::{
    motion::{ease, Pose},
    pen::{arc, rounded, Ink, Kit, Pen},
    timing::{At, Switch},
    widgets::{self, Moment, CONTENT, SCREEN},
    Align, Element, Grow, Layout, Scene, Screen, Shape,
};
use crate::{Error, Result};

const GAP: f32 = 40.0;

/// Dans un écran de téléphone.
const SCREEN_GAP: f32 = 22.0;

/// Les rangées d'une grille restent groupées même si ses colonnes sont écartées.
const ROW_GAP: f32 = 66.0;

/// Passage d'un écran au suivant.
const SLIDE: f32 = 0.35;

/// Les images se dessinent à plusieurs ; l'encodeur a aussi besoin de place.
const MAX_THREADS: usize = 8;

/// Dessine chaque image (RGBA, alpha non prémultiplié) et la passe à `sink`, dans l'ordre ;
/// `sink` retourne `false` pour arrêter. La scène doit être calée (`settle`).
pub fn render_frames(
    scene: &Scene,
    width: u32,
    height: u32,
    fps: u32,
    mut sink: impl FnMut(&[u8]) -> bool,
) -> Result<()> {
    scene.validate()?;

    let canvas = Canvas::new(scene, width, height)?;
    let frames = (scene.length() * fps as f32).ceil() as usize;
    let threads = std::thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .clamp(1, MAX_THREADS);

    for first in (0..frames).step_by(threads) {
        let canvas = &canvas;
        let batch = std::thread::scope(|scope| {
            let drawing: Vec<_> = (first..(first + threads).min(frames))
                .map(|frame| scope.spawn(move || canvas.frame(frame as f32 / fps as f32)))
                .collect();

            drawing
                .into_iter()
                .map(|thread| {
                    thread
                        .join()
                        .unwrap_or_else(|_| Err(Error::invalid("le dessin d'une image a échoué")))
                })
                .collect::<Result<Vec<_>>>()
        })?;

        if !batch.iter().all(|frame| sink(frame)) {
            break;
        }
    }

    Ok(())
}

/// Images de contrôle côte à côte, en PNG. Un fond sombre remplace la transparence.
pub fn contact_sheet(scene: &Scene, width: u32, height: u32, times: &[f32]) -> Result<Vec<u8>> {
    scene.validate()?;

    const GUTTER: u32 = 6;
    let impossible = || Error::invalid("taille d'image impossible");
    let canvas = Canvas::new(scene, width, height)?;
    let count = times.len().max(1) as u32;
    let mut sheet =
        Pixmap::new(count * (width + GUTTER) - GUTTER, height).ok_or_else(impossible)?;
    sheet.fill(tiny_skia::Color::from_rgba8(38, 42, 54, 255));

    for (index, t) in times.iter().enumerate() {
        let x = index as i32 * (width + GUTTER) as i32;
        sheet.draw_pixmap(
            x,
            0,
            canvas.draw(*t)?.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    sheet
        .encode_png()
        .map_err(|error| Error::invalid(format!("image impossible à écrire : {error}")))
}

struct Canvas<'a> {
    scene: &'a Scene,
    kit: Kit<'a>,
    width: u32,
    height: u32,

    /// Pixels de l'image pour une unité de dessin.
    unit: f32,
    background: Option<Pixmap>,
}

/// Cadre où se place un élément.
#[derive(Clone, Copy)]
struct Area {
    /// Taille de l'image ou de l'écran : `x` et `y` en sont des fractions.
    frame: (f32, f32),
    on_screen: bool,
}

/// Place donnée par le conteneur.
#[derive(Clone, Copy)]
struct Slot {
    x: f32,
    y: f32,

    /// Rangé par une pile ou une grille, et non posé librement.
    packed: bool,
    picked: bool,
}

impl<'a> Canvas<'a> {
    fn new(scene: &'a Scene, width: u32, height: u32) -> Result<Self> {
        let mut fonts = Vec::new();
        collect_fonts(&scene.root, &mut fonts);

        let background = match scene.background.pixels(&scene.theme, width, height)? {
            Some(pixels) => Some(
                tiny_skia::IntSize::from_wh(width, height)
                    .and_then(|size| Pixmap::from_vec(pixels, size))
                    .ok_or_else(|| Error::invalid("taille d'image impossible"))?,
            ),
            None => None,
        };

        Ok(Self {
            scene,
            kit: Kit::new(&scene.theme, fonts.into_iter())?,
            width,
            height,
            unit: width.min(height) as f32 / 1080.0,
            background,
        })
    }

    /// Image prête pour l'encodeur.
    fn frame(&self, t: f32) -> Result<Vec<u8>> {
        let mut data = self.draw(t)?.take();

        if self.background.is_none() {
            for pixel in data.chunks_exact_mut(4) {
                let alpha = u16::from(pixel[3]);
                if alpha != 0 && alpha != 255 {
                    for c in &mut pixel[..3] {
                        *c = ((u16::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
        }

        Ok(data)
    }

    fn draw(&self, t: f32) -> Result<Pixmap> {
        let mut pixmap = match &self.background {
            Some(background) => background.clone(),
            None => Pixmap::new(self.width, self.height)
                .ok_or_else(|| Error::invalid("taille d'image impossible"))?,
        };

        let left = self.scene.length() - t;
        let fade = match self.scene.fade_out {
            fade if fade > 0.0 => (left / fade).clamp(0.0, 1.0),
            _ => 1.0,
        };

        let centre = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        let place = Transform::from_translate(centre.0, centre.1).pre_scale(self.unit, self.unit);
        let area = Area {
            frame: (
                self.width as f32 / self.unit,
                self.height as f32 / self.unit,
            ),
            on_screen: false,
        };
        let slot = Slot {
            x: 0.0,
            y: 0.0,
            packed: false,
            picked: false,
        };

        let mut pen = Pen::new(&mut pixmap, place, &self.kit);
        pen.alpha = fade;
        if fade < 1.0 {
            pen.layer(None, |pen| {
                self.element(pen, &self.scene.root, slot, area, t)
            })?;
        } else {
            self.element(&mut pen, &self.scene.root, slot, area, t)?;
        }

        Ok(pixmap)
    }

    fn element(
        &self,
        pen: &mut Pen,
        element: &Element,
        slot: Slot,
        area: Area,
        t: f32,
    ) -> Result<()> {
        let Some(pose) = element.pose(t) else {
            return Ok(());
        };
        if pose.opacity <= 0.001 || pose.scale <= 0.0 {
            return Ok(());
        }

        let x = slot.x + (pose.x - 0.5) * area.frame.0 + pose.dx;
        let y = slot.y + (pose.y - 0.5) * area.frame.1 + pose.dy;
        let scale = pose.scale * self.fit(element, area);
        let place = Transform::from_translate(x, y)
            .pre_rotate(-pose.rotation)
            .pre_scale(scale, scale);
        let mut pen = pen.at(place, pose.opacity);

        // Une forme simple s'efface sans calque.
        let simple = matches!(
            element.shape,
            Shape::Text { .. }
                | Shape::Counter { .. }
                | Shape::Rect { .. }
                | Shape::Circle { .. }
                | Shape::Line { .. }
        );
        if simple {
            self.simple(&mut pen, element, pose, slot, area);
            Ok(())
        } else if pose.opacity < 0.999 {
            pen.layer(None, |pen| self.composed(pen, element, slot, area, t))
        } else {
            self.composed(&mut pen, element, slot, area, t)
        }
    }

    fn composed(
        &self,
        pen: &mut Pen,
        element: &Element,
        slot: Slot,
        area: Area,
        t: f32,
    ) -> Result<()> {
        if let Shape::Group { children, .. } = &element.shape {
            return self.group(pen, element, children, slot, area, t);
        }

        let moment = Moment {
            t,
            on_screen: area.on_screen,
            picked: slot.picked,
        };
        widgets::draw(pen, element, moment);

        if let Shape::Phone { screens, brand } = &element.shape {
            let brand = brand.as_deref().unwrap_or(self.scene.theme.brand());
            self.screens(pen, screens, brand, t)?;
            widgets::notch(pen);
        }

        Ok(())
    }

    fn group(
        &self,
        pen: &mut Pen,
        element: &Element,
        children: &[Element],
        slot: Slot,
        area: Area,
        t: f32,
    ) -> Result<()> {
        let places = self.places(element, children, area);
        let free = layout(element) == Layout::Free;

        // `y` donné : la première rangée s'y centre. Sinon, c'est tout le bloc.
        let lift = match places.first() {
            Some((_, first)) if !free && !slot.packed && element.y.is_some() => -first,
            _ => 0.0,
        };
        let picked = picked(children, t);

        for (index, (child, (x, y))) in children.iter().zip(&places).enumerate() {
            let slot = Slot {
                x: *x,
                y: y + lift,
                packed: !free,
                picked: picked == Some(index),
            };
            self.element(pen, child, slot, area, t)?;
        }

        Ok(())
    }

    /// Centre de chaque enfant, depuis le centre du groupe.
    fn places(&self, group: &Element, children: &[Element], area: Area) -> Vec<(f32, f32)> {
        let Shape::Group {
            layout,
            gap,
            row_gap,
            cols,
            ..
        } = &group.shape
        else {
            return Vec::new();
        };

        let usual = if area.on_screen { SCREEN_GAP } else { GAP };
        let gap = gap.map_or(usual, |gap| length(gap, area));

        let cols = match layout {
            Layout::Free => return vec![(0.0, 0.0); children.len()],
            Layout::Stack => 1,
            Layout::Grid => cols.unwrap_or(2).clamp(1, 20),
        };
        let row_gap = match layout {
            Layout::Grid => row_gap.map_or(gap.min(ROW_GAP), |gap| length(gap, area)),
            _ => gap,
        };

        let sizes: Vec<(f32, f32)> = children.iter().map(|c| self.size(c, area)).collect();
        let column = sizes.iter().map(|(w, _)| *w).fold(0.0, f32::max);
        let rows: Vec<f32> = sizes
            .chunks(cols)
            .map(|row| row.iter().map(|(_, h)| *h).fold(0.0, f32::max))
            .collect();
        let tall = rows.iter().sum::<f32>() + gaps(rows.len(), row_gap);

        let mut places = Vec::with_capacity(children.len());
        let mut top = -tall / 2.0;
        for (row, height) in sizes.chunks(cols).zip(rows) {
            for index in 0..row.len() {
                let across = index as f32 - (cols - 1) as f32 / 2.0;
                places.push((across * (column + gap), top + height / 2.0));
            }
            top += height + row_gap;
        }

        places
    }

    /// Place que prend un élément dans une pile ou une grille.
    fn size(&self, element: &Element, area: Area) -> (f32, f32) {
        let (w, h) = self.natural(element, area);
        let scale = element.scale.max(0.0) * self.fit(element, area);
        (w * scale, h * scale)
    }

    /// Un écran de téléphone est étroit : ce qui est trop large y est réduit.
    fn fit(&self, element: &Element, area: Area) -> f32 {
        if !area.on_screen {
            return 1.0;
        }
        (CONTENT / self.natural(element, area).0.max(1.0)).min(1.0)
    }

    fn natural(&self, element: &Element, area: Area) -> (f32, f32) {
        if let Some(size) = widgets::size(&self.kit, &element.shape, area.on_screen) {
            return size;
        }

        match &element.shape {
            Shape::Group { children, .. } => {
                let places = self.places(element, children, area);
                children.iter().zip(places).fold(
                    (0.0, 0.0),
                    |(w, h): (f32, f32), (child, (x, y))| {
                        let (cw, ch) = self.size(child, area);
                        let x = x + (child.x.unwrap_or(0.5) - 0.5) * area.frame.0;
                        let y = y + (child.y.unwrap_or(0.5) - 0.5) * area.frame.1;
                        (w.max(2.0 * x.abs() + cw), h.max(2.0 * y.abs() + ch))
                    },
                )
            }
            Shape::Text { text, .. } => self.ink(element, area).block(text),
            Shape::Counter {
                from,
                to,
                decimals,
                prefix,
                suffix,
                ..
            } => {
                let ink = self.ink(element, area);
                let widest = [from, to]
                    .map(|value| ink.width(&counted(*value, *decimals, prefix, suffix)))
                    .into_iter()
                    .fold(0.0, f32::max);
                (widest, ink.line_height())
            }
            Shape::Rect { width, height, .. } => (length(*width, area), length(*height, area)),
            Shape::Circle { radius, .. } => {
                let size = 2.0 * length(*radius, area);
                (size, size)
            }
            Shape::Line {
                width, thickness, ..
            } => (
                length(width.unwrap_or(380.0), area),
                length(thickness.unwrap_or(8.0), area),
            ),
            _ => (0.0, 0.0),
        }
    }

    /// Encre d'un texte ou d'un compteur.
    fn ink(&self, element: &Element, area: Area) -> Ink<'_> {
        let usual = if area.on_screen { "ink" } else { "text" };
        let color = self.kit.color(element.color.as_deref().unwrap_or(usual));
        let (font, size, bold) = match &element.shape {
            Shape::Text {
                font, size, bold, ..
            } => {
                let usual = if area.on_screen { 30.0 } else { 0.08 };
                (font, size.unwrap_or(usual), bold.unwrap_or(true))
            }
            Shape::Counter { font, size, .. } => (font, *size, true),
            _ => (&None, 0.0, true),
        };

        let size = length(size, area);
        match font {
            Some(font) => self.kit.ink(font, size, color),
            None if bold => self.kit.bold(size, color),
            None => self.kit.medium(size, color),
        }
    }

    fn simple(&self, pen: &mut Pen, element: &Element, pose: Pose, slot: Slot, area: Area) {
        let usual = if area.on_screen { "ink" } else { "text" };
        let color = self.kit.color(element.color.as_deref().unwrap_or(usual));
        let p = pose.progress.clamp(0.0, 1.0);

        match &element.shape {
            Shape::Text { text, align, .. } => {
                let ink = self.ink(element, area);
                let align = align.unwrap_or_default();

                // Rangé dans une pile, le bloc est centré et ses lignes s'alignent dedans.
                let room = if area.on_screen {
                    CONTENT / self.fit(element, area)
                } else {
                    ink.block(text).0
                };
                let x = match align {
                    _ if !slot.packed => 0.0,
                    Align::Left => -room / 2.0,
                    Align::Center => 0.0,
                    Align::Right => room / 2.0,
                };
                let letters = (p * text.chars().count() as f32).round() as usize;
                pen.moved(x, 0.0).text(text, ink, align, Some(letters));
            }

            Shape::Counter {
                from,
                to,
                decimals,
                prefix,
                suffix,
                ..
            } => {
                let value = from + (to - from) * f64::from(p);
                let text = counted(value, *decimals, prefix, suffix);
                pen.text(&text, self.ink(element, area), Align::Center, None);
            }

            Shape::Rect {
                width,
                height,
                radius,
                stroke,
                grow,
            } => {
                let (w, h) = (length(*width, area), length(*height, area));
                let (x, y, w, h) = match grow {
                    Grow::Up => (-w / 2.0, h / 2.0 - h * p, w, h * p),
                    Grow::Right => (-w / 2.0, -h / 2.0, w * p, h),
                };
                let path = rounded(x, y, w, h, length(*radius, area));
                match stroke {
                    Some(stroke) => pen.stroke(path, color, length(*stroke, area)),
                    None => pen.fill(path, color),
                }
            }

            Shape::Circle { radius, stroke } => {
                let path = arc(length(*radius, area), p, stroke.is_none());
                match stroke {
                    Some(stroke) => pen.stroke(path, color, length(*stroke, area)),
                    None => pen.fill(path, color),
                }
            }

            Shape::Line {
                x2,
                y2,
                width,
                thickness,
            } if p > 0.0 => {
                if x2.is_none() && y2.is_none() {
                    let wide = length(width.unwrap_or(380.0), area) * p;
                    let tall = length(thickness.unwrap_or(8.0), area);
                    let path = rounded(-wide / 2.0, -tall / 2.0, wide, tall, tall / 2.0);
                    pen.fill(path, color);
                    return;
                }

                let (x, y) = (element.x.unwrap_or(0.5), element.y.unwrap_or(0.5));
                let mut path = PathBuilder::new();
                path.move_to(0.0, 0.0);
                path.line_to(
                    (x2.unwrap_or(x) - x) * area.frame.0 * p,
                    (y2.unwrap_or(y) - y) * area.frame.1 * p,
                );
                let thick = width.or(*thickness).unwrap_or(0.01);
                pen.stroke(path.finish(), color, length(thick, area));
            }

            _ => {}
        }
    }

    /// Écrans d'un téléphone centré sur l'origine. Le suivant pousse celui d'avant.
    fn screens(&self, pen: &mut Pen, screens: &[Screen], brand: &str, t: f32) -> Result<()> {
        let from = |screen: &Screen| screen.from.as_ref().map_or(0.0, At::seconds);
        let Some(current) = screens
            .iter()
            .rposition(|screen| from(screen) <= t)
            .or(if screens.is_empty() { None } else { Some(0) })
        else {
            return Ok(());
        };

        let shown = ease((t - from(&screens[current])) / SLIDE);
        if current == 0 || shown >= 1.0 {
            return self.screen(pen, &screens[current], brand, t);
        }

        let surface = self.kit.color("surface");
        pen.layer(widgets::screen_outline(), |pen| {
            let away = -0.3 * shown * SCREEN.0;
            self.screen(&mut pen.moved(away, 0.0), &screens[current - 1], brand, t)?;

            let mut pen = pen.moved((1.0 - shown) * SCREEN.0, 0.0);
            let page = rounded(-SCREEN.0 / 2.0, -SCREEN.1 / 2.0, SCREEN.0, SCREEN.1, 0.0);
            pen.fill(page, surface);
            self.screen(&mut pen, &screens[current], brand, t)
        })
    }

    /// Le contenu s'empile sous le titre ; les boutons vont en bas.
    fn screen(&self, pen: &mut Pen, screen: &Screen, brand: &str, t: f32) -> Result<()> {
        const BOTTOM: f32 = 80.0;

        let mut pen = pen.moved(-SCREEN.0 / 2.0, -SCREEN.1 / 2.0);
        let top = widgets::header(&mut pen, screen.title.as_deref(), brand);
        let area = Area {
            frame: SCREEN,
            on_screen: true,
        };
        let picked = picked(&screen.content, t);

        let is_button = |element: &Element| matches!(element.shape, Shape::Button { .. });
        let tall = |button: bool| {
            let heights: Vec<f32> = screen
                .content
                .iter()
                .filter(|element| is_button(element) == button)
                .map(|element| self.size(element, area).1)
                .collect();
            heights.iter().sum::<f32>() + gaps(heights.len(), SCREEN_GAP)
        };

        // Trop de contenu : il rapetisse pour tenir.
        let buttons = tall(true);
        let floor = if buttons > 0.0 {
            SCREEN.1 - BOTTOM - buttons
        } else {
            SCREEN.1 - BOTTOM / 2.0
        };
        let room = floor - SCREEN_GAP - top;
        let scale = (room / tall(false).max(1.0)).min(1.0);

        let mut next = 0.0;
        let mut next_button = floor;
        for (index, element) in screen.content.iter().enumerate() {
            let height = self.size(element, area).1;
            let button = is_button(element);
            let y = if button { &mut next_button } else { &mut next };
            let slot = Slot {
                x: 0.0,
                y: *y + height / 2.0,
                packed: true,
                picked: picked == Some(index),
            };
            *y += height + SCREEN_GAP;

            let place = if button {
                Transform::from_translate(SCREEN.0 / 2.0, 0.0)
            } else {
                Transform::from_translate(SCREEN.0 / 2.0, top).pre_scale(scale, scale)
            };
            self.element(&mut pen.at(place, 1.0), element, slot, area, t)?;
        }

        Ok(())
    }
}

/// Une valeur de 2 ou moins est une fraction de la largeur ; au-delà, des pixels.
fn length(value: f32, area: Area) -> f32 {
    if value.abs() <= 2.0 {
        value * area.frame.0
    } else {
        value
    }
}

fn gaps(count: usize, gap: f32) -> f32 {
    count.saturating_sub(1) as f32 * gap
}

fn layout(group: &Element) -> Layout {
    match &group.shape {
        Shape::Group { layout, .. } => *layout,
        _ => Layout::Free,
    }
}

fn counted(value: f64, decimals: u8, prefix: &str, suffix: &str) -> String {
    format!("{prefix}{value:.0$}{suffix}", usize::from(decimals))
}

/// Option choisie en dernier : les autres sont décochées.
fn picked(children: &[Element], t: f32) -> Option<usize> {
    let mut last: Option<(usize, f32)> = None;
    for (index, child) in children.iter().enumerate() {
        let Shape::Option { selected, .. } = &child.shape else {
            continue;
        };
        if !selected.is_on(t) {
            continue;
        }

        let since = match selected {
            Switch::From(at) => at.seconds(),
            Switch::Flag(_) => f32::NEG_INFINITY,
        };
        if last.is_none_or(|(_, before)| since >= before) {
            last = Some((index, since));
        }
    }

    last.map(|(index, _)| index)
}

fn collect_fonts<'a>(element: &'a Element, fonts: &mut Vec<&'a str>) {
    if let Shape::Text { font, .. } | Shape::Counter { font, .. } = &element.shape {
        fonts.extend(font.as_deref());
    }
    for child in element.children() {
        collect_fonts(child, fonts);
    }
}
