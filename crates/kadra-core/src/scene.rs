//! Scènes animées décrites par Claude, dessinées image par image puis encodées en vidéo.
//!
//! Une scène est un arbre d'éléments. Les positions sont des fractions de l'image (0 à 1,
//! depuis le coin haut gauche) et désignent le centre. Une taille de 2 ou moins est une
//! fraction de la largeur de l'image ; au-delà, ce sont les pixels d'une image dont le petit
//! côté ferait 1080. Les temps sont des secondes depuis le début.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{fonts, Error, Result};

mod blur;
mod catalogue;
mod draw;
pub(crate) use draw::{overflows, text_boxes, TextBox};
mod motion;
mod pen;
pub(crate) use pen::{caption_bounds, caption_width};
mod photo;
mod presets;
mod read;
mod solid;
mod space;
mod theme;
mod timing;
mod widgets;

pub use catalogue::catalogue;
pub use draw::{contact_sheet, render_frames};
pub use motion::{Anim, AnimKind, AnimRole, Animation, Key, Motion, Pose, Prop, Side};
pub use photo::{Files, Photo};
pub use presets::unfolded;
pub(crate) use read::read_theme;
pub use solid::{Body, Camera, Form, Ground, Material, Move, MoveKind, MAX_DRAWING};
pub use space::{CastShadow, Space, Transform3d};
pub use theme::{Background, Theme};
pub use timing::{At, Cue, Heard, Switch, Voice};

pub const MAX_DURATION: f32 = 60.0;
const MAX_ELEMENTS: usize = 200;
const MAX_DEPTH: usize = 12;
const MAX_TEXT: usize = 500;

/// Les éléments s'effacent à la fin d'une scène transparente.
const FADE_OUT: f32 = 0.22;

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Absente jusqu'à `settle` si la scène ne la donne pas.
    pub duration: Option<f32>,
    pub theme: Theme,
    pub background: Background,
    pub fade_out: f32,

    /// Flou de mouvement : pendant un mouvement vif, chaque image est la moyenne de 4 à 6
    /// instants, comme filmée avec un obturateur à 180°.
    pub motion_blur: bool,

    /// Groupe de tous les éléments.
    pub root: Element,

    /// Images et dessins qu'elle nomme (`wanted`), à remplir avant de dessiner.
    pub files: Files,
}

