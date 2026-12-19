//! Ce que Claude peut mettre dans une scène : éléments, réglages et animations, avec leur rôle.
//!
//! Ces listes servent deux fois : Claude les lit, et une clé qui n'y est pas est refusée.

use serde_json::{json, Map, Value};

use super::presets::PRESETS;

/// Éléments en volume, les seuls que contiennent `scene3d` et `object`.
pub(super) const SOLIDS: [&str; 15] = [
    "card3d",
    "phone3d",
    "coin",
    "plane",
    "extrude_text",
    "box",
    "sphere",
    "cylinder",
    "cone",
    "torus",
    "lathe",
    "sweep",
    "extrude",
    "mesh",
    "object",
];

/// Élément que Claude peut composer : nom, rôle, puis chaque réglage et ce qu'il fait.
pub(super) type Primitive = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

pub(super) const SCENE: &[(&str, &str)] = &[
    (
        "duration",
        "seconds, 0.5 to 60; default: 2.5 s after the last thing that appears",
    ),
    (
        "background",
        "\"transparent\" (default, laid over the edit), \"theme\", \"#rrggbb\", or {type: \
         linear, top, bottom} / {type: radial, center, top, bottom, corner}",
    ),
    (
        "background_to",
        "bottom colour: makes `background` a vertical gradient",
    ),
    (
        "fade_out",
        "seconds during which everything fades at the end; default 0.22 when transparent, \
         else 0. Use 0 for the last scene",
    ),
    (
        "motion_blur",
        "true (default): fast moves get a 180° shutter blur, like film. false: crisp frames",
    ),
    ("layout", "free (default), stack, grid or row: see group"),
    ("gap", "see group"),
    ("wrap", "see group"),
    ("row_gap", "see group"),
    ("cols", "see group"),
    ("stagger", "see group"),
    ("x", "see group"),
    ("y", "see group"),
    ("children", "the elements, drawn in order (also: elements)"),
];

pub(super) const COMMON: &[(&str, &str)] = &[
    (
        "x",
        "centre, fraction of the frame, default 0.5; in packed layouts, 0.5 is its own place",
    ),
    ("y", "same, from the top"),
    ("color", "a theme colour name or #rrggbb"),
    ("scale", "default 1"),
    ("rotation", "degrees, counterclockwise"),
    ("opacity", "0 to 1"),
    (
        "at",
        "when it appears: seconds from the start of the scene, or {word, offset}: when the \
         voice says this word (offset -0.1 recommended; needs start). Several words work too",
    ),
    ("until", "when it disappears, same format"),
    ("delay", "seconds added to at"),
    (
        "anim",
        "a name, {name: {settings}} or {type: name, settings}, or a list of them: see anims",
    ),
    ("speed", "default speed of its anims"),
    ("shake", "{t0}: shorthand for the shake anim"),
    (
        "enter",
        "simple entrance: fade, pop, slide_up, slide_down, slide_left, slide_right, draw, type",
    ),
    ("exit", "same, before until"),
    ("transition", "seconds of enter and exit, default 0.5"),
    (
        "animate",
        "keyframes: [{property: x|y|scale|rotation|opacity|progress, keyframes: [{time, \
         value, easing: linear|ease|hold|expo_out|{cubic_bezier: [x1, y1, x2, y2]}}]}]",
    ),
    (
        "transform3d",
        "lays the element on a plane in perspective: {rotate_x (positive: top goes away), \
         rotate_y (positive: right goes away), rotate_z (clockwise), perspective: 1200 (small = \
         strong), z, \
         position: [x, y, z] pixels added to the place of a 3D object, which can also write it \
         directly, outside transform3d, back: element seen from behind, e.g. {type: card_back}, shadow: {opacity \
         0.45, blur 30, offset_y 24, follow_tilt true}, shine: moving gloss, default on a card}. \
         The 3D anims work without it",
    ),
];

