//! Dessin d'une scène, image par image : mise en page des conteneurs, puis chaque élément à
//! sa place.

use std::{
    collections::HashMap,
    num::NonZeroUsize,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
};

use tiny_skia::{Path, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

use super::{
    motion::{ease, Pose, Side},
    pen::{arc, rounded, Ink, Kit, Pen},
    solid::{self, gpu::Gpu, mesh::Mesh},
    space::{CastShadow, Space, Standing, Texture, Transform3d},
    timing::{At, Switch},
    widgets::{self, Moment, CONTENT, SCREEN},
    Align, Element, Fit, Grow, Layout, Photo, Scene, Screen, Shape,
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

/// Un groupe mis en perspective garde de la place pour ce qui bouge autour de lui.
const GROUP_MARGIN: f32 = 120.0;

/// Temps de pose de part et d'autre d'une image, et angle à partir duquel ce qui tourne
/// pendant ce temps paraît flou.
const SHUTTER: f32 = 1.0 / 180.0;
const FAST: f32 = 2.5;

/// Obturateur à 180° : ouvert la moitié du temps d'une image.
const SHUTTER_ANGLE: f32 = 0.5;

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

    let mut canvas = Canvas::new(scene, width, height)?;
    if scene.motion_blur && fps > 0 {
        canvas.shutter = SHUTTER_ANGLE / fps as f32;
    }
    let frames = (scene.length() * fps as f32).ceil() as usize;
    let threads = std::thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .clamp(1, MAX_THREADS);

    let queue = Queue::new(frames, threads * 2);
    let drawn = std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                // Même si le dessin s'interrompt, personne ne doit attendre pour rien.
                let _closing = Closing(&queue);
                while let Some(index) = queue.next() {
                    let frame = canvas.frame(index as f32 / fps as f32);
                    queue.put(index, frame);
                }
            });
        }

        let _closing = Closing(&queue);
        (0..frames).try_for_each(|index| match queue.take(index) {
            Some(Ok(frame)) if sink(&frame) => Ok(()),
            Some(Ok(_)) => Err(None),
            Some(Err(error)) => Err(Some(error)),
            None => Err(Some(Error::invalid("le dessin d'une image a échoué"))),
        })
    });

    match drawn {
        Ok(()) | Err(None) => Ok(()),
        Err(Some(error)) => Err(error),
    }
}

/// Images dessinées dans le désordre, rendues dans l'ordre. Les cœurs d'un processeur ne vont
/// pas tous à la même vitesse : chacun prend l'image suivante dès qu'il est libre.
struct Queue {
    state: Mutex<Progress>,
    moved: Condvar,
    frames: usize,

    /// Avance permise sur l'encodeur : chaque image pèse plusieurs mégaoctets.
    ahead: usize,
}

#[derive(Default)]
struct Progress {
    next: usize,
    taken: usize,
    ready: HashMap<usize, Result<Vec<u8>>>,
    closed: bool,
}

impl Queue {
    fn new(frames: usize, ahead: usize) -> Self {
        Self {
            state: Mutex::default(),
            moved: Condvar::new(),
            frames,
            ahead,
        }
    }

    /// Prochaine image à dessiner, quand l'encodeur a assez avancé.
    fn next(&self) -> Option<usize> {
        let state = lock(&self.state);
        let wait =
            |p: &mut Progress| !p.closed && p.next < self.frames && p.next >= p.taken + self.ahead;
        let mut state = self
            .moved
            .wait_while(state, wait)
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed || state.next >= self.frames {
            return None;
        }

        state.next += 1;
        Some(state.next - 1)
    }

    fn put(&self, index: usize, frame: Result<Vec<u8>>) {
        lock(&self.state).ready.insert(index, frame);
        self.moved.notify_all();
    }

    /// Attend une image ; rien si le dessin s'est arrêté avant.
    fn take(&self, index: usize) -> Option<Result<Vec<u8>>> {
        let state = lock(&self.state);
        let wait = |p: &mut Progress| !p.closed && !p.ready.contains_key(&index);
        let mut state = self
            .moved
            .wait_while(state, wait)
            .unwrap_or_else(PoisonError::into_inner);
        state.taken = index + 1;
        let frame = state.ready.remove(&index);
        self.moved.notify_all();
        frame
    }
}

/// Arrête la file si un fil s'interrompt avant la fin.
struct Closing<'a>(&'a Queue);

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.0.state);
        // Un fil qui finit normalement laisse les autres terminer.
        if state.next < self.0.frames || std::thread::panicking() {
            state.closed = true;
        }
        drop(state);
        self.0.moved.notify_all();
    }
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

pub(super) struct Canvas<'a> {
    pub scene: &'a Scene,
    pub kit: Kit<'a>,
    pub width: u32,
    pub height: u32,

    /// Pixels de l'image pour une unité de dessin.
    pub unit: f32,
    background: Option<Pixmap>,

    /// Temps d'ouverture de l'obturateur, en secondes ; 0 : pas de flou de mouvement.
    pub shutter: f32,

    /// Éléments mis en perspective déjà dessinés à plat, et leurs ombres, par adresse dans
    /// la scène.
    textures: Mutex<HashMap<usize, Arc<Texture>>>,
    shadows: Mutex<HashMap<usize, Arc<Texture>>>,

    /// Demandée seulement si la scène a des objets en volume.
    gpu: OnceLock<Arc<Gpu>>,
    shapes: Mutex<HashMap<usize, Arc<solid::gpu::Shape>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Forme d'un seul tenant : elle s'efface sans calque.