/// Fichiers que nomme une scène.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub pictures: BTreeSet<String>,
    pub drawings: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Element {
    #[serde(flatten)]
    pub shape: Shape,

    /// Au centre par défaut. Dans une pile ou une grille, écart à sa place.
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,

    /// Nom du thème ou `#rrggbb`. Absente : celle du type d'élément.
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default = "one")]
    pub scale: f32,

    /// En degrés, dans le sens inverse des aiguilles d'une montre.
    #[serde(default)]
    pub rotation: f32,

    #[serde(default)]
    pub at: Option<At>,
    #[serde(default)]
    pub until: Option<At>,
    #[serde(default)]
    pub delay: f32,

    #[serde(default)]
    pub enter: Option<Motion>,
    #[serde(default)]
    pub exit: Option<Motion>,

    /// Durée de l'entrée et de la sortie.
    #[serde(default = "transition")]
    pub transition: f32,

    #[serde(default)]
    pub anim: Vec<Anim>,
    #[serde(default)]
    pub animate: Vec<Animation>,

    /// Élément incliné et mis en perspective.
    #[serde(default)]
    pub transform3d: Option<Transform3d>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    /// Conteneur.
    Group {
        #[serde(default)]
        layout: Layout,
        #[serde(default)]
        gap: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wrap: Option<bool>,
        /// Entre deux rangées d'une grille.
        #[serde(default)]
        row_gap: Option<f32>,
        #[serde(default)]
        cols: Option<usize>,
        /// Dans une pile ou une grille, écart entre les entrées de deux éléments voisins, en
        /// secondes. Absent : 0,08 ; 0 : tous ensemble.
        #[serde(default)]
        stagger: Option<f32>,
        children: Vec<Element>,
    },

    Text {
        text: String,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        bold: Option<bool>,
        #[serde(default)]
        align: Option<Align>,
    },

    /// Nombre qui défile de `from` à `to`.
    Counter {
        from: f64,
        to: f64,
        #[serde(default)]
        decimals: u8,
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        suffix: String,
        #[serde(default = "counter_size")]
        size: f32,
        #[serde(default)]
        font: Option<String>,
        #[serde(default = "count")]
        count: f32,
    },

    Rect {
        width: f32,
        height: f32,
        #[serde(default)]
        radius: f32,
        /// Contour seul, de cette épaisseur.
        #[serde(default)]
        stroke: Option<f32>,
        /// Sens dans lequel la forme se dessine (`progress`).
        #[serde(default)]
        grow: Grow,
    },

    Circle {
        radius: f32,
        #[serde(default)]
        stroke: Option<f32>,
    },

    /// Avec (x2, y2), trait depuis (x, y), épais de `width`. Sans, trait décoratif couché,
    /// centré, long de `width` et épais de `thickness`.
    Line {
        #[serde(default)]
        x2: Option<f32>,
        #[serde(default)]
        y2: Option<f32>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        thickness: Option<f32>,
    },

    /// Pastille, avec une coche (`ok`) ou une croix.
    Chip {
        text: String,
        #[serde(default)]
        ok: Option<bool>,
        #[serde(default = "chip_size")]
        size: f32,
    },

    /// Étape numérotée.
    Badge { number: Label, label: String },

    Button {
        text: String,
        #[serde(default)]
        text_color: Option<String>,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        then: Option<Then>,
    },

    /// Carte bancaire.
    Card {
        #[serde(default)]
        size: CardSize,
        #[serde(default)]
        brand: Option<String>,
        #[serde(default)]
        number_last4: Option<Label>,
        #[serde(default)]
        expiry: Option<String>,
        #[serde(default)]
        currency: Option<String>,
        #[serde(default)]
        label: Option<String>,
        /// Image à la place du nom.
        #[serde(default)]
        logo: Option<String>,
    },

    /// Dos d'une carte bancaire, à la taille de la face qu'il suit.
    CardBack {
        #[serde(default)]
        size: CardSize,
        #[serde(default)]
        brand: Option<String>,
        /// `true` : masqué ; sinon, ce qu'il faut écrire.
        #[serde(default)]
        cvv: Option<Cvv>,
        /// Petite ligne au bas de la carte.
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        logo: Option<String>,
    },

    /// Tampon encadré.
    Stamp {
        text: String,
        #[serde(default = "stamp_size")]
        size: f32,
    },

    Phone {
        screens: Vec<Screen>,
        /// Nom en haut à droite des écrans. Absent : celui du thème.
        #[serde(default)]
        brand: Option<String>,
    },

    /// Champ de formulaire.
    Field {
        label: String,
        #[serde(default)]
        value: String,
        #[serde(default)]
        filled: Option<Switch>,
    },

    /// Ligne de choix avec un point radio.
    Option {
        name: String,
        #[serde(default)]
        letter: Option<Label>,
        #[serde(default = "never")]
        selected: Switch,
    },

    ListRow {
        title: String,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        amount: Option<String>,
        #[serde(default)]
        amount_color: Option<String>,
        #[serde(default)]
        initial: Option<Label>,
        #[serde(default)]
        then: Option<Then>,
    },

    /// Encart de valeur.
    Panel {
        title: String,
        value: String,
        #[serde(default)]
        pill: Option<Pill>,
        /// Sombre par défaut s'il porte une pastille.
        #[serde(default)]
        dark: Option<bool>,
    },

    /// Encart vert avec une coche.
    Success {
        text: String,
        #[serde(default)]
        subtext: Option<String>,
    },

    /// Objet en volume : `card3d`, `phone3d`, `coin` et `plane` s'écrivent ainsi une fois
    /// lus. Ses faces sont des éléments à plat.
    Solid {
        body: Body,
        #[serde(default)]
        thickness: Option<f32>,
        front: Box<Element>,
        #[serde(default)]
        back: Option<Box<Element>>,
        /// Couleur de la tranche.
        #[serde(default)]
        edge: Option<String>,
    },

    /// Face d'une pièce : un signe, ou une image.
    CoinFace {
        text: String,
        size: f32,
        #[serde(default)]
        logo: Option<String>,
    },

    /// Face d'une plaque, avec ce qui est posé dessus.
    Board {
        width: f32,
        height: f32,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        children: Vec<Element>,
    },

    /// Lettres épaisses.
    ExtrudeText {
        text: String,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        depth: Option<f32>,
        #[serde(default)]
        finish: Option<Material>,
        #[serde(default)]
        edge: Option<String>,
    },

    /// Forme libre : `box`, `sphere`, `sweep`, `mesh`… s'écrivent ainsi une fois lus.
    Form {
        form: Form,
        #[serde(default)]
        finish: Material,
        #[serde(default)]
        edge: Option<String>,
    },

    /// Objet fait de plusieurs autres, qui bougent ensemble.
    Object { children: Vec<Element> },

    /// Image du projet.
    Image {
        file: String,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        fit: Fit,
    },

    /// Objets en volume devant la même caméra.
    #[serde(rename = "scene3d")]
    Scene3d {
        #[serde(default)]
        camera: Camera,
        #[serde(default)]
        ground: Option<Ground>,
        children: Vec<Element>,
    },
}