pub(super) const ANIMS: &[(&str, &str)] = &[
    ("fade_in", "appears in 0.35 s"),
    (
        "pop",
        "grows in 0.35 s; easing: spring or back for a bounce",
    ),
    (
        "slide_in",
        "from: left|right|up|down, distance: pixels (100), in 0.35 s",
    ),
    (
        "shake",
        "a short jolt around `at` (scene time), distance: pixels (14)",
    ),
    ("float", "floats up and down forever"),
    ("pulse", "its size beats forever"),
    ("stamp", "falls and lands like a rubber stamp"),
    ("rotate_in", "arrives tilted"),
    ("draw_line", "a line or bar grows"),
    (
        "draw_along",
        "3D: a sweep, torus, lathe or mesh builds itself from one end to the other; duration (2), \
         easing: ease|linear",
    ),
    (
        "follow_path",
        "moves along path: [[x, y, z], ...], pixels from the element's place, at an even speed; \
         smooth (true: a curve through the points), closed, duration (2), easing: ease|linear. \
         Give it the path of a sweep to travel on it",
    ),
    (
        "swing_in",
        "3D: arrives turned and straightens up; from: degrees (-60), duration (0.6)",
    ),
    (
        "flip",
        "3D: half turn showing transform3d.back; axis: y|x, duration (0.9), amount: degrees (180), \
         easing: back|ease|linear. Two flips come back to the front",
    ),
    (
        "tilt",
        "3D: sways gently forever as if held in a hand; amount: degrees (8)",
    ),
    ("orbit", "3D: turns forever; speed: degrees per second (60)"),
    (
        "push_in",
        "3D: comes towards the camera; from_z (-600), to_z (0), duration (0.8)",
    ),
    (
        "follow_pointer",
        "3D: faces a point; target: {x, y} or [{time, x, y}], amount: degrees (18)",
    ),
    (
        "fade_out",
        "exit: fades in 0.25 s from `at`, or so as to end at the element's `until`",
    ),
    (
        "slide_out",
        "exit: leaves towards from: left|right|up|down, distance: pixels (100)",
    ),
    ("scale_out", "exit: shrinks while fading"),
    (
        "wipe_out",
        "exit: an edge sweeps the element away, starting on side from (left)",
    ),
];

pub(super) const ANIM_SETTINGS: &str = "every anim takes at, delay (seconds), speed and \
     duration. easing: emphasized_decelerate (default for entrances), emphasized_accelerate \
     (default for exits), expo_out, spring, back, ease, linear, or {cubic_bezier: [x1, y1, x2, \
     y2]}. One entrance and one exit per element at most";