fn is_simple(element: &Element) -> bool {
    matches!(
        element.shape,
        Shape::Text { .. }
            | Shape::Counter { .. }
            | Shape::Rect { .. }
            | Shape::Circle { .. }
            | Shape::Image { .. }
            | Shape::Line { .. }
    )
}

/// Cadre où se place un élément.
#[derive(Clone, Copy)]
pub(super) struct Area {
    /// Taille de l'image ou de l'écran : `x` et `y` en sont des fractions.
    pub frame: (f32, f32),
    pub(super) on_screen: bool,
}

/// Place donnée par le conteneur.
#[derive(Clone, Copy)]
struct Slot {
    x: f32,
    y: f32,

    /// Rangé par une pile ou une grille, et non posé librement.
    packed: bool,
    picked: bool,
    /// Mis en perspective : l'ombre est dessinée à part.
    lifted: bool,
}

/// Toute la scène, en secondes.
const ALWAYS: (f32, f32) = (0.0, f32::INFINITY);

/// Quand un élément est à l'écran, dans la présence de son parent.
fn window(e: &Element, parent: (f32, f32)) -> (f32, f32) {
    let from = e.at.as_ref().map_or(0.0, At::seconds) + e.delay;
    let to = e.until.as_ref().map_or(f32::INFINITY, At::seconds);
    (from.max(parent.0), to.min(parent.1))
}

/// Dimensions au repos, avant la transformation commune du groupe.
pub(crate) fn occlusions(scene: &Scene, width: u32, height: u32) -> Vec<String> {
    hidden_shares(scene, width, height)
        .into_iter()
        .filter(|h| h.longest(HIDDEN_SHARE) >= HIDDEN_FOR)
        .map(|h| h.text)
        .collect()
}

/// Part d'un texte de plaque qui doit rester cachée, et combien de temps, pour qu'on le
/// signale. Un objet qui passe devant est un mouvement ; un texte coupé qui dure est un
/// défaut. Calibrées sur vps-k3s-wireguard (VALIDATION, lot 5).
const HIDDEN_SHARE: f32 = 0.04;
const HIDDEN_FOR: f32 = 1.5;

pub(crate) fn hidden_shares(scene: &Scene, width: u32, height: u32) -> Vec<solid::Hidden> {
    let mut shares = Vec::new();
    if let Ok(c) = Canvas::prepare(scene, width, height, false) {
        let area = Area {
            frame: (width as f32 / c.unit, height as f32 / c.unit),
            on_screen: false,
        };
        c.inspect_stage(&scene.root, area, &mut shares);
    }
    shares
}

pub(crate) fn overflows(scene: &Scene, width: u32, height: u32) -> Vec<String> {
    let mut issues = Vec::new();
    if let Ok(canvas) = Canvas::prepare(scene, width, height, false) {
        let area = Area {
            frame: (width as f32 / canvas.unit, height as f32 / canvas.unit),
            on_screen: false,
        };
        canvas.inspect(&scene.root, area, 0.0, &mut issues);
    }
    issues
}

pub(crate) struct TextBox {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub(crate) fn text_boxes(scene: &Scene, width: u32, height: u32) -> Vec<TextBox> {
    let mut out = Vec::new();
    if let Ok(c) = Canvas::prepare(scene, width, height, false) {
        let area = Area {
            frame: (width as f32 / c.unit, height as f32 / c.unit),
            on_screen: false,
        };
        c.collect_boxes(&scene.root, area, Transform::identity(), false, &mut out);
    }
    out
}

impl<'a> Canvas<'a> {
    fn collect_boxes(
        &self,
        e: &Element,
        area: Area,
        parent: Transform,
        packed: bool,
        out: &mut Vec<TextBox>,
    ) {
        let (w, h) = area.frame;
        let t = parent
            .pre_translate(
                (e.x.unwrap_or(0.5) - 0.5) * w,
                (e.y.unwrap_or(0.5) - 0.5) * h,
            )
            .pre_rotate(-e.rotation)
            .pre_scale(e.scale, e.scale);
        match &e.shape {
            Shape::Group { children, .. } => {
                let places = self.group_places(e, children, area, packed);
                for (child, (x, y)) in children.iter().zip(places) {
                    self.collect_boxes(
                        child,
                        area,
                        t.pre_translate(x, y),
                        layout(e) != Layout::Free,
                        out,
                    );
                }
            }
            Shape::Text { text, align, .. } => {
                let (tw, th) = self.natural(e, area);
                let left = match (packed, align) {
                    (false, Some(Align::Left)) => 0.0,
                    (false, Some(Align::Right)) => -tw,
                    _ => -tw / 2.0,
                };
                if let Some(r) =
                    tiny_skia::Rect::from_xywh(left, -th / 2.0, tw, th).and_then(|r| r.transform(t))
                {
                    out.push(TextBox {
                        text: text.replace('\n', " "),
                        x: f64::from(0.5 + (r.left() + r.right()) / (2.0 * w)),
                        y: f64::from(0.5 + (r.top() + r.bottom()) / (2.0 * h)),
                        width: f64::from(r.width() / w),
                        height: f64::from(r.height() / h),
                    });
                }
            }
            _ => {}
        }
    }

