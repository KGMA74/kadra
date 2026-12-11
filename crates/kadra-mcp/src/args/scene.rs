//! Arguments de `create_scene` : le même format que `kadra_core::scene`, documenté
//! pour Claude.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::EasingArg;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateSceneArgs {
    /// Short name for the file, e.g. "counter-2030".
    pub name: String,
    pub scene: SceneArg,
}

/// Positions are fractions of the frame (x 0 = left, 1 = right; y 0 = top, 1 = bottom)
/// and point at the element's centre. Sizes are fractions of the frame width, so on a
/// 9:16 frame a height h covers h × 0.5625 of y: bars standing on a baseline b have
/// y = b − h × 0.28125. Times are seconds from the start of the scene.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneArg {
    /// 0.5 to 60 seconds.
    pub duration: f32,
    /// "#rrggbb". Default black.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Gives a vertical gradient from `background` (top) to this colour (bottom).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_to: Option<String>,
    /// Drawn in order: later elements are on top. At most 200.
    pub elements: Vec<ElementArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct ElementArg {
    #[serde(flatten)]
    pub shape: ShapeArg,

    /// Default 0.5. For a line, its start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    /// Default 0.5.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// "#rrggbb" or "#rrggbbaa". Default white.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 0 to 1. Default 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// Default 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    /// Degrees, clockwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    /// When it appears. Default 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<f32>,
    /// When it disappears. Default: end of the scene.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<f32>,
    /// How it appears, during `transition` seconds after `start`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enter: Option<MotionArg>,
    /// How it disappears, during `transition` seconds before `end`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<MotionArg>,
    /// Default 0.5 s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<f32>,
    /// Keyframes on x, y, scale, rotation, opacity or progress (scene times).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animate: Vec<AnimationArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShapeArg {
    /// Text; "\n" starts a new line.
    Text {
        text: String,
        /// Letter size, fraction of the width. Default 0.08.
        #[serde(skip_serializing_if = "Option::is_none")]
        size: Option<f32>,
        /// One of Kadra's fonts (see add_text). Default: a bold sans-serif.
        #[serde(skip_serializing_if = "Option::is_none")]
        font: Option<String>,
        /// Which side of the text sits on x. Default center.
        #[serde(skip_serializing_if = "Option::is_none")]
        align: Option<AlignArg>,
    },

    /// A number rolling from `from` to `to` during `count` seconds after `start`.
    Counter {
        from: f64,
        to: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        decimals: Option<u8>,
        /// E.g. "$" or "+".
        #[serde(skip_serializing_if = "Option::is_none")]
        prefix: Option<String>,
        /// E.g. " %" or " M".
        #[serde(skip_serializing_if = "Option::is_none")]
        suffix: Option<String>,
        /// Default 0.2.
        #[serde(skip_serializing_if = "Option::is_none")]
        size: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        font: Option<String>,
        /// Default 1.5 s.
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<f32>,
    },

    /// Rectangle: a card, a bar of a chart, a progress bar.
    Rect {
        width: f32,
        height: f32,
        /// Corner radius.
        #[serde(skip_serializing_if = "Option::is_none")]
        radius: Option<f32>,
        /// Outline only, this thick.
        #[serde(skip_serializing_if = "Option::is_none")]
        stroke: Option<f32>,
        /// How it grows with `progress` or the "draw" motion: "up" from its bottom
        /// edge (chart bars, default) or "right" from its left edge (progress bars).
        #[serde(skip_serializing_if = "Option::is_none")]
        grow: Option<GrowArg>,
    },

    /// Disc, or ring with `stroke`. With "draw", the ring closes clockwise from 12 o'clock.
    Circle {
        radius: f32,
        #[serde(skip_serializing_if = "Option::is_none")]
        stroke: Option<f32>,
    },

    /// Line from (x, y) to (x2, y2), rounded ends. "draw" traces it.
    Line {
        x2: f32,
        y2: f32,
        /// Thickness. Default 0.01.
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<f32>,
    },
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlignArg {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrowArg {
    Up,
    Right,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MotionArg {
    Fade,
    /// Grows from nothing with a little bounce.
    Pop,
    /// Slides in from below (enter) or out upwards (exit).
    SlideUp,
    SlideDown,
    SlideLeft,
    SlideRight,
    /// Lines, rings, outlines and bars draw themselves.
    Draw,
    /// Text types itself letter by letter.
    Type,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnimationArg {
    pub property: ScenePropertyArg,
    /// In time order.
    pub keyframes: Vec<SceneKeyArg>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScenePropertyArg {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
    /// 0 to 1: how much of a line, ring, bar, text or counter is drawn.
    Progress,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneKeyArg {
    pub time: f32,
    pub value: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub easing: Option<EasingArg>,
}
