//! Arguments des scènes. Leur contenu est décrit par `list_primitives`, lu au moment d'en
//! composer une : le schéma des outils, relu à chaque conversation, reste court.

use kadra_core::engine::{SceneChange, SceneOrder, ThemeChoice};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateSceneArgs {
    /// Short name for the file, e.g. "counter-2030".
    pub name: String,

    #[serde(flatten)]
    pub scene: SceneArgs,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetSceneArgs {
    /// A clip of the « Scènes » track.
    pub clip_id: Uuid,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSceneArgs {
    pub clip_id: Uuid,

    /// The whole new description. Default: unchanged.
    #[serde(default)]
    pub scene: Option<Map<String, Value>>,

    /// Default: unchanged.
    #[serde(default)]
    pub theme: Option<ThemeArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewSceneArgs {
    #[serde(flatten)]
    pub scene: SceneArgs,

    /// 1 to 6 moments, in seconds from the start of the scene. Default: four, spread out.
    #[serde(default)]
    pub times: Vec<f32>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct SceneArgs {
    /// {duration, background, children: [elements]}: see list_primitives.
    pub scene: Map<String, Value>,

    /// Name of a saved theme, or a whole theme: see list_primitives.
    #[serde(default)]
    pub theme: Option<ThemeArg>,

    /// Place of the scene on the timeline, in seconds. Needed when an element waits for a
    /// word of the voice.
    #[serde(default)]
    pub start: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ThemeArg {
    Name(String),
    Theme(Map<String, Value>),
}

impl From<ThemeArg> for ThemeChoice {
    fn from(theme: ThemeArg) -> Self {
        match theme {
            ThemeArg::Name(name) => Self::Name(name),
            ThemeArg::Theme(theme) => Self::Theme(Value::Object(theme)),
        }
    }
}

impl From<UpdateSceneArgs> for SceneChange {
    fn from(args: UpdateSceneArgs) -> Self {
        Self {
            scene: args.scene.map(Value::Object),
            theme: args.theme.map(Into::into),
            form: None,
        }
    }
}

impl From<SceneArgs> for SceneOrder {
    fn from(args: SceneArgs) -> Self {
        Self {
            scene: Value::Object(args.scene),
            theme: args.theme.map(Into::into),
            start: args.start,
            form: None,
        }
    }
}