    fn group_places(
        &self,
        e: &Element,
        children: &[Element],
        area: Area,
        packed: bool,
    ) -> Vec<(f32, f32)> {
        let mut places = self.places(e, children, area);
        if !packed && e.y.is_some() && layout(e) != Layout::Free && !places.is_empty() {
            let first = places[0].1;
            for (_, y) in &mut places {
                *y -= first;
            }
        }
        places
    }

    fn inspect(&self, parent: &Element, area: Area, inset: f32, issues: &mut Vec<String>) {
        if let Shape::Card { size, .. } = &parent.shape {
            let width = self.natural(parent, area).0;
            let base = if matches!(size, super::CardSize::Auto) {
                780.
            } else {
                width
            };
            if widgets::card_width(&self.kit, &parent.shape) * base / 780. > width + 0.01 {
                issues.push(format!("Card text needs more space at width {width:.1}."));
            }
        }
        let board = matches!(parent.shape, Shape::Board { .. });
        let area = if board {
            Area {
                frame: self.natural(parent, area),
                on_screen: false,
            }
        } else {
            area
        };
        // Surfaces sur lesquelles un texte peut être posé : centre, taille, présence.
        let mut plates = Vec::new();
        if board {
            let (w, h) = area.frame;
            plates.push((0.0, 0.0, (w - 2.0 * inset, h - 2.0 * inset), ALWAYS));
        }
        let free = matches!(
            parent.shape,
            Shape::Group {
                layout: Layout::Free,
                ..
            }
        );
        for child in parent.children() {
            let margin = match &parent.shape {
                Shape::Solid {
                    body,
                    thickness,
                    front,
                    ..
                } if matches!(child.shape, Shape::Board { .. }) => self
                    .plate(*body, self.natural(parent, area), *thickness, front)
                    .inset(),
                _ => 0.0,
            };
            self.inspect(child, area, margin, issues);
            if (!free && !board) || child.rotation != 0.0 || child.transform3d.is_some() {
                continue;
            }
            let x = (child.x.unwrap_or(0.5) - 0.5) * area.frame.0;
            let y = (child.y.unwrap_or(0.5) - 0.5) * area.frame.1;
            let shown = window(child, ALWAYS);
            match &child.shape {
                Shape::Rect { .. }
                | Shape::Card { .. }
                | Shape::CardBack { .. }
                | Shape::Solid {
                    body: super::Body::Plane,
                    ..
                } => {
                    plates.push((x, y, self.size(child, area), shown));
                }

                // Un fond plein rangé dans un groupe libre voisin, comme une fenêtre de
                // terminal : un texte posé dessus doit y tenir aussi.
                Shape::Group {
                    layout: Layout::Free,
                    children,
                    ..
                } if child.scale == 1.0 => {
                    for inner in children {
                        let filled = matches!(inner.shape, Shape::Rect { stroke: None, .. });
                        if !filled || inner.rotation != 0.0 || inner.transform3d.is_some() {
                            continue;
                        }
                        let ix = x + (inner.x.unwrap_or(0.5) - 0.5) * area.frame.0;
                        let iy = y + (inner.y.unwrap_or(0.5) - 0.5) * area.frame.1;
                        plates.push((ix, iy, self.size(inner, area), window(inner, shown)));
                    }
                }

                Shape::Text { text, align, .. } => {
                    let Some(&(cx, cy, (w, h), _)) =
                        plates.iter().rev().find(|(cx, cy, (w, h), (from, to))| {
                            (x - cx).abs() <= w / 2.0
                                && (y - cy).abs() <= h / 2.0
                                && *from < shown.1
                                && shown.0 < *to
                        })
                    else {
                        continue;
                    };
                    let available = match align.unwrap_or_default() {
                        Align::Left => cx + w / 2.0 - x,
                        Align::Right => x - cx + w / 2.0,
                        Align::Center => w - 2.0 * (x - cx).abs(),
                    };
                    // Les accents et les jambages dépassent parfois la hauteur des capitales.
                    if board {
                        if let Some(path) = self.ink(child, area).outline(text) {
                            let b = path.bounds();
                            let top = y - cy + b.top() * child.scale;
                            let bottom = y - cy + b.bottom() * child.scale;
                            if top < -h / 2.0 || bottom > h / 2.0 {
                                issues.push(format!(
                                    "Text {text:?} extends vertically from {top:.1} to {bottom:.1} \
                                     on a face of height {h:.1} centered at zero."
                                ));
                                continue;
                            }
                        }
                    }
                    let measured = self.size(child, area).0;
                    if measured > available + 0.5 {
                        issues.push(format!(
                            "Text {text:?} needs {measured:.1} px but only {available:.1} px fit."
                        ));
                    }
                }
                _ => {}
            }
        }
    }

