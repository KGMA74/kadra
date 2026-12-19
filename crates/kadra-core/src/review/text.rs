//! Textes : polices, couleurs, taille, place à l'écran, contraste et chevauchements.
//!
//! La revue reprend les rectangles au repos des textes 2D, après placement du groupe.

use std::collections::BTreeSet;

use super::*;
use crate::model::{Clip, TextStyle, TrackKind, TrackRole};

pub(super) fn check(inputs: &Inputs) -> Vec<Issue> {
    let unit = unit(inputs.project);
    let texts = timeline_texts(inputs.project);
    let overlays = has_overlays(inputs.project);
    let mut issues = Vec::new();

    issues.extend(fonts(inputs, &texts));
    issues.extend(accents(inputs, &texts));

    for (clip, style, role) in &texts {
        let span = (clip.start, clip.end());
        let at = |issue: Issue| issue.during(span.0, span.1).on(clip.id.to_string());
        let what = quoted(&style.content);

        if style.size < inputs.limits.min_text_px * unit {
            issues.push(at(Issue::new(
                IssueCode::TextTooSmall,
                format!(
                    "Text {what} is {:.0} px: under {:.0} px it is hard to read on a phone. \
                     Raise its size (update_text size).",
                    style.size,
                    inputs.limits.min_text_px * unit
                ),
            )));
        }

        let place = Place::of(inputs.project, style);
        let covered =
            place.bottom > inputs.limits.safe_bottom || place.right > inputs.limits.safe_right;
        if crosses_frame(inputs.project, style) {
            issues.push(at(Issue::new(
                IssueCode::TextOutsideFrame,
                format!("Text {what} crosses the frame edge. Move it inward or reduce its size."),
            )));
        } else if overlays && covered {
            let side = if place.bottom > inputs.limits.safe_bottom {
                "bottom overlay area"
            } else {
                "right overlay area"
            };
            issues.push(at(Issue::new(
                IssueCode::OutsideSafeZone,
                format!(
                    "Text {what} reaches the {side} of the picture, possibly under the Shorts, TikTok \
                     and Reels buttons. Move it (update_text y, x){}.",
                    if *role == TrackRole::Captions {
                        " or restyle the captions higher, y 0.62 to 0.72"
                    } else {
                        ""
                    }
                ),
            )));
        }

        if let Some((ratio, against)) = contrast(inputs, clip, style, unit) {
            let needed = if style.size >= inputs.limits.large_text_px * unit {
                inputs.limits.large_contrast
            } else {
                inputs.limits.min_contrast
            };
            if ratio < needed {
                issues.push(at(Issue::new(
                    IssueCode::LowContrast,
                    format!(
                        "Text {what} has a contrast of {ratio:.1}:1 against {against} (at least \
                         {needed}:1). Add an outline or a background box, or change its color."
                    ),
                )));
            }
        }
    }

    let boxes: Vec<_> = inputs
        .scenes
        .iter()
        .map(|placed| {
            crate::scene::text_boxes(&placed.scene, inputs.project.width, inputs.project.height)
        })
        .collect();
    issues.extend(overlaps(inputs, &texts, &boxes));
    issues.extend(scene_texts(inputs, &boxes));
    issues
}

/// Une destination explicite prime sur le format.
fn has_overlays(project: &Project) -> bool {
    match project.publish.destination.as_deref() {
        Some(name) => matches!(name, "shorts" | "tiktok" | "reels"),
        None => project.height > project.width,
    }
}

/// Pixels du projet pour un pixel sur le petit côté de référence.
fn unit(project: &Project) -> f64 {
    f64::from(project.width.min(project.height)) / 1080.0
}

type Text<'a> = (&'a Clip, &'a TextStyle, TrackRole);

/// Au moins un texte visible a-t-il un fond dont le contraste reste inconnu ?
pub(super) fn missing_backdrop(inputs: &Inputs) -> bool {
    timeline_texts(inputs.project)
        .iter()
        .any(|(clip, style, _)| contrast(inputs, clip, style, unit(inputs.project)).is_none())
}

/// Textes affichés : pistes de texte visibles.
fn timeline_texts(project: &Project) -> Vec<Text<'_>> {
    project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Text && !t.muted)
        .flat_map(|t| {
            t.clips
                .iter()
                .filter_map(move |c| Some((c, c.text.as_ref()?, t.role)))
        })
        .filter(|(_, style, _)| !style.content.trim().is_empty())
        .collect()
}