pub(super) const PRIMITIVES: &[Primitive] = &[
    (
        "group",
        "container; type may be left out when there are children",
        &[
            (
                "layout",
                "free: each child at its own x, y. stack: one under the other, centred. grid: \
                 cols columns. row: variable widths. In packed layouts y anchors the first row; \
                 without y \
                 the whole block is centred",
            ),
            ("wrap", "row only: break at frame width, default true"),
            ("gap", "between children, default 40"),
            (
                "row_gap",
                "grid only, between rows, default: gap, 66 at most",
            ),
            ("cols", "grid only, default 2"),
            (
                "stagger",
                "packed layouts: seconds between the entrances of two children that have one \
                 and no at of their own, default 0.08; 0: all together",
            ),
            ("children", "elements or other groups"),
        ],
    ),
    (
        "text",
        "title or caption",
        &[
            ("text", "\\n starts a new line"),
            ("size", "default 0.08"),
            ("bold", "default true"),
            ("font", "another of Kadra's fonts"),
            ("align", "left, center, right: which side sits on x"),
        ],
    ),
    (
        "counter",
        "number rolling from `from` to `to`",
        &[
            ("from", "number"),
            ("to", "number"),
            ("decimals", "0 to 6"),
            ("prefix", "e.g. $"),
            ("suffix", "e.g. \" %\""),
            ("size", "default 0.2"),
            ("font", "another of Kadra's fonts"),
            ("count", "seconds, default 1.5"),
        ],
    ),
    (
        "image",
        "a picture of the project: a logo, a screenshot, a photo; transparent PNG welcome. Also \
         goes on a plane or in a phone",
        &[
            (
                "file",
                "an imported media, by its name or id, or the path of a file in the project folder",
            ),
            (
                "width",
                "default 0.4; alone, the picture keeps its proportions",
            ),
            ("height", "alone too"),
            ("radius", "rounds the corners"),
            (
                "fit",
                "when width and height are both given: contain (default) or cover",
            ),
        ],
    ),
    (
        "rect",
        "rectangle, bar of a chart, progress bar",
        &[
            ("width", "size"),
            ("height", "size"),
            ("radius", "corners"),
            ("stroke", "outline only, this thick"),
            ("grow", "up or right: how it draws"),
        ],
    ),
    (
        "circle",
        "disc, or ring with stroke",
        &[("radius", "size"), ("stroke", "thickness of the ring")],
    ),
    (
        "line",
        "decorative centred line, or a segment from (x, y) to (x2, y2)",
        &[
            ("width", "its length; with x2 and y2, its thickness"),
            ("thickness", "default 8 px"),
            ("x2", "end of a segment"),
            ("y2", "end of a segment"),
        ],
    ),
    (
        "chip",
        "pill with a status",
        &[
            ("text", "short"),
            ("ok", "true: green tick, false: red cross, absent: none"),
            ("size", "letters, default 46"),
        ],
    ),
    (
        "badge",
        "numbered step; the next badge at the same place replaces it",
        &[("number", "in the disc"), ("label", "short")],
    ),
    (
        "button",
        "pill button; in a phone, full width at the bottom of the screen",
        &[
            ("text", "short"),
            ("text_color", "colour"),
            ("size", "letters, default 56"),
            (
                "then",
                "what it becomes: a text, or {text, color, after: seconds after it appears}",
            ),
        ],
    ),
    (
        "card",
        "bank card",
        &[
            ("size", "auto fits text; large (780 wide), small (400) or a fixed width"),
            ("brand", "default: the theme's brand"),
            ("number_last4", "default 1234"),
            ("expiry", "default 12/29"),
            ("currency", "top right, e.g. USD"),
            ("label", "bottom left, e.g. CARTE VIRTUELLE"),
            (
                "logo",
                "a picture of the project (see image.file), in place of the brand",
            ),
        ],
    ),
    (
        "card_back",
        "back of a bank card, for transform3d.back",
        &[
            ("size", "default: the size of the front"),
            ("brand", "default: the theme's brand"),
            ("cvv", "true: hidden as dots, or a text"),
            ("label", "small line at the bottom"),
            (
                "logo",
                "a picture of the project (see image.file), in place of the brand",
            ),
        ],
    ),
    (
        "stamp",
        "framed rubber stamp; use with the stamp anim",
        &[("text", "\\n allowed"), ("size", "letters, default 92")],
    ),
    (
        "phone",
        "phone with successive screens, 560 × 1140 at scale 1",
        &[
            (
                "screens",
                "[{title, from, until, content: [elements]}]: each screen replaces the one \
                 before at `from`. Content is stacked under the title; buttons go to the bottom",
            ),
            ("brand", "small name at the top right"),
        ],
    ),
    (
        "field",
        "form field; the fields of a screen fill one after the other",
        &[
            ("label", "above the field"),
            ("value", "typed in it"),
            (
                "filled",
                "true, false, or when it fills (same format as at)",
            ),
        ],
    ),
    (
        "option",
        "choice with a radio button; only the last one selected stays so",
        &[
            ("name", "text"),
            ("letter", "in the coloured square"),
            ("selected", "true, or when (same format as at)"),
        ],
    ),
    (
        "list_row",
        "line of a list: an operation, an item",
        &[
            ("title", "text"),
            ("subtitle", "small text under it"),
            ("amount", "on the right"),
            ("amount_color", "colour"),
            ("initial", "letter in a disc on the left"),
            (
                "then",
                "what the amount becomes: a text or {text, color, after}",
            ),
        ],
    ),
    (
        "panel",
        "a value that matters, e.g. a balance",
        &[
            ("title", "small"),
            ("value", "large"),
            ("pill", "{text, color} at the top right"),
            ("dark", "default: true with a pill"),
        ],
    ),
    (
        "success",
        "green box with a tick; give it `at`",
        &[("text", "bold"), ("subtext", "smaller")],
    ),
    (
        "card3d",
        "real 3D bank card with thickness, light and shadow; same settings as card. Turn it \
         with transform3d and the 3D anims. Its back is a card_back, or transform3d.back",
        &[
            ("size", "large (780 wide), small (400) or a width"),
            ("brand", "default: the theme's brand"),
            ("number_last4", "default 1234"),
            ("expiry", "default 12/29"),
            ("currency", "top right, e.g. USD"),
            ("label", "bottom left, e.g. CARTE VIRTUELLE"),
            (
                "logo",
                "a picture of the project (see image.file), in place of the brand",
            ),
            ("thickness", "pixels, default 14 for a large card"),
            ("edge", "colour of the side"),
        ],
    ),
    (
        "phone3d",
        "real 3D phone; same settings as phone",
        &[
            ("screens", "see phone"),
            ("brand", "small name at the top right"),
            ("thickness", "pixels, default 52"),
            ("edge", "colour of the metal frame"),
        ],
    ),
    (
        "coin",
        "3D metal coin, gold unless given a color; spin it with the orbit or flip anims",
        &[
            ("text", "struck on it, 1 to 4 characters, e.g. €"),
            (
                "logo",
                "a picture of the project (see image.file), instead of text",
            ),
            ("size", "diameter, default 340"),
            ("thickness", "pixels, default a tenth of the size"),
            ("edge", "colour of the side"),
        ],
    ),
    (
        "plane",
        "thin 3D board carrying flat elements: a panel, a screenshot of an interface",
        &[
            ("width", "auto: at least 700, grows for text; explicit width stays fixed"),
            ("height", "auto: at least 440, grows for text; explicit height stays fixed"),
            ("radius", "corners, default 28"),
            (
                "children",
                "flat elements; their x and y are fractions of the board",
            ),
            ("thickness", "pixels, default 14"),
            ("edge", "colour of the side"),
        ],
    ),
    (
        "extrude_text",
        "thick 3D letters, for a short title",
        &[
            ("text", "\\n starts a new line"),
            ("size", "default 0.12"),
            ("font", "another of Kadra's fonts"),
            (
                "depth",
                "thickness of the letters, default a fifth of the size",
            ),
            ("finish", "see box; default matte"),
            ("edge", "colour of the side, default: a darker one"),
        ],
    ),
    (
        "box",
        "3D block. Like every 3D shape below, it takes a color (default accent) and a finish, and \
         can be used alone, in a scene3d or in an object",
        &[
            ("width", "default 300"),
            ("height", "default 300"),
            ("depth", "default 300"),
            ("bevel", "softened edges, pixels"),
            (
                "finish",
                "plastic (default), metal, matte, glass, light (bright by itself, no shadow)",
            ),
        ],
    ),
    (
        "sphere",
        "3D ball; a small one with finish light makes a glowing dot",
        &[("radius", "default 150"), ("finish", "see box")],
    ),
    (
        "cylinder",
        "3D pillar or disc, standing up",
        &[
            ("radius", "default 150"),
            ("height", "default 300"),
            ("bevel", "softened edges, pixels"),
            ("finish", "see box"),
        ],
    ),
    (
        "cone",
        "3D cone, tip up",
        &[
            ("radius", "of the base, default 150"),
            ("top", "radius of the top, default 0: a tip"),
            ("height", "default 300"),
            ("bevel", "softened edges, pixels"),
            ("finish", "see box"),
        ],
    ),
    (
        "torus",
        "3D ring facing the camera",
        &[
            ("radius", "to the middle of the tube, default 150"),
            ("thickness", "of the tube, default 0.4 × radius"),
            (
                "angle",
                "degrees, default 360; less: an arc from the top, clockwise",
            ),
            ("finish", "see box"),
        ],
    ),
    (
        "lathe",
        "3D shape turned on a vertical axis: vase, pawn, bottle, bowl",
        &[
            (
                "profile",
                "[[radius, y], ...] pixels, from top to bottom (y goes down), at most 500 points",
            ),
            ("smooth", "true: a curve through the points; default false"),
            ("angle", "degrees, default 360"),
            ("finish", "see box"),
        ],
    ),
    (
        "sweep",
        "3D shape drawn along a path: cable, tube, road, bridge, arrow shaft. Build it with the \
         draw_along anim",
        &[
            (
                "path",
                "[[x, y, z], ...] pixels from its centre: x right, y down, z towards the camera",
            ),
            ("radius", "round section, default 16"),
            ("width", "flat section, kept level like a road"),
            ("height", "thickness of the flat section, default 14"),
            (
                "profile",
                "any other section: [[across, down], ...] pixels, a closed outline",
            ),
            ("smooth", "default true: a curve through the points"),
            ("closed", "true: comes back to its start"),
            ("finish", "see box"),
        ],
    ),
    (
        "extrude",
        "any flat drawing made thick: a logo, an icon, an arrow, a letter of your own",
        &[
            (
                "path",
                "the d attribute of an SVG path, e.g. M0 0 L100 0 L50 80 Z",
            ),
            (
                "svg",
                "or a whole SVG drawing: its markup, or the path of an .svg file in the project \
                 folder. Each shape keeps its colour unless color is given; text must be outlines",
            ),
            ("size", "largest side, default 500"),
            ("depth", "thickness, default 0.14 × size"),
            ("finish", "see box"),
            ("edge", "colour of the side, default: a darker one"),
        ],
    ),
    (
        "mesh",
        "any 3D shape you compute yourself, when no other fits. Triangles show on both sides, so \
         their order does not matter; facets under 40 degrees are smoothed",
        &[
            (
                "positions",
                "[[x, y, z], ...]: x right, y down, z towards the camera; pixels, or any unit \
                 with size; at most 20000",
            ),
            (
                "indices",
                "[a, b, c, ...] or [[a, b, c], ...]: the points of each triangle, from 0",
            ),
            ("size", "largest side in pixels; also centres the shape"),
            ("finish", "see box"),
        ],
    ),
    (
        "object",
        "several 3D shapes assembled into one object of many colours: its anims, scale and \
         transform3d move them together. Place its parts with position: [x, y, z], pixels from its centre",
        &[("children", "3D shapes or other objects")],
    ),
    (
        "scene3d",
        "several 3D objects (card3d, phone3d, coin, plane, object and the 3D shapes, nothing \
         flat) seen by the same camera, hiding each other and casting shadows on the same \
         ground. Place them with x, y and transform3d.z, or position: [x, y, z] in pixels from \
         the centre. A single object does not need it",
        &[
            (
                "camera",
                "{distance: 2000 (smaller: closer), yaw (positive: from the right), pitch \
                 (positive: from above), x, y: point looked at (0.5), moves: [{type: dolly, to: \
                 distance} | {type: orbit, yaw, pitch: degrees travelled, or speed: degrees per \
                 second forever} | {type: pan, x, y: fractions travelled}, each with at (same \
                 format as elements) and duration (1.5)]}",
            ),
            (
                "ground",
                "{y: 0.75, opacity: 0.45, blur: 26}: where shadows fall; false: none. Best with \
                 a pitch of 10 or more",
            ),
            ("children", "the objects"),
        ],
    ),
];