    fn new(scene: &'a Scene, width: u32, height: u32) -> Result<Self> {
        Self::prepare(scene, width, height, true)
    }

    fn prepare(scene: &'a Scene, width: u32, height: u32, render: bool) -> Result<Self> {
        let wanted = scene.wanted();
        let missing = wanted
            .pictures
            .iter()
            .find(|name| !scene.files.pictures.contains_key(*name))
            .or(wanted
                .drawings
                .iter()
                .find(|name| !scene.files.drawings.contains_key(*name)));
        if let Some(name) = missing.filter(|_| render) {
            return Err(Error::invalid(format!(
                "fichier introuvable dans le projet : {name}"
            )));
        }

        let mut fonts = Vec::new();
        collect_fonts(&scene.root, &mut fonts);

        let background = if !render {
            None
        } else {
            match scene.background.pixels(&scene.theme, width, height)? {
                Some(pixels) => Some(
                    tiny_skia::IntSize::from_wh(width, height)
                        .and_then(|size| Pixmap::from_vec(pixels, size))
                        .ok_or_else(|| Error::invalid("taille d'image impossible"))?,
                ),
                None => None,
            }
        };

        Ok(Self {
            scene,
            kit: Kit::new(&scene.theme, &scene.files, fonts.into_iter())?,
            width,
            height,
            unit: width.min(height) as f32 / 1080.0,
            background,
            shutter: 0.0,
            textures: Mutex::default(),
            shadows: Mutex::default(),
            gpu: OnceLock::new(),
            shapes: Mutex::default(),
        })
    }

    pub(super) fn gpu(&self) -> Result<&Arc<Gpu>> {
        if let Some(gpu) = self.gpu.get() {
            return Ok(gpu);
        }
        let gpu = Gpu::shared()?;
        Ok(self.gpu.get_or_init(|| gpu))
    }

    /// Dessin SVG lu dans le projet.
    pub(super) fn drawing(&self, name: &str) -> Result<&str> {
        let drawing = self.scene.files.drawings.get(name);
        drawing
            .map(AsRef::as_ref)
            .ok_or_else(|| Error::invalid(format!("fichier introuvable dans le projet : {name}")))
    }

    /// Forme en volume d'un élément, calculée une fois par scène.
    pub(super) fn shape(
        &self,
        key: usize,
        make: impl FnOnce() -> Result<Mesh>,
    ) -> Result<Arc<solid::gpu::Shape>> {
        let gpu = self.gpu()?;
        let mut shapes = lock(&self.shapes);
        if let Some(shape) = shapes.get(&key) {
            return Ok(shape.clone());
        }

        let shape = Arc::new(gpu.shape(make()?));
        shapes.insert(key, shape.clone());
        Ok(shape)
    }