fn quoted(content: &str) -> String {
    let flat: String = content.replace(['\n', '*'], " ");
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = flat.chars().take(40).collect();
    if short.len() < flat.len() {
        format!("\"{short}…\"")
    } else {
        format!("\"{short}\"")
    }
}

fn caption_width(style: &TextStyle, line: &str) -> f64 {
    let shown = line.replace('*', "");
    crate::scene::caption_width(&style.font, style.size, &shown)
        .unwrap_or_else(|| shown.chars().count() as f64 * style.size * 0.55)
}

/// Le mode ASS WrapStyle 2 conserve les retours explicites. Une largeur estimée
/// pour une police système ne permet pas de confirmer une sortie du cadre.
fn crosses_frame(project: &Project, style: &TextStyle) -> bool {
    // Le texte est centré sur son ancre, même sans métriques locales.
    if [style.x, style.y].iter().any(|&v| v <= 0.0 || v >= 1.0) {
        return !style.content.trim().is_empty();
    }
    let text = style.content.replace('*', "");
    let Some([left, top, right, bottom]) =
        crate::scene::caption_bounds(&style.font, style.size, &text)
    else {
        return false;
    };
    let (w, h) = (f64::from(project.width), f64::from(project.height));
    let (x, y) = (style.x * w, style.y * h);
    x + left < 0.0 || x + right > w || y + top < 0.0 || y + bottom > h
}

/// Boîte approchée d'un texte, en fractions de l'image.
pub(super) struct Place {
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) top: f64,
    pub(super) bottom: f64,
}

impl Place {
    pub(super) fn of(project: &Project, style: &TextStyle) -> Self {
        let (w, h) = (f64::from(project.width), f64::from(project.height));
        let lines: Vec<&str> = style.content.lines().collect();
        // Les astérisques ne marquent que les mots en couleur : ils ne s'affichent pas.
        let longest = lines
            .iter()
            .map(|line| caption_width(style, line))
            .fold(0.0, f64::max);

        // Une ligne trop longue passe à la ligne : 90 % de la largeur au plus.
        let width = longest.min(w * 0.9);
        let wrapped = (longest / (w * 0.9)).ceil().max(1.0);
        let height = lines.len().max(1) as f64 * wrapped * style.size * 1.25;

        Self {
            left: style.x - width / w / 2.0,
            right: style.x + width / w / 2.0,
            top: style.y - height / h / 2.0,
            bottom: style.y + height / h / 2.0,
        }
    }