/// Façon dont une image tient dans sa boîte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Entière.
    #[default]
    Contain,
    /// Elle remplit la boîte, coupée s'il le faut.
    Cover,
}

/// Écran d'un téléphone, jusqu'à l'arrivée du suivant.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    #[serde(default)]
    pub from: Option<At>,
    #[serde(default)]
    pub until: Option<At>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Vec<Element>,
}

/// Ce que devient un bouton ou le montant d'une ligne, `after` secondes après son arrivée.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Then {
    pub text: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default = "after")]
    pub after: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pill {
    pub text: String,
    #[serde(default)]
    pub color: Option<String>,
}

/// Texte court, qu'on peut aussi donner en nombre.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Label {
    Number(i64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Cvv {
    Shown(bool),
    Number(Label),
}

impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(number) => number.fmt(f),
            Self::Text(text) => text.fmt(f),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum CardSize {
    Named(NamedSize),
    Width(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NamedSize {
    Large,
    Small,
}

impl Default for CardSize {
    fn default() -> Self {
        Self::Named(NamedSize::Large)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Chaque élément à sa place.
    #[default]
    Free,
    /// L'un sous l'autre.
    Stack,
    Grid,
    Row,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grow {
    #[default]
    Up,
    Right,
}

fn one() -> f32 {
    1.0
}

fn transition() -> f32 {
    0.5
}

fn counter_size() -> f32 {
    0.2
}

fn count() -> f32 {
    1.5
}

fn chip_size() -> f32 {
    46.0
}

fn stamp_size() -> f32 {
    92.0
}

fn after() -> f32 {
    1.2
}

fn never() -> Switch {
    Switch::Flag(false)
}

/// Couleur `#rgb`, `#rrggbb` ou `#rrggbbaa`, en composantes de 0 à 255.
pub fn parse_color(text: &str) -> Result<[u8; 4]> {
    let invalid = || Error::invalid(format!("couleur illisible : {text} (attendu : #rrggbb)"));
    let hex = text.strip_prefix('#').unwrap_or(text);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }

    let digit = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();

    let rgba = match hex.len() {
        3 => [digit(0, 1), digit(1, 1), digit(2, 1)]
            .map(|d| d.map(|d| d * 17))
            .into_iter()
            .chain([Some(255)])
            .collect::<Option<Vec<_>>>(),
        6 | 8 => [0, 2, 4, 6]
            .map(|i| {
                if i < hex.len() {
                    digit(i, 2)
                } else {
                    Some(255)
                }
            })
            .into_iter()
            .collect::<Option<Vec<_>>>(),
        _ => None,
    };

    rgba.and_then(|c| c.try_into().ok()).ok_or_else(invalid)
}

impl Scene {
    pub fn is_transparent(&self) -> bool {
        self.background == Background::Transparent
    }

    /// Durée, connue une fois la scène calée.
    pub fn length(&self) -> f32 {
        self.duration.unwrap_or(MAX_DURATION)
    }

    /// Images et dessins à lire dans le projet.
    pub fn wanted(&self) -> Wanted {
        let mut wanted = Wanted::default();
        self.root.want(&mut wanted);
        wanted
    }

    pub fn validate(&self) -> Result<()> {
        if self
            .duration
            .is_some_and(|d| !(0.5..=MAX_DURATION).contains(&d))
        {
            return Err(Error::invalid("une scène dure de 0,5 à 60 secondes"));
        }

        if !self.fade_out.is_finite() {
            return Err(not_a_number());
        }

        self.theme.validate()?;
        self.background.validate(&self.theme)?;

        let mut count = 0;
        self.root.validate(&self.theme, &mut count, 0)
    }
}

fn not_a_number() -> Error {
    Error::invalid("une valeur de la scène n'est pas un nombre")
}

impl Element {
    fn want(&self, wanted: &mut Wanted) {
        match &self.shape {
            Shape::Image { file, .. }
            | Shape::Card {
                logo: Some(file), ..
            }
            | Shape::CardBack {
                logo: Some(file), ..
            }
            | Shape::CoinFace {
                logo: Some(file), ..
            } => {
                wanted.pictures.insert(file.clone());
            }
            Shape::Form { form, .. } => {
                wanted.drawings.extend(form.drawing().map(str::to_owned));
            }
            _ => {}
        }
        for child in self.children() {
            child.want(wanted);
        }
    }

    fn validate(&self, theme: &Theme, count: &mut usize, depth: usize) -> Result<()> {
        *count += 1;
        // Le groupe qui contient tout ne compte pas.
        if *count > MAX_ELEMENTS + 1 {
            return Err(Error::invalid("200 éléments au plus par scène"));
        }

        if depth > MAX_DEPTH {
            return Err(Error::invalid("trop d'éléments les uns dans les autres"));
        }

        let numbers = [
            self.x.unwrap_or(0.0),
            self.y.unwrap_or(0.0),
            self.opacity,
            self.scale,
            self.rotation,
            self.delay,
            self.transition,
        ];
        let keys = self.animate.iter().flat_map(|a| &a.keyframes);
        let all_finite = numbers
            .into_iter()
            .chain(self.shape.numbers())
            .chain(self.anim.iter().flat_map(Anim::numbers))
            .chain(self.transform3d.iter().flat_map(Transform3d::numbers))
            .chain(keys.clone().flat_map(|k| [k.time, k.value]))
            .all(f32::is_finite);

        if !all_finite {
            return Err(not_a_number());
        }

        if keys.count() > 400 {
            return Err(Error::invalid("trop d'images clés dans un élément"));
        }

        for color in self.color.iter().chain(self.shape.colors()) {
            theme.color(color)?;
        }

        if self.shape.texts().any(|t| t.chars().count() > MAX_TEXT) {
            return Err(Error::invalid(
                "un texte de scène fait 500 caractères au plus",
            ));
        }

        for anim in &self.anim {
            anim.validate()?;
            if anim.kind.role() == AnimRole::Exit && anim.at.is_none() && self.until.is_none() {
                return Err(Error::invalid(
                    "une sortie (fade_out, slide_out, scale_out, wipe_out) part à son at, ou \
                     finit au until de l'élément : donne l'un des deux",
                ));
            }
            if anim.kind == AnimKind::DrawAlong && !self.shape.grows() {
                return Err(Error::invalid(
                    "draw_along construit un sweep, un torus, un lathe, un mesh ou un object qui \
                     en contient",
                ));
            }
        }

        match &self.shape {
            Shape::Text { font, .. } => font.as_deref().map_or(Ok(()), fonts::check_scene)?,

            Shape::ExtrudeText { text, font, .. } => {
                if text.trim().is_empty() {
                    return Err(Error::invalid("un texte extrudé ne peut pas être vide"));
                }
                font.as_deref().map_or(Ok(()), fonts::check_scene)?;
            }

            Shape::Form { form, .. } => form.validate()?,

            Shape::Scene3d { children, .. } | Shape::Object { children } => {
                let fits = |e: &Element| e.is_solid() && !matches!(e.shape, Shape::Scene3d { .. });
                if !children.iter().all(fits) {
                    return Err(Error::invalid(format!(
                        "scene3d et object ne contiennent que des objets en volume : {} ; pose \
                         le reste sur un plane",
                        catalogue::SOLIDS.join(", ")
                    )));
                }
            }

            Shape::Counter { font, decimals, .. } => {
                if *decimals > 6 {
                    return Err(Error::invalid("6 décimales au plus"));
                }

                font.as_deref().map_or(Ok(()), fonts::check_scene)?;
            }

            _ => {}
        }

        self.children()
            .try_for_each(|child| child.validate(theme, count, depth + 1))
    }

    /// L'élément et tous ceux qu'il contient, écrans de téléphone et faces compris.
    pub fn tree(&self) -> Vec<&Element> {
        let mut all = vec![self];
        for child in self.children() {
            all.extend(child.tree());
        }

        all
    }

    fn children(&self) -> impl Iterator<Item = &Element> {
        let (direct, screens): (&[Element], &[Screen]) = match &self.shape {
            Shape::Group { children, .. }
            | Shape::Board { children, .. }
            | Shape::Object { children }
            | Shape::Scene3d { children, .. } => (children, &[]),
            Shape::Phone { screens, .. } => (&[], screens),
            _ => (&[], &[]),
        };
        let faces = match &self.shape {
            Shape::Solid { front, back, .. } => [Some(front), back.as_ref()],
            _ => [None, None],
        };

        let back = self.transform3d.iter().filter_map(|t| t.back.as_deref());
        direct
            .iter()
            .chain(screens.iter().flat_map(|screen| &screen.content))
            .chain(back)
            .chain(faces.into_iter().flatten().map(Box::as_ref))
    }
}

impl Shape {
    /// Peut-elle se construire peu à peu ?
    fn grows(&self) -> bool {
        match self {
            Self::Form { form, .. } => form.grows(),
            Self::Object { children } => children.iter().any(|child| child.shape.grows()),
            _ => false,
        }
    }

    fn numbers(&self) -> Vec<f32> {
        match self {
            Self::Group {
                gap,
                row_gap,
                stagger,
                ..
            } => vec![
                gap.unwrap_or(0.0),
                row_gap.unwrap_or(0.0),
                stagger.unwrap_or(0.0),
            ],
            Self::Text { size, .. } | Self::Button { size, .. } => vec![size.unwrap_or(0.0)],
            Self::Counter {
                from,
                to,
                size,
                count,
                ..
            } => vec![*from as f32, *to as f32, *size, *count],
            Self::Rect {
                width,
                height,
                radius,
                stroke,
                ..
            } => vec![*width, *height, *radius, stroke.unwrap_or(0.0)],
            Self::Circle { radius, stroke } => vec![*radius, stroke.unwrap_or(0.0)],
            Self::Line {
                x2,
                y2,
                width,
                thickness,
            } => [x2, y2, width, thickness]
                .iter()
                .map(|n| n.unwrap_or(0.0))
                .collect(),
            Self::Chip { size, .. } | Self::Stamp { size, .. } | Self::CoinFace { size, .. } => {
                vec![*size]
            }
            Self::Solid { thickness, .. } => vec![thickness.unwrap_or(0.0)],
            Self::Board {
                width,
                height,
                radius,
                ..
            } => vec![*width, *height, *radius],
            Self::ExtrudeText { size, depth, .. } => {
                vec![size.unwrap_or(0.0), depth.unwrap_or(0.0)]
            }
            Self::Form { form, .. } => form.numbers(),
            Self::Image {
                width,
                height,
                radius,
                ..
            } => vec![width.unwrap_or(0.0), height.unwrap_or(0.0), *radius],
            Self::Scene3d { camera, ground, .. } => {
                let ground = ground.unwrap_or_default();
                let mut numbers = camera.numbers();
                numbers.extend([ground.y, ground.opacity, ground.blur]);
                numbers
            }
            Self::Card {
                size: CardSize::Width(width),
                ..
            }
            | Self::CardBack {
                size: CardSize::Width(width),
                ..
            } => vec![*width],
            _ => Vec::new(),
        }
    }

    fn colors(&self) -> Vec<&String> {
        match self {
            Self::Button {
                text_color, then, ..
            } => text_color
                .iter()
                .chain(then.iter().filter_map(|t| t.color.as_ref()))
                .collect(),
            Self::ListRow {
                amount_color, then, ..
            } => amount_color
                .iter()
                .chain(then.iter().filter_map(|t| t.color.as_ref()))
                .collect(),
            Self::Panel { pill, .. } => pill.iter().filter_map(|p| p.color.as_ref()).collect(),
            Self::Solid { edge, .. } | Self::ExtrudeText { edge, .. } | Self::Form { edge, .. } => {
                edge.iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        let texts: Vec<&str> = match self {
            Self::Text { text, .. }
            | Self::Chip { text, .. }
            | Self::Stamp { text, .. }
            | Self::CoinFace { text, .. }
            | Self::ExtrudeText { text, .. }
            | Self::Badge { label: text, .. } => vec![text],
            Self::Button { text, then, .. } => {
                let then = then.iter().map(|t| t.text.as_str());
                std::iter::once(text.as_str()).chain(then).collect()
            }
            Self::Counter { prefix, suffix, .. } => vec![prefix, suffix],
            Self::Card {
                brand,
                expiry,
                currency,
                label,
                ..
            } => [brand, expiry, currency, label]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect(),
            Self::CardBack { brand, label, .. } => {
                brand.iter().chain(label).map(String::as_str).collect()
            }
            Self::Field { label, value, .. } => vec![label, value],
            Self::Option { name, .. } => vec![name],
            Self::ListRow {
                title,
                subtitle,
                amount,
                ..
            } => std::iter::once(title)
                .chain(subtitle)
                .chain(amount)
                .map(String::as_str)
                .collect(),
            Self::Panel { title, value, .. } => vec![title, value],
            Self::Success { text, subtext } => std::iter::once(text)
                .chain(subtext)
                .map(String::as_str)
                .collect(),
            Self::Group { .. }
            | Self::Rect { .. }
            | Self::Circle { .. }
            | Self::Line { .. }
            | Self::Solid { .. }
            | Self::Board { .. }
            | Self::Form { .. }
            | Self::Object { .. }
            | Self::Image { .. }
            | Self::Scene3d { .. }
            | Self::Phone { .. } => Vec::new(),
        };

        texts.into_iter()
    }
}

#[cfg(test)]
mod tests;