    /// Image prête pour l'encodeur.
    fn frame(&self, t: f32) -> Result<Vec<u8>> {
        let mut data = self.exposed(t)?.take();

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

    pub(super) fn draw(&self, t: f32) -> Result<Pixmap> {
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
            lifted: false,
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

        if let Some((side, part)) = pose.wipe.filter(|(_, part)| *part > 0.0) {
            if part >= 1.0 {
                return Ok(());
            }
            let window = self.wiped(element, slot, area, (side, part));
            let pose = Pose { wipe: None, ..pose };
            return pen.layer(window, |pen| self.posed(pen, element, pose, slot, area, t));
        }

        self.posed(&mut pen, element, pose, slot, area, t)
    }

    /// Ce qui reste visible d'un élément qu'un bord balaie : `part` de sa largeur ou de sa
    /// hauteur est effacée, depuis le côté `side`. En repères de l'élément.
    fn wiped(
        &self,
        element: &Element,
        slot: Slot,
        area: Area,
        (side, part): (Side, f32),
    ) -> Option<Path> {
        // Une marge pour l'ombre, le contour et ce qui dépasse un peu.
        const MARGIN: f32 = 40.0;
        let (width, height) = self.natural(element, area);
        let (width, height) = (width + 2.0 * MARGIN, height + 2.0 * MARGIN);

        // Un texte posé librement part de son bord, et non de son centre.
        let aside = match &element.shape {
            Shape::Text {
                align: Some(align), ..
            } if !slot.packed => match align {
                Align::Left => width / 2.0 - MARGIN,
                Align::Center => 0.0,
                Align::Right => MARGIN - width / 2.0,
            },
            _ => 0.0,
        };

        let (left, top) = (aside - width / 2.0, -height / 2.0);
        let rect = match side {
            Side::Left => Rect::from_xywh(left + part * width, top, width * (1.0 - part), height),
            Side::Right => Rect::from_xywh(left, top, width * (1.0 - part), height),
            Side::Up => Rect::from_xywh(left, top + part * height, width, height * (1.0 - part)),
            Side::Down => Rect::from_xywh(left, top, width, height * (1.0 - part)),
        }?;
        Some(PathBuilder::from_rect(rect))
    }

    /// Dessine l'élément ; `pen` est déjà à sa place.
    fn posed(
        &self,
        pen: &mut Pen,
        element: &Element,
        pose: Pose,
        slot: Slot,
        area: Area,
        t: f32,
    ) -> Result<()> {
        let mut pen = pen.at(Transform::identity(), 1.0);

        if matches!(element.shape, Shape::Scene3d { .. }) {
            return self.stage(&mut pen, element, area, t);
        }
        if let (true, Some(space)) = (element.is_solid(), pose.space) {
            return self.solid(&mut pen, element, (pose, space), area, t);
        }
        if let Some(space) = pose.space {
            return self.stand(&mut pen, element, (pose, space), slot, area, t);
        }

        if is_simple(element) {
            self.simple(&mut pen, element, pose, slot, area);
            Ok(())
        } else if pose.opacity < 0.999 {
            pen.layer(None, |pen| self.composed(pen, element, slot, area, t))
        } else {
            self.composed(&mut pen, element, slot, area, t)
        }
    }

    /// Dessine l'élément à part, puis le pose incliné avec son ombre. `pen` est à sa place.
    fn stand(
        &self,
        pen: &mut Pen,
        element: &Element,
        (pose, space): (Pose, Space),
        slot: Slot,
        area: Area,
        t: f32,
    ) -> Result<()> {
        let usual = Transform3d::default();
        let look = element.transform3d.as_ref().unwrap_or(&usual);
        let size = self.natural(element, area);

        // Un texte posé librement s'aligne sur son bord, et non sur son centre.
        let aside = match &element.shape {
            Shape::Text {
                align: Some(align), ..
            } if !slot.packed => match align {
                Align::Left => size.0 / 2.0,
                Align::Center => 0.0,
                Align::Right => -size.0 / 2.0,
            },
            _ => 0.0,
        };
        let mut pen = pen.moved(aside, 0.0);

        // Pendant un mouvement vif, la moyenne de quelques instants : il paraît flou.
        let at = |t: f32| element.pose(t).and_then(|pose| pose.space);
        let before = at(t - SHUTTER).unwrap_or(space);
        let after = at(t + SHUTTER).unwrap_or(space);
        let swing = before.distance(&after);
        let count = if swing > FAST {
            (swing / FAST * 2.0).ceil().clamp(3.0, 9.0) as usize
        } else {
            1
        };
        let moments = (0..count).map(|i| match count {
            1 => space,
            _ => before.towards(&after, (i as f32 + 0.5) / count as f32),
        });
        let zoom = (pen.place.sx.hypot(pen.place.ky)).max(0.01);
        let is_card = matches!(element.shape, Shape::Card { .. });
        let mut faces = Vec::new();
        for space in moments {
            let turned = space.is_turned();
            let texture = if turned {
                let Some(back) = look.back.as_deref() else {
                    continue;
                };
                self.texture(back, 1.0, zoom, Some(size), area, t)?
            } else {
                self.texture(element, pose.progress, zoom, None, area, t)?
            };

            faces.push(Standing {
                texture,
                space,
                look,
                mirrored: turned,
                shine: look.shine.unwrap_or(is_card),
            });
        }

        let raised = matches!(
            element.shape,
            Shape::Card { .. } | Shape::CardBack { .. } | Shape::Phone { .. }
        ) || (matches!(element.shape, Shape::Button { .. }) && !area.on_screen);
        let shadow = look
            .shadow
            .or_else(|| raised.then(CastShadow::default))
            .filter(|shadow| shadow.opacity > 0.0);

        if let (Some(shadow), Some(face)) = (shadow, faces.get(faces.len() / 2)) {
            if let Some(texture) = self.shadow(element, &face.texture, shadow.blur) {
                let cast = Standing {
                    texture,
                    shine: false,
                    ..*face
                };
                pen.cast(&cast, shadow);
            }
        }
        pen.stand(&faces);
        Ok(())
    }

    /// Élément dessiné à plat. `within` : le dos d'une carte prend la taille de l'avant.
    pub(super) fn texture(
        &self,
        element: &Element,
        progress: f32,
        zoom: f32,
        within: Option<(f32, f32)>,
        area: Area,
        t: f32,
    ) -> Result<Arc<Texture>> {
        // Ce qui ne change jamais n'est dessiné qu'une fois, à la taille qu'il aura.
        let fixed = match &element.shape {
            Shape::Card { .. }
            | Shape::CardBack { .. }
            | Shape::CoinFace { .. }
            | Shape::Image { .. }
            | Shape::Chip { .. }
            | Shape::Badge { .. }
            | Shape::Stamp { .. }
            | Shape::Panel { .. }
            | Shape::Success { .. } => true,
            Shape::Text { .. } => progress >= 1.0,
            _ => false,
        };
        let zoom = if fixed {
            self.unit * element.scale.max(0.05)
        } else {
            zoom
        };
        let key = std::ptr::from_ref(element) as usize;
        if let Some(texture) = lock(&self.textures).get(&key).filter(|_| fixed) {
            return Ok(texture.clone());
        }

        let size = self.natural(element, area);
        let margin = match element.shape {
            Shape::Group { .. } => GROUP_MARGIN,
            _ => 12.0,
        };
        let fit = match (&element.shape, within) {
            (Shape::CardBack { .. }, Some((w, h))) => (w / size.0).min(h / size.1),
            _ => 1.0,
        };

        let mut pose = element.pose(t).unwrap_or(Pose::still());
        pose.progress = progress;
        let slot = Slot {
            x: 0.0,
            y: 0.0,
            packed: true,
            picked: false,
            lifted: true,
        };
        let sides = (size.0 * fit, size.1 * fit);
        let texture = Texture::draw(&self.kit, sides, margin, zoom, |pen| {
            let mut pen = pen.at(Transform::from_scale(fit, fit), 1.0);
            if is_simple(element) {
                self.simple(&mut pen, element, pose, slot, area);
                Ok(())
            } else {
                self.composed(&mut pen, element, slot, area, t)
            }
        })?;

        let texture = Arc::new(texture);
        if fixed {
            lock(&self.textures).insert(key, texture.clone());
        }
        Ok(texture)
    }

    /// Silhouette floue d'un élément, gardée tant que son contour ne change pas.
    fn shadow(&self, element: &Element, texture: &Texture, blur: f32) -> Option<Arc<Texture>> {
        let moving = matches!(
            element.shape,
            Shape::Group { .. } | Shape::Text { .. } | Shape::Counter { .. } | Shape::Rect { .. }
        );
        let key = std::ptr::from_ref(element) as usize;
        if !moving {
            if let Some(shadow) = lock(&self.shadows).get(&key) {
                return Some(shadow.clone());
            }
        }

        let shadow = Arc::new(texture.shadow(blur.clamp(0.0, 200.0))?);
        if !moving {
            lock(&self.shadows).insert(key, shadow.clone());
        }
        Some(shadow)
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

        if let Shape::Board {
            radius, children, ..
        } = &element.shape
        {
            return self.board(pen, element, (*radius, children), area, t);
        }

        let moment = Moment {
            t,
            on_screen: area.on_screen,
            picked: slot.picked,
            lifted: slot.lifted,
        };
        widgets::draw(pen, element, moment);

        if let Shape::Phone { screens, brand } = &element.shape {
            let brand = brand.as_deref().unwrap_or(self.scene.theme.brand());
            self.screens(pen, screens, brand, t)?;
            widgets::notch(pen);
        }

        Ok(())
    }

    /// Face d'une plaque : sa couleur, et ce qui est posé dessus.
    fn board(
        &self,
        pen: &mut Pen,
        element: &Element,
        (radius, children): (f32, &[Element]),
        area: Area,
        t: f32,
    ) -> Result<()> {
        let frame = self.natural(element, area);
        let color = element.color.as_deref().unwrap_or("on_accent");
        pen.fill(
            super::pen::plate(frame.0, frame.1, radius),
            self.kit.color(color),
        );

        let area = Area {
            frame,
            on_screen: false,
        };
        let slot = Slot {
            x: 0.0,
            y: 0.0,
            packed: false,
            picked: false,
            lifted: false,
        };
        children
            .iter()
            .try_for_each(|child| self.element(pen, child, slot, area, t))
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
        let places = self.group_places(element, children, area, slot.packed);
        let free = layout(element) == Layout::Free;
        let picked = picked(children, t);

        for (index, (child, (x, y))) in children.iter().zip(&places).enumerate() {
            let slot = Slot {
                x: *x,
                y: *y,
                packed: !free,
                picked: picked == Some(index),
                lifted: false,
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
            wrap,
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
            Layout::Row => {
                let sizes: Vec<_> = children.iter().map(|c| self.size(c, area)).collect();
                let limit = if wrap.unwrap_or(true) {
                    area.frame.0
                } else {
                    f32::INFINITY
                };
                return rows(&sizes, gap, limit);
            }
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

    pub(super) fn natural(&self, element: &Element, area: Area) -> (f32, f32) {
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
            Shape::Text { text, .. } | Shape::ExtrudeText { text, .. } => {
                self.ink(element, area).block(text)
            }
            Shape::Solid { front, .. } => self.natural(front, area),
            Shape::Board {
                width,
                height,
                children,
                ..
            } => {
                let mut frame = (
                    length(width.unwrap_or(700.), area),
                    length(height.unwrap_or(440.), area),
                );
                for child in children {
                    if let Shape::Text { text, align, .. } = &child.shape {
                        let local = Area {
                            frame,
                            on_screen: false,
                        };
                        let ink = self.ink(child, local);
                        let avail =
                            |v: Option<f32>| (1. - 2. * (v.unwrap_or(0.5) - 0.5).abs()).max(0.01);
                        if width.is_none() {
                            let factor = if matches!(align, Some(Align::Left | Align::Right)) {
                                2.
                            } else {
                                1.
                            };
                            frame.0 = frame.0.max(
                                ((ink.block(text).0 * factor * child.scale + 12.) / avail(child.x))
                                    .min(8192.),
                            );
                        }
                        if height.is_none() {
                            if let Some(path) = ink.outline(text) {
                                let b = path.bounds();
                                let h = 2. * b.bottom().abs().max(b.top().abs()) * child.scale;
                                frame.1 = frame.1.max(((h + 12.) / avail(child.y)).min(8192.));
                            }
                        }
                    }
                }
                frame
            }
            Shape::Scene3d { .. } => area.frame,
            Shape::Form { form, .. } => form.extent(|value| length(value, area)),
            Shape::Object { children } => children
                .iter()
                .map(|child| self.size(child, area))
                .fold((0.0, 0.0), |(w, h), (cw, ch)| (w.max(cw), h.max(ch))),
            Shape::Image {
                file,
                width,
                height,
                ..
            } => {
                let (w, h) = self
                    .scene
                    .files
                    .picture(file)
                    .map_or((1.0, 1.0), Photo::size);
                // Un seul côté donné : l'image garde ses proportions.
                match (width, height) {
                    (Some(width), Some(height)) => (length(*width, area), length(*height, area)),
                    (None, Some(height)) => {
                        let tall = length(*height, area);
                        (tall * w / h, tall)
                    }
                    (width, None) => {
                        let usual = if area.on_screen { CONTENT } else { 0.4 };
                        let wide = length(width.unwrap_or(usual), area);
                        (wide, wide * h / w)
                    }
                }
            }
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
    pub(super) fn ink(&self, element: &Element, area: Area) -> Ink<'_> {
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
            Shape::ExtrudeText { font, size, .. } => (font, size.unwrap_or(0.12), true),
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

            Shape::Image {
                file, radius, fit, ..
            } => {
                if let Some(photo) = self.scene.files.picture(file) {
                    let size = self.natural(element, area);
                    pen.photo(photo, size, length(*radius, area), *fit == Fit::Cover);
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
                lifted: false,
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
pub(super) fn length(value: f32, area: Area) -> f32 {
    if value.abs() <= 2.0 {
        value * area.frame.0
    } else {
        value
    }
}

fn rows(mut sizes: &[(f32, f32)], gap: f32, limit: f32) -> Vec<(f32, f32)> {
    let mut result = Vec::new();
    let mut top = 0.0;
    while let Some(&(mut width, mut height)) = sizes.first() {
        let mut count = 1;
        for &(w, h) in &sizes[1..] {
            if width + gap + w > limit {
                break;
            }
            width += gap + w;
            height = height.max(h);
            count += 1;
        }
        let mut x = -width / 2.0;
        for &(w, _) in &sizes[..count] {
            result.push((x + w / 2.0, top + height / 2.0));
            x += w + gap;
        }
        top += height + gap;
        sizes = &sizes[count..];
    }
    for (_, y) in &mut result {
        *y -= (top - gap) / 2.0;
    }
    result
}

#[test]
fn row_centres() {
    let sizes = [(380., 60.), (420., 60.), (520., 60.)];
    assert_eq!(
        rows(&sizes, 20., 1640.),
        [(-490., 0.), (-70., 0.), (420., 0.)]
    );
    assert_eq!(
        rows(&sizes, 20., 1000.),
        [(-220., -40.), (200., -40.), (0., 40.)]
    );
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
    if let Shape::Text { font, .. }
    | Shape::Counter { font, .. }
    | Shape::ExtrudeText { font, .. } = &element.shape
    {
        fonts.extend(font.as_deref());
    }
    for child in element.children() {
        collect_fonts(child, fonts);
    }
}

#[cfg(test)]
mod plate_tests {
    use super::*;
    use serde_json::json;

    /// Terminal du MTU de vps-k3s-wireguard : le texte, à la racine, est posé sur la
    /// fenêtre rangée dans un groupe voisin.
    fn terminal(x: f32, text_until: f32) -> Scene {
        let mut s = Scene::read(json!({
            "duration": 26,
            "children": [
                { "type": "group", "at": 13, "x": 0.3021, "y": 0.35, "children": [
                    { "type": "rect", "color": "#202020", "width": 900, "height": 270, "radius": 16 }
                ]},
                { "type": "text", "align": "left", "at": 6, "until": text_until, "size": 42,
                  "text": "47 % …figé", "x": x, "y": 0.409 }
            ]
        }))
        .unwrap();
        s.settle(crate::scene::Voice::default()).unwrap();
        s
    }

    #[test]
    fn text_on_a_neighbouring_window() {
        let cut = |x, until| !overflows(&terminal(x, until), 1920, 1080).is_empty();
        assert!(cut(0.45, 30.0));
        assert!(!cut(0.383, 30.0));

        // Parti avant l'arrivée de la fenêtre : il n'est jamais posé dessus.
        assert!(!cut(0.45, 8.8));
    }

    fn plane(width: u32, height: u32, text: &str) -> Scene {
        let mut s = Scene::read(json!({
            "duration": 21,
            "theme": {
                "colors": { "vert": "#00ff00" }
            },
            "children": [{
                "type": "scene3d",
                "children": [{
                    "anim": "swing_in",
                    "at": 10.2,
                    "children": [{
                        "color": "vert",
                        "size": 42,
                        "text": text,
                        "type": "text"
                    }],
                    "edge": "vert",
                    "height": height,
                    "position": [170,112,60],
                    "radius": 12,
                    "thickness": 10,
                    "type": "plane",
                    "until": 20.4,
                    "width": width
                }]
            }]
        }))
        .unwrap();
        s.settle(crate::scene::Voice::default()).unwrap();
        s
    }

    fn bounds(scene: &Scene) -> [f32; 4] {
        let canvas = Canvas::new(scene, 1920, 1080).unwrap();
        let area = Area {
            frame: (1920.0, 1080.0),
            on_screen: false,
        };
        let world = scene.root.children().next().unwrap();
        let solid = world.children().next().unwrap();
        let Shape::Solid { front, .. } = &solid.shape else {
            panic!()
        };
        let size = canvas.natural(solid, area);
        canvas
            .texture(front, 1.0, 1.0, Some(size), area, 15.0)
            .unwrap()
            .green_bounds()
    }

    #[test]
    fn plane_texture_matches_review() {
        let line = "initié depuis la maison · reste ouvert";
        let split = "initié depuis la maison\nreste ouvert";
        for (w, h, text) in [
            (640, 62, line),
            (820, 62, line),
            (560, 116, split),
            (820, 50, line),
        ] {
            let scene = plane(w, h, text);
            let [left, top, right, bottom] = bounds(&scene);
            assert!(left.is_finite());
            let cut = left.abs().max(right) > w as f32 / 2.0 - 2.5
                || top.abs().max(bottom) > h as f32 / 2.0 - 2.5;
            assert_eq!(!overflows(&scene, 1920, 1080).is_empty(), cut, "{w} × {h}");
        }
    }

    #[test]
    fn projected_letters_match_a_larger_face() {
        if solid::gpu::Gpu::shared().is_err() {
            return;
        }
        let render = |w, h| {
            let s = plane(w, h, "initié depuis la maison · reste ouvert");
            Canvas::new(&s, 1920, 1080).unwrap().draw(15.0).unwrap()
        };
        let wide = render(980, 150);
        let actual = render(820, 62);
        let green = |p: &tiny_skia::PremultipliedColorU8| {
            p.green() > p.red().saturating_add(80) && p.green() > p.blue().saturating_add(80)
        };
        let mut total = 0;
        let mut missing = 0;
        let mut lost = 0;
        for (i, pixel) in wide.pixels().iter().enumerate() {
            // Exclure la tranche verte de la plaque de référence.
            if (660..=1610).contains(&(i % 1920))
                && (600..=710).contains(&(i / 1920))
                && green(pixel)
            {
                total += 1;
                if !green(&actual.pixels()[i]) {
                    missing += 1;
                    // Tolérer le lissage à la limite des lettres.
                    let nearby = [i - 1920, i, i + 1920]
                        .into_iter()
                        .any(|j| actual.pixels()[j - 1..=j + 1].iter().any(green));
                    if !nearby {
                        lost += 1;
                    }
                }
            }
        }
        println!("{lost} pixels absents, {missing} écarts sur {total} pixels");
        assert_eq!(lost, 0);
        assert!(total > 1000);
        assert!(missing * 100 < total);
    }
}

#[test]
fn wireguard_occlusion() {
    let mut v: serde_json::Value =
        serde_json::from_str(include_str!("tests/wireguard.json")).unwrap();
    for expected in [true, false] {
        let mut scene = Scene::read(v.clone()).unwrap();
        scene.settle(crate::scene::Voice::default()).unwrap();
        let hits = occlusions(&scene, 1920, 1080);
        assert_eq!(
            hits.iter().any(|s| s.contains("ouvert")),
            expected,
            "{hits:?}"
        );
        if expected {
            let objects = v["children"][0]["children"].as_array_mut().unwrap();
            let vps = objects
                .iter()
                .position(|o| o["position"] == serde_json::json!([600, 122, 0]))
                .unwrap();
            objects.remove(vps);
        }
    }
}

#[test]
fn local_plate_fit() {
    use serde_json::json;
    for explicit in [false, true] {
        let mut board = json!({
            "type":"plane",
            "children":[{
                "type":"text",
                "text":"initié depuis la maison · reste ouvert",
                "size":42
            }]
        });
        let mut card = json!({
            "type":"card",
            "label":"A very long label that cannot fit this card"
        });
        if explicit {
            board["width"] = json!(640);
            card["size"] = json!(780);
        }
        for item in [board, card] {
            let mut scene = Scene::read(json!({"children":[item]})).unwrap();
            scene.settle(crate::scene::Voice::default()).unwrap();
            assert_eq!(!overflows(&scene, 1920, 1080).is_empty(), explicit);
        }
    }
}

#[test]
fn passing_objects_are_not_occlusions() {
    for (json, hidden) in [
        (include_str!("tests/architecture.json"), "80 / 443"),
        (include_str!("tests/mtu.json"), "le chemin : 1500 max"),
        (include_str!("tests/echelle.json"), "control plane"),
    ] {
        let mut scene = Scene::read(serde_json::from_str(json).unwrap()).unwrap();
        scene.settle(crate::scene::Voice::default()).unwrap();

        // Le texte est bien caché un instant, mais pas assez longtemps pour gêner.
        let shares = hidden_shares(&scene, 1920, 1080);
        assert!(shares
            .iter()
            .any(|h| h.text == hidden && h.longest(0.02) > 0.0));
        let hits = occlusions(&scene, 1920, 1080);
        assert!(!hits.iter().any(|t| t == hidden), "{hits:?}");
    }
}