    fn meets(&self, other: &Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

/// Contraste du texte et ce contre quoi il est mesuré.
fn contrast(
    inputs: &Inputs,
    clip: &Clip,
    style: &TextStyle,
    unit: f64,
) -> Option<(f64, &'static str)> {
    let ink = luminance(&style.color)?;

    if style.outline >= 2.0 * unit {
        return Some((ratio(ink, luminance(&style.outline_color)?), "its outline"));
    }

    let box_color = style.background.as_deref().filter(|b| opacity(b) >= 0.6);
    if let Some(background) = box_color {
        return Some((ratio(ink, luminance(background)?), "its background box"));
    }

    let behind = inputs.measures.behind.get(&clip.id)?;
    Some((ratio(ink, *behind), "the picture behind it"))
}

fn fonts(inputs: &Inputs, texts: &[Text]) -> Vec<Issue> {
    let mut families = BTreeSet::new();
    families.extend(texts.iter().map(|(_, style, _)| family(&style.font)));

    for placed in inputs.scenes {
        let fonts = &placed.scene.theme.fonts;
        families.insert(family(&fonts.bold));
        families.insert(family(&fonts.medium));
        walk(&placed.value, &mut |object| {
            if let Some(Value::String(font)) = object.get("font") {
                families.insert(family(font));
            }
        });
    }

    if families.len() <= inputs.limits.max_families {
        return Vec::new();
    }

    let list: Vec<&str> = families.iter().map(String::as_str).collect();
    vec![Issue::new(
        IssueCode::TooManyFonts,
        format!(
            "The video uses {} type families ({}). Keep two at most, captions included: \
             set the same font on texts and captions, and on the scene theme.",
            families.len(),
            list.join(", ")
        ),
    )]
}

/// Famille d'une police : « Poppins-Bold » et « Poppins-Medium » sont la même.
pub(super) fn family(font: &str) -> String {
    let name = font.split('-').next().unwrap_or(font).trim().to_lowercase();
    let weights = [
        " bold",
        " medium",
        " black",
        " light",
        " regular",
        " semibold",
    ];

    weights.iter().fold(name, |name, weight| {
        name.trim_end_matches(weight).to_string()
    })
}

fn accents(inputs: &Inputs, texts: &[Text]) -> Vec<Issue> {
    let theme: Vec<[u8; 3]> = inputs
        .scenes
        .iter()
        .flat_map(|p| p.scene.theme.colors.values())
        .filter_map(|c| rgb(c))
        .collect();

    let mut used: Vec<[u8; 3]> = Vec::new();
    let mut add = |color: &str| {
        let Some(color) = rgb(color) else {
            return;
        };

        let known = |c: &[u8; 3]| distance(*c, color) < 40.0;
        if saturated(color) && !theme.iter().any(known) && !used.iter().any(known) {
            used.push(color);
        }
    };

    for (_, style, _) in texts {
        add(&style.color);
        let highlighted =
            style.content.contains('*') || style.animation == crate::model::Animation::Highlight;
        if highlighted {
            add(&style.highlight_color);
        }
    }

    for placed in inputs.scenes {
        walk(&placed.value, &mut |object| {
            for (key, value) in object {
                if let (true, Value::String(color)) = (key.contains("color"), value) {
                    add(color);
                }
            }
        });
    }

    if used.len() <= inputs.limits.max_accents {
        return Vec::new();
    }

    let list: Vec<String> = used
        .iter()
        .map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
        .collect();
    vec![Issue::new(
        IssueCode::TooManyAccents,
        format!(
            "{} saturated colors outside the theme ({}). Keep one accent color, for the most \
             important word, and use the theme's named colors.",
            used.len(),
            list.join(", ")
        ),
    )]
}

fn overlaps(inputs: &Inputs, texts: &[Text], boxes: &[Vec<crate::scene::TextBox>]) -> Vec<Issue> {
    let mut issues = Vec::new();

    for (i, (a, style_a, _)) in texts.iter().enumerate() {
        for (b, style_b, _) in &texts[i + 1..] {
            let (start, end) = (a.start.max(b.start), a.end().min(b.end()));
            if end - start < 0.1 {
                continue;
            }

            if Place::of(inputs.project, style_a).meets(&Place::of(inputs.project, style_b)) {
                issues.push(
                    Issue::new(
                        IssueCode::TextOverlap,
                        format!(
                            "Texts {} and {} may overlap. Move one \
                             (update_text y) or shorten it.",
                            quoted(&style_a.content),
                            quoted(&style_b.content)
                        ),
                    )
                    .during(start, end)
                    .on(a.id.to_string()),
                );
            }
        }

        // Un sous-titre ne passe pas sur un texte de scène placé au même endroit.
        for (placed, bounds) in inputs.scenes.iter().zip(boxes) {
            let (start, end) = (a.start.max(placed.start), a.end().min(placed.end));
            if end - start < 0.1 {
                continue;
            }

            let place = Place::of(inputs.project, style_a);
            let hit = bounds
                .iter()
                .find(|b| {
                    place.meets(&Place {
                        left: b.x - b.width / 2.0,
                        right: b.x + b.width / 2.0,
                        top: b.y - b.height / 2.0,
                        bottom: b.y + b.height / 2.0,
                    })
                })
                .map(|b| b.text.clone())
                .or_else(|| {
                    let mut hit = None;
                    walk(&placed.value, &mut |object| {
                        if hit.is_some() {
                            return;
                        }
                        if let (Some(y), Some(text)) =
                            (object.get("y").and_then(Value::as_f64), text_of(object))
                        {
                            if y > place.top - 0.03
                                && y < place.bottom + 0.03
                                && !bounds.iter().any(|b| b.text == text)
                            {
                                hit = Some(text);
                            }
                        }
                    });
                    hit
                });

            if let Some(text) = hit {
                issues.push(
                    Issue::new(
                        IssueCode::TextOverlap,
                        format!(
                            "Text {} may cover \"{text}\" in scene \"{}\". Move the caption \
                             (add_captions avoid_overlap, or a style with another y) or hide \
                             captions during the scene.",
                            quoted(&style_a.content),
                            placed.name
                        ),
                    )
                    .during(start, end)
                    .on(a.id.to_string()),
                );
            }
        }
    }

    issues
}

/// Textes de scène trop petits ou sous l'interface des applications.
fn scene_texts(inputs: &Inputs, boxes: &[Vec<crate::scene::TextBox>]) -> Vec<Issue> {
    let Limits {
        min_text_px: min,
        safe_bottom,
        safe_right,
        ..
    } = *inputs.limits;
    let mut issues = Vec::new();
    let unit = unit(inputs.project);
    let min = min * unit;
    let width = f64::from(inputs.project.width);

    for (placed, bounds) in inputs.scenes.iter().zip(boxes) {
        for detail in
            crate::scene::overflows(&placed.scene, inputs.project.width, inputs.project.height)
        {
            issues.push(
                Issue::new(
                    IssueCode::SceneTextOverflow,
                    format!("In scene {:?}: {detail}", placed.name),
                )
                .during(placed.start, placed.end)
                .on(placed.clip_id.to_string()),
            );
        }
        for text in
            crate::scene::occlusions(&placed.scene, inputs.project.width, inputs.project.height)
        {
            issues.push(
                Issue::new(
                    IssueCode::SceneTextOccluded,
                    format!(
                        "A closer 3D object may hide {text:?} in {:?}. Check the projection.",
                        placed.name
                    ),
                )
                .during(placed.start, placed.end)
                .on(placed.clip_id.to_string()),
            );
        }
        let mut small = Vec::new();
        let mut low = Vec::new();

        walk(&placed.value, &mut |object| {
            let Some(text) = text_of(object) else {
                return;
            };

            if let Some(size) = object.get("size").and_then(Value::as_f64) {
                // Comme au dessin : 2 ou moins, une fraction de la largeur de l'image.
                let size = if size.abs() <= 2.0 {
                    size * width
                } else {
                    size
                };
                if size < min {
                    small.push(format!("\"{text}\" ({size:.0} px)"));
                }
            }

            let past = |axis: &str, limit: f64| {
                object
                    .get(axis)
                    .and_then(Value::as_f64)
                    .is_some_and(|v| v > limit)
            };
            if !bounds.iter().any(|b| b.text == text)
                && has_overlays(inputs.project)
                && (past("y", safe_bottom) || past("x", safe_right))
            {
                low.push(format!("\"{text}\""));
            }
        });

        if has_overlays(inputs.project) {
            for b in bounds {
                if b.y > safe_bottom || b.x > safe_right {
                    let label = format!("\"{}\"", b.text);
                    if !low.contains(&label) {
                        low.push(label);
                    }
                }
            }
        }
        let during = |issue: Issue| issue.during(placed.start, placed.end).on(&placed.name);
        if !small.is_empty() {
            issues.push(during(Issue::new(
                IssueCode::TextTooSmall,
                format!(
                    "In scene \"{}\", {} under {min:.0} px: raise the size with \
                     update_scene.",
                    placed.name,
                    small.join(", ")
                ),
            )));
        }
        if !low.is_empty() {
            issues.push(during(Issue::new(
                IssueCode::OutsideSafeZone,
                format!(
                    "In scene \"{}\", {} may sit under app buttons: \
                     check y below {safe_bottom} and x below {safe_right}.",
                    placed.name,
                    low.join(", ")
                ),
            )));
        }

        if let Some((ratio, text)) = scene_contrast(&placed.scene, &placed.value) {
            let needed = inputs.limits.min_contrast;
            if ratio < needed {
                issues.push(during(Issue::new(
                    IssueCode::LowContrast,
                    format!(
                        "Scene \"{}\": \"{text}\" has a contrast of {ratio:.1}:1 against the \
                         scene's background (at least {needed}:1). Change its color or the \
                         theme colors.",
                        placed.name
                    ),
                )));
            }
        }
    }

    issues
}

/// Le pire contraste des textes posés à même le fond de la scène, chacun dans sa couleur
/// (celle du thème s'il n'en donne pas), et le texte en cause.
fn scene_contrast(scene: &Scene, value: &Value) -> Option<(f64, String)> {
    if scene.is_transparent() {
        return None;
    }

    let pixels = scene.background.pixels(&scene.theme, 9, 16).ok()??;
    let count = (pixels.len() / 4).max(1) as f64;
    let behind = pixels
        .chunks_exact(4)
        .map(|p| channels_luminance(p[0], p[1], p[2]))
        .sum::<f64>()
        / count;

    let mut worst: Option<(f64, String)> = None;
    walk(value, &mut |object| {
        if object.get("type").and_then(Value::as_str) != Some("text") {
            return;
        }
        let Some(text) = text_of(object) else {
            return;
        };
        let name = object
            .get("color")
            .and_then(Value::as_str)
            .unwrap_or("text");
        let Ok(color) = scene.theme.color(name) else {
            return;
        };

        let ratio = ratio(channels_luminance(color[0], color[1], color[2]), behind);
        if worst.as_ref().is_none_or(|(w, _)| ratio < *w) {
            worst = Some((ratio, text));
        }
    });
    worst
}

/// Texte affiché par un objet d'une scène.
fn text_of(object: &serde_json::Map<String, Value>) -> Option<String> {
    ["text", "label", "title", "name"]
        .iter()
        .find_map(|key| object.get(*key)?.as_str())
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.replace('\n', " "))
}

/// Tous les objets d'une description JSON.
pub(super) fn walk(value: &Value, visit: &mut impl FnMut(&serde_json::Map<String, Value>)) {
    match value {
        Value::Object(object) => {
            visit(object);
            object.values().for_each(|v| walk(v, visit));
        }
        Value::Array(items) => items.iter().for_each(|v| walk(v, visit)),
        _ => {}
    }
}

/// `#RRGGBB` ou `#RRGGBBAA`.
pub(super) fn rgb(color: &str) -> Option<[u8; 3]> {
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }

    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

fn opacity(color: &str) -> f64 {
    let hex = color.trim_start_matches('#');
    hex.get(6..8)
        .and_then(|a| u8::from_str_radix(a, 16).ok())
        .map_or(1.0, |a| f64::from(a) / 255.0)
}

fn saturated([r, g, b]: [u8; 3]) -> bool {
    let max = f64::from(r.max(g).max(b));
    let min = f64::from(r.min(g).min(b));
    max > 90.0 && (max - min) / max > 0.45
}

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (f64::from(*x) - f64::from(y)).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Luminance relative WCAG d'une couleur `#RRGGBB`.
pub(super) fn luminance(color: &str) -> Option<f64> {
    let [r, g, b] = rgb(color)?;
    Some(channels_luminance(r, g, b))
}

pub(super) fn channels_luminance(r: u8, g: u8, b: u8) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };

    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// Rapport de contraste WCAG entre deux luminances.
