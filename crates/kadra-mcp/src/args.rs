//! Arguments des outils. Les commentaires de documentation deviennent le schéma lu par
//! Claude : ils sont en anglais.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

mod scene;

pub use scene::*;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathArgs {
    /// File path, relative to the project folder.
    pub path: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalyzeMixArgs {
    /// Only while_speaking and masked, without the levels over time (default false).
    #[serde(default)]
    pub summary_only: bool,

    /// Seconds between two levels (default 2, at least 0.5).
    pub step: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportArgs {
    /// One file: relative to the project folder, or absolute.
    pub path: Option<String>,

    /// Several files, at most 30, accepted by the user all at once. Give path or paths.
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldsArg {
    /// Tracks with their number of clips, media, markers: enough to find identifiers.
    Summary,

    /// Only the captions and on-screen texts, one line each: start-end | text. The shortest way
    /// to read them again; ask for full on the part to change to get the clip identifiers.
    CaptionsText,

    /// Every clip.
    Full,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectArgs {
    /// Default full.
    pub fields: Option<FieldsArg>,

    /// Only these tracks (default: all of them).
    #[serde(default)]
    pub tracks: Vec<Uuid>,

    /// Only the clips visible after this time, in seconds.
    pub from: Option<f64>,

    /// Only the clips that start before this time, in seconds.
    pub to: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenProjectArgs {
    /// Identifier or folder given by list_projects.
    pub project: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProjectArgs {
    /// At most 80 characters. Also names its folder.
    pub name: String,

    /// Even number of pixels (default 1080).
    pub width: Option<u32>,

    /// Even number of pixels (default 1920).
    pub height: Option<u32>,

    /// Default 30.
    pub fps: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CleanVoiceArgs {
    pub media_id: Uuid,

    /// Use the cleaned copy in every clip (default true). With false it is only added to the
    /// media, to compare: put it in place later with replace_media.
    pub replace: Option<bool>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplacementArg {
    /// What was understood, one or several words: "mauva monnaie".
    pub from: String,

    /// What was said: "Moov Money". Empty to remove it.
    pub to: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WordEditArg {
    /// From get_transcript with the same media_id.
    pub index: usize,

    /// New text, one or several words. Empty to remove the word.
    pub text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FixTranscriptArgs {
    pub media_id: Uuid,

    /// Applied after edits.
    #[serde(default)]
    pub replacements: Vec<ReplacementArg>,
    #[serde(default)]
    pub edits: Vec<WordEditArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceMediaArgs {
    pub clip_id: Uuid,

    /// The new source.
    pub media_id: Uuid,

    /// Start within the new file (default 0).
    pub in_point: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RangeFitArg {
    /// Change its speed so that it fills the range exactly.
    Stretch,

    /// Keep only its beginning; refused if it is too short.
    Trim,

    /// Keep it whole and shift what follows on every track; music does not shift, see
    /// trim_music. The voice is paused or cut at the end of the range.
    Ripple,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceRangeArgs {
    /// Range to replace, in timeline seconds: see list_markers for the bounds of a scene.
    pub start: f64,
    pub end: f64,

    /// Video or image to show there.
    pub media_id: Uuid,

    /// Start within the file (default 0).
    pub in_point: Option<f64>,

    /// What to do when it does not last as long as the range (default trim).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<RangeFitArg>,

    /// Default: the main video track.
    pub track_id: Option<Uuid>,

    /// End the music with the edit, with a fade out. Default: only when the edit gets shorter
    /// and the music ended with it. true: whenever it goes past the end; false: never.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_music: Option<bool>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddMarkerArgs {
    /// Time on the timeline, in seconds.
    pub time: f64,

    /// At most 60 characters, in the user's language (default: "Scène" and a number).
    pub name: Option<String>,

    /// Exclusive range end in timeline seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    /// Explain the editorial choice when accepting suggestions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Requires end and reason. Use [] to revoke. Allowed: static_shot, slow_hook, dead_time,
    /// too_many_entrances, too_many_emphasis, too_many_fonts, too_many_accents, whoosh_off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepts: Option<Vec<String>>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMarkerArgs {
    pub marker_id: Uuid,
    pub time: Option<f64>,
    pub name: Option<String>,

    /// Exclusive range end in timeline seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    /// Explain the editorial choice when accepting suggestions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Requires end and reason. Use [] to revoke. Allowed: static_shot, slow_hook, dead_time,
    /// too_many_entrances, too_many_emphasis, too_many_fonts, too_many_accents, whoosh_off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepts: Option<Vec<String>>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkerArgs {
    pub marker_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrameArgs {
    /// Time on the timeline, in seconds.
    pub time: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FramesArgs {
    /// Times on the timeline, in seconds (1 to 8).
    pub times: Vec<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewMediaArgs {
    pub media_id: Uuid,

    /// Start of the interval in the source file, in seconds (default: beginning).
    pub start: Option<f64>,

    /// End of the interval in the source file, in seconds (default: end).
    pub end: Option<f64>,

    /// Number of images, 1 to 24 (default 12).
    pub count: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SilenceArgs {
    /// Media to analyse: silences are in source file time.
    pub media_id: Option<Uuid>,

    /// Clip to analyse: silences are in timeline time, ready for cut_ranges.
    pub clip_id: Option<Uuid>,

    /// Level below which it counts as silence, in dB (default -35).
    pub threshold_db: Option<f64>,

    /// Minimum duration of a silence, in seconds (default 0.4).
    pub min_duration: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MediaArgs {
    pub media_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TranscribeArgs {
    pub media_id: Uuid,

    /// Language code such as fr or en (default: detected automatically).
    pub language: Option<String>,

    /// Names, brands and rare words that may be said, spelled as they should be written: at
    /// most 100. It helps a lot but is no guarantee: check the result.
    #[serde(default)]
    pub vocabulary: Vec<String>,

    /// The text the person reads aloud, when it is known. Its words are kept as they are and
    /// timed on the voice. Refused if it does not match what is said.
    pub script: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TranscriptArgs {
    /// Transcript of this media, in source file time. Default: transcript of the whole edit,
    /// in timeline time.
    pub media_id: Option<Uuid>,

    /// One object per word, with its own times, instead of one line per sentence (default
    /// false). Long: give from and to.
    #[serde(default)]
    pub words: bool,

    /// Only what is said between these times, in seconds.
    pub from: Option<f64>,
    pub to: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptionsArgs {
    /// Redo only the captions between start and end, in timeline seconds, and keep the
    /// others as they are.
    pub start: Option<f64>,
    pub end: Option<f64>,

    /// Look of the captions (default: that of the captions being replaced, else karaoke).
    pub preset: Option<StyleArg>,

    /// Start from a look saved with save_caption_style instead of a preset.
    pub saved_style: Option<String>,

    /// Choose y by itself, where the captions cover the least text and detail already on
    /// screen. The answer says whether that place is clear. It does not recognise faces:
    /// check with get_frames.
    #[serde(default)]
    pub avoid_overlap: bool,

    /// With avoid_overlap, how low the captions may go (default 0.65: the interface of
    /// YouTube Shorts covers what is below).
    pub max_y: Option<f64>,

    /// Words per caption (default 4; 1 for one word at a time).
    pub max_words: Option<usize>,

    /// Characters per caption (default 20).
    pub max_chars: Option<usize>,

    /// Size in pixels, for a width of 1080.
    pub size: Option<f64>,

    /// #RRGGBB colour, with or without #.
    pub color: Option<String>,

    /// Background #RRGGBB or #RRGGBBAA.
    pub background: Option<String>,

    /// Outline in pixels.
    pub outline: Option<f64>,
    pub outline_color: Option<String>,
    pub animation: Option<AnimationArg>,

    /// Colour of the spoken word.
    pub highlight_color: Option<String>,

    /// Same fonts as add_text.
    pub font: Option<String>,

    /// Shadow in pixels.
    pub shadow: Option<f64>,

    /// Vertical position, from 0 (top) to 1 (bottom) (default 0.6, at most 0.65 for Shorts).
    pub y: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveCaptionStyleArgs {
    /// Name to find it again, at most 60 characters. An existing one is replaced.
    pub name: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyCaptionStyleArgs {
    /// A saved style, or a preset of add_captions. Default: keep the look and only move the
    /// captions.
    pub name: Option<String>,

    /// Vertical position, from 0 (top) to 1 (bottom) (default: that of the style).
    pub y: Option<f64>,

    /// Choose y by itself, where the captions cover the least text and detail already on
    /// screen. The answer says whether that place is clear.
    #[serde(default)]
    pub avoid_overlap: bool,

    /// With avoid_overlap, how low the captions may go (default 0.65: the interface of
    /// YouTube Shorts covers what is below).
    pub max_y: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddClipArgs {
    pub media_id: Uuid,

    /// Default: the video track, or the voice track for an audio file. Set it for music.
    pub track_id: Option<Uuid>,

    /// Position on the timeline (default: end of the track).
    pub start: Option<f64>,

    /// Start within the source file (default 0).
    pub in_point: Option<f64>,

    /// End within the source file (default: end of the file).
    pub out_point: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveClipArgs {
    pub clip_id: Uuid,

    /// Move the following clips of the same track back to close the gap (default false).
    #[serde(default)]
    pub ripple: bool,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DuplicateClipArgs {
    pub clip_id: Uuid,

    /// Destination track (default: the same one).
    pub track_id: Option<Uuid>,

    /// Position of the copy, in seconds (default: first free place after the original).
    pub start: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveMediaArgs {
    pub media_id: Uuid,

    /// Also remove the clips made from it (default false: refused while it is used).
    #[serde(default)]
    pub remove_clips: bool,

    /// Also move its file to the trash of the computer (default false). The user always has
    /// to accept.
    #[serde(default, skip_serializing)]
    pub delete_file: bool,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveClipArgs {
    pub clip_id: Uuid,

    /// New position on the timeline, in seconds.
    pub start: f64,

    /// Destination track (default: unchanged).
    pub track_id: Option<Uuid>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrimClipArgs {
    pub clip_id: Uuid,

    /// Missing values do not change. To trim the beginning without shifting the picture,
    /// add the same amount to start and in_point.
    pub start: Option<f64>,
    pub in_point: Option<f64>,
    pub out_point: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitClipArgs {
    pub clip_id: Uuid,

    /// Time of the cut on the timeline, in seconds.
    pub at: f64,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CutRangesArgs {
    /// Passages to remove, in timeline seconds, all measured before the cut.
    pub ranges: Vec<RangeArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeArg {
    pub start: f64,
    pub end: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchArgs {
    /// Actions applied in order. Each one is `{"type": <tool name>, ...arguments of that tool}`.
    /// Allowed types: every editing tool. `"clip_id": "$0"` refers to the clip created by
    /// action 0, `"track_id": "$0"` to the track created by action 0.
    pub actions: Vec<Map<String, Value>>,

    /// Short name shown in the undo history, in the user's language.
    pub label: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTextArgs {
    /// Displayed text. No automatic line wrapping: insert \n, about twenty characters per
    /// line at the default size. Words between asterisks, as in "a *big* secret", are drawn
    /// in highlight_color.
    pub content: String,

    /// Position on the timeline, in seconds.
    pub start: f64,

    /// Display duration, in seconds.
    pub duration: f64,

    /// Text track (default: the first one).
    pub track_id: Option<Uuid>,

    /// Size in pixels, for a width of 1080 (default 84).
    pub size: Option<f64>,

    /// #RRGGBB colour, with or without # (default white).
    pub color: Option<String>,

    /// Background #RRGGBB or #RRGGBBAA; empty string for none (default none).
    pub background: Option<String>,

    /// Outline in pixels (default 6).
    pub outline: Option<f64>,

    /// Outline colour (default black).
    pub outline_color: Option<String>,

    /// Centre of the text, from 0 (left) to 1 (right) (default 0.5).
    pub x: Option<f64>,

    /// Centre of the text, from 0 (top) to 1 (bottom) (default 0.6). The Shorts interface
    /// covers the bottom of the picture: avoid going past 0.65.
    pub y: Option<f64>,

    /// Ready-made look, applied before the other values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<StyleArg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation: Option<AnimationArg>,

    /// Colour of the words between asterisks, and of the spoken word for the highlight
    /// animation (default yellow).
    pub highlight_color: Option<String>,

    /// Arial (default), Poppins, Montserrat or Inter (modern and bold, usual in shorts),
    /// Bebas Neue (tall capitals), Archivo Black (heavy), Russo One (tech),
    /// Titan One or Lilita One (round), Luckiest Guy (comic), Abril Fatface (elegant),
    /// Permanent Marker or Caveat Brush (handwritten), Special Elite (typewriter).
    pub font: Option<String>,

    /// Shadow in pixels, 0 to 40 (default 0).
    pub shadow: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StyleArg {
    /// White with a black outline, not animated.
    Classic,

    /// White, the spoken word in yellow: for captions.
    Karaoke,

    /// One big word at a time: for energetic captions.
    OneWord,

    /// Big yellow text that pops: for hooks.
    Bold,

    /// Black on a white box: for titles.
    Boxed,

    /// Small, on a dark box, appearing word by word: for explanations.
    Subtle,

    /// Very big condensed capitals with a shadow: for titles and numbers.
    Headline,

    /// Yellow cartoon letters: for funny videos.
    Comic,

    /// Handwritten with a marker.
    Marker,

    /// Typewriter on a paper strip: for stories and investigations.
    Typewriter,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnimationArg {
    None,

    /// Grows with a bounce.
    Pop,

    /// Moves up while appearing.
    Slide,

    /// The spoken word changes colour.
    Highlight,

    /// One word at a time.
    Word,

    /// Words add up one by one.
    Reveal,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransitionArg {
    Crossfade,

    /// The clip comes in moving to the left.
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,

    /// White flash.
    Flash,

    /// Fades in from black.
    Black,

    /// Starts larger and settles while appearing.
    Zoom,

    /// Revealed like a curtain moving to the left.
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,

    /// Revealed by a growing circle.
    Circle,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTransitionArgs {
    /// The clip that comes in.
    pub clip_id: Uuid,

    /// Leave out to remove the transition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<TransitionArg>,

    /// In seconds, 0.05 to 2 (default 0.4).
    pub duration: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTextArgs {
    pub clip_id: Uuid,
    pub content: Option<String>,
    pub size: Option<f64>,
    pub color: Option<String>,

    /// Empty string to remove the background.
    pub background: Option<String>,
    pub outline: Option<f64>,
    pub outline_color: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,

    /// Ready-made look, applied before the other values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<StyleArg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation: Option<AnimationArg>,

    /// Colour of the words between asterisks and of the spoken word.
    pub highlight_color: Option<String>,

    /// Same fonts as add_text.
    pub font: Option<String>,

    /// Shadow in pixels.
    pub shadow: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetAudioArgs {
    pub clip_id: Uuid,

    /// From -60 to +12 dB.
    pub volume_db: Option<f64>,

    /// Fade in, in seconds (picture and sound).
    pub fade_in: Option<f64>,

    /// Fade out, in seconds (picture and sound).
    pub fade_out: Option<f64>,
    /// Sound only. "automatic" softens cuts, "disabled" cuts dry, {"manual": seconds} sets a fade.
    pub audio_fade_in: Option<AudioFade>,
    /// Same modes for the end of the clip.
    pub audio_fade_out: Option<AudioFade>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudioFade {
    Automatic,
    Disabled,
    Manual(f64),
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FitArg {
    /// Fill the canvas, cropping what overflows.
    Cover,

    /// Whole picture on black.
    Contain,

    /// Whole picture over a blurred copy of itself: best for landscape footage.
    Blur,

    /// Whole picture, showing the tracks underneath around it: for logos, stickers and
    /// pictures placed over the video. Put the clip on a video track above and make it
    /// smaller with set_transform.
    Overlay,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTransformArgs {
    /// A video, image or text clip.
    pub clip_id: Uuid,

    /// Shift from the normal position, as a fraction of the canvas width: 0 is in place,
    /// 0.5 is half a screen to the right.
    pub x: Option<f64>,

    /// As a fraction of the canvas height; positive is down.
    pub y: Option<f64>,

    /// 1 is the normal size.
    pub scale: Option<f64>,

    /// In degrees, clockwise.
    pub rotation: Option<f64>,

    /// From 0 to 1.
    pub opacity: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyArg {
    /// Same units as set_transform.
    X,
    Y,
    Scale,
    Rotation,
    Opacity,

    /// In dB, for clips with sound.
    Volume,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EasingArg {
    Linear,

    /// Starts and stops gently (default).
    Ease,

    /// Stays until the next keyframe, then jumps.
    Hold,

    /// Starts fast, lands slowly: 1 − 2^(−10x).
    ExpoOut,

    /// Like CSS cubic-bezier(): [x1, y1, x2, y2], x1 and x2 from 0 to 1.
    CubicBezier([f32; 4]),
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyframeArg {
    /// Seconds after the start of the clip.
    pub time: f64,
    pub value: f64,

    /// How to reach the next keyframe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub easing: Option<EasingArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetKeyframesArgs {
    pub clip_id: Uuid,
    pub property: PropertyArg,

    /// Replaces the keyframes of this property. Empty to remove them.
    pub keyframes: Vec<KeyframeArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetEffectsArgs {
    pub clip_id: Uuid,

    /// From 0 to 2; 1 is unchanged.
    pub brightness: Option<f64>,

    /// From 0 to 2; 1 is unchanged.
    pub contrast: Option<f64>,

    /// From 0 (black and white) to 2; 1 is unchanged.
    pub saturation: Option<f64>,

    /// From -1 (cold, blue) to 1 (warm, orange).
    pub warmth: Option<f64>,

    /// From 0 to 1.
    pub blur: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetFramingArgs {
    pub clip_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<FitArg>,

    /// Zoom, from 1 to 5. Alone, it is constant over the clip.
    pub zoom: Option<f64>,

    /// Zoom reached at the end of the clip: the picture moves slowly from zoom to zoom_end.
    pub zoom_end: Option<f64>,

    /// Point of the picture to aim at, from 0 (left) to 1 (right). Use it to keep a face in
    /// view.
    pub x: Option<f64>,

    /// From 0 (top) to 1 (bottom).
    pub y: Option<f64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSpeedArgs {
    pub clip_id: Uuid,

    /// From 0.25 (slow motion) to 4 (fast). 1 is normal.
    pub speed: f64,

    /// Shift the following clips of the track by the change in duration (default true).
    pub ripple: Option<bool>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTrackArgs {
    pub track_id: Uuid,

    /// Mute an audio or video track, hide a text track.
    pub muted: Option<bool>,

    /// A locked track refuses every edit.
    pub locked: Option<bool>,

    /// Video tracks only: hide the pictures; the sound stays (see muted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,

    /// New name, in the user's language.
    pub name: Option<String>,

    /// Audio tracks only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<RoleArg>,

    /// Music tracks only: how many decibels quieter the music gets while the voice track
    /// speaks, 0 (never) to 30. Not set: automatic, about 10 dB under a normal voice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duck_db: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoleArg {
    /// Anything else, such as sound effects.
    Main,

    /// Speech: music gets quieter under it.
    Voice,
    Music,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackKindArg {
    Video,
    Audio,
    Text,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTrackArgs {
    pub kind: TrackKindArg,

    /// Audio tracks only (default main).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<RoleArg>,

    /// Name shown to the user, in their language.
    pub name: Option<String>,

    /// Position from the top; 0 is in front of everything.
    pub index: Option<usize>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrackArgs {
    pub track_id: Uuid,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveTrackArgs {
    pub track_id: Uuid,

    /// New position from the top; upper tracks cover lower ones.
    pub index: usize,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProjectArgs {
    pub name: Option<String>,

    /// Frames per second, usually 30 or 60.
    pub fps: Option<u32>,
    /// Music ducking release in milliseconds (1 to 9000).
    pub duck_release_ms: Option<u32>,

    /// Canvas size in pixels, even numbers. 1080×1920 is vertical, 1920×1080 landscape,
    /// 1080×1080 square.
    pub width: Option<u32>,
    pub height: Option<u32>,

    /// Pro finish, applied at render: false removes it, true sets the defaults, or an object.
    /// Re-send it after changing cuts: it rebuilds the whooshes of the SFX track.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<FinishArg>,
    /// With finish only, explicitly reclaim these legacy SFX whoosh clip IDs for replacement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reclaim_whooshes: Vec<Uuid>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum FinishArg {
    On(bool),
    Look(FinishLook),
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinishLook {
    /// Shots over 2 s without keyframes slowly grow from 1.00 to 1.04 (default true).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push_in: Option<bool>,

    /// Words of the voice that get a punch-in: 1.00 to 1.10 in 120 ms, back in 300 ms. Use
    /// it on two or three key words of the whole video, not more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub punch_words: Option<Vec<String>>,

    /// Film grain, 0 to 0.2 (default 0.03).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grain: Option<f64>,

    /// Darker corners, 0 to 0.5 (default 0.15).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vignette: Option<f64>,

    /// A whoosh at −20 dB on every transition and scene entrance, on an SFX track (default
    /// true).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whoosh: Option<bool>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EffectArg {
    /// Air swept across the frame: a cut, a slide, something flying in.
    Whoosh,
    /// Something appearing: an emoji, a bubble, a word.
    Pop,
    /// Bright bell: a good answer, a tip, a key point.
    Ding,
    /// Deep impact: a reveal, a title, a big number.
    Boom,
    /// Tension that builds for 2.6 s and stops dead: put its end on the reveal.
    Rise,
    /// Short click: a tap, a counter, a checkbox.
    Click,
    /// Broken digital noise: an error, a glitch, a hack.
    Glitch,
    /// Video-game coin: money, a reward, a level up.
    Coin,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MusicArg {
    /// Laid-back lo-fi: electric piano, soft drums, vinyl crackle. Storytelling, vlogs.
    Chill,
    /// Bright four-on-the-floor pop. Tips, lists, energetic shorts.
    Upbeat,
    /// Electronic arpeggios. Tech, science, explanations.
    Tech,
    /// Slow pads and bells, no drums. Serious or emotional moments.
    Ambient,
    /// Afrobeats: highlife guitar, congas, syncopated rim shots, marimba. Warm and sunny.
    Afrobeat,
    /// South African house: log drum, shakers, electric piano. Laid-back but dancing.
    Amapiano,
    /// Ivorian dance music: fast soukous guitars, brass, a kick on every beat. Festive.
    CoupeDecale,
}

/// Exactly one of `effect` or `music`.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerateSoundArgs {
    /// A short sound effect.
    pub effect: Option<EffectArg>,
    /// A background music in this style.
    pub music: Option<MusicArg>,
    /// Music length in seconds, 5 to 300. Default: the length of the video.
    pub duration: Option<f64>,
    /// Same seed, same music; another seed gives another tune. Default: random.
    pub seed: Option<u64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShortArg {
    /// Title of the short, also its folder name.
    pub name: String,
    /// Seconds in the source file.
    pub start: f64,
    /// Seconds in the source file; 3 to 180 s after start.
    pub end: f64,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MakeShortsArgs {
    /// The long video, from get_project's media.
    pub media_id: Uuid,
    /// 1 to 10 moments.
    pub shorts: Vec<ShortArg>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetPublishArgs {
    /// Target platform. shorts, tiktok and reels have overlays. Use web for plain video,
    /// or an empty string to restore orientation-based inference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,

    /// Video title, at most 100 characters: the hook in a few words, no hashtags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,

    /// One to three short sentences that make people watch, at most 4000 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// Hashtags without `#`, most specific first, at most 30. Kadra adds `Shorts` for
    /// YouTube by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hashtags: Option<Vec<String>>,

    /// Web address to promote. Kadra adds it to the YouTube description; TikTok has no
    /// clickable links there, so say « lien dans la bio » in the description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetScriptArgs {
    /// What the user will say, as they will read it: short sentences, one idea per
    /// paragraph, no stage directions. Empty to clear it.
    pub script: String,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
pub enum PresetArg {
    #[serde(rename = "shorts_9x16")]
    Shorts,
    #[serde(rename = "youtube_16x9")]
    Youtube,

    /// The size of the project.
    #[serde(rename = "project")]
    Project,

    /// 1080×1920 at 12 Mbit/s.
    #[serde(rename = "tiktok")]
    Tiktok,

    /// 1080×1920 at 12 Mbit/s.
    #[serde(rename = "reels")]
    Reels,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderPreviewArgs {
    /// Start of the part to render, in seconds (default: the beginning).
    pub from: Option<f64>,

    /// End of the part to render, in seconds (default: the end).
    pub to: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportArgs {
    pub preset: PresetArg,

    /// File name without extension (default: project name).
    pub file_name: Option<String>,

    /// Bring the sound to -14 LUFS, the level of YouTube and TikTok (default true).
    pub normalize: Option<bool>,

    /// Average picture bitrate in Mbit/s, 1 to 80 (default: that of the preset, or constant
    /// high quality).
    pub bitrate_mbps: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobArgs {
    pub job_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetJobArgs {
    pub job_id: Uuid,

    /// Wait up to this many seconds for the job to finish, 0 to 25 (default 0).
    pub wait_seconds: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeSkillChangeArgs {
    /// direction, motion, typo-color, captions, audio or review.
    pub skill: String,

    /// Rule ID from the preceding comment (e.g. typo-color-4) or a quote. Empty to add.
    #[serde(default)]
    pub rule: String,

    /// The new rule, ending with its source and level from SOURCES.md, e.g.
    /// "… [CREATOR · heuristic]". Leave empty to remove the rule.
    #[serde(default)]
    pub change: String,

    /// What the user rejected or corrected, in their words if possible.
    pub reason: String,

    /// What shows it: the video, the frame, the user's message, retention figures.
    #[serde(default)]
    pub evidence: String,

    /// Optional name=value from get_project review_settings.limits, e.g. voice_margin_db=9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
}