/// Ce que Claude peut mettre dans une scène.
pub fn catalogue() -> Value {
    let list = |settings: &[(&str, &str)]| -> Value {
        settings
            .iter()
            .map(|(name, role)| (name.to_string(), json!(role)))
            .collect::<Map<_, _>>()
            .into()
    };

    let primitives: Map<String, Value> = PRIMITIVES
        .iter()
        .map(|(name, role, settings)| {
            let mut entry = json!({ "role": role });
            entry["settings"] = list(settings);
            (name.to_string(), entry)
        })
        .collect();

    let presets: Map<String, Value> = PRESETS
        .iter()
        .map(|(name, role, settings)| {
            let mut entry = json!({ "role": role });
            entry["settings"] = list(settings);
            (name.to_string(), entry)
        })
        .collect();

    json!({
        "sizes": "2 or less: fraction of the frame width; above: pixels of a frame whose short \
                  side is 1080",
        "scene": list(SCENE),
        "every_element": list(COMMON),
        "anims": list(ANIMS),
        "anim_settings": ANIM_SETTINGS,
        "primitives": primitives,
        "presets": presets,
        "theme": {
            "name": "saves the theme: give just this name next time",
            "brand": "written on cards and phones, default: name",
            "fonts": { "bold": "Poppins", "medium": "Poppins Medium" },
            "colors": "accent, text, on_accent, ink, muted, surface (phone screens), panel, \
                       bad, good, and any other name you want",
            "background": "same as the scene's",
            "card": "{from, to, chip}: colours, #rrggbb or [r, g, b]",
            "radius": "{card_ratio: 0.05, button: \"pill\" or pixels, panel: 24}"
        }
    })
}