pub(super) fn ratio(a: f64, b: f64) -> f64 {
    let (light, dark) = if a > b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}

#[test]
fn caption_metrics_against_estimate() {
    let lines = [
        "Il lit ici.",
        "*WWW*, mode d’emploi",
        "Maman, on y va ?",
        "L’île est là.",
        "À midi pile",
        "Ça coûte 19,90 €",
        "Où est le *Wi-Fi* ?",
        "Un, deux… trois !",
        "VIVRE EN VILLE",
        "Tout a changé.",
        "J’ai *déjà* vu ça.",
        "Le 11/11 à 11 h 11",
        "On recommence ?",
        "Zoom sur *Mumbai*",
        "Milieu de la nuit",
        "Plus vite, *maintenant* !",
        "C’est la fin.",
        "W comme wagon",
        "Il suffit d’un clic.",
        "MERCI À TOUS !",
    ];
    let widths = lines.map(|line| {
        let shown = line.replace('*', "");
        let style = TextStyle {
            font: "Poppins".into(),
            size: 40.0,
            ..Default::default()
        };
        let measured = caption_width(&style, line);
        let estimate = shown.chars().count() as f64 * 22.0;
        let fallback = TextStyle {
            font: "Arial".into(),
            ..style
        };
        assert!((caption_width(&fallback, line) - estimate).abs() < 0.001);
        format!("{line} {measured:.1} {:+.1}", measured - estimate)
    });
    insta::assert_snapshot!(widths.join("\n"));
}
