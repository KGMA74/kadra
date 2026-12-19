//! Scènes : une entrée et une sortie par élément, une emphase par scène.

use super::*;
use crate::scene::{AnimRole, Element};

pub(super) fn check(inputs: &Inputs) -> Vec<Issue> {
    let mut issues = Vec::new();

    for placed in inputs.scenes {
        let elements = placed.scene.root.tree();
        let during = |issue: Issue| issue.during(placed.start, placed.end).on(&placed.name);

        for element in &elements {
            let entrances = entrances(element);
            if entrances > 1 {
                issues.push(during(Issue::new(
                    IssueCode::TooManyEntrances,
                    format!(
                        "An element of scene \"{}\" ({}) enters with {entrances} animations. \
                         Keep a coordinated slide and fade if they read as one gesture. Otherwise \
                         simplify with update_scene.",
                        placed.name,
                        describe(element),
                    ),
                )));
            }

            let exits = count(element, AnimRole::Exit) + usize::from(element.exit.is_some());
            if exits > 1 {
                issues.push(during(Issue::new(
                    IssueCode::TooManyEntrances,
                    format!(
                        "An element of scene \"{}\" ({}) leaves with {exits} animations. \
                         Keep one exit (fade_out, slide_out, scale_out or wipe_out).",
                        placed.name,
                        describe(element),
                    ),
                )));
            }
        }

        let emphasis: Vec<&&Element> = elements
            .iter()
            .filter(|e| count(e, AnimRole::Emphasis) > 0)
            .collect();
        if emphasis.len() > 1 {
            let names: Vec<String> = emphasis.iter().map(|e| describe(e)).collect();
            issues.push(during(Issue::new(
                IssueCode::TooManyEmphasis,
                format!(
                    "Scene \"{}\" has {} elements with an emphasis (shake, float, stamp, \
                     pulse): {}. Keep it on the one key word only.",
                    placed.name,
                    emphasis.len(),
                    names.join(", "),
                ),
            )));
        }
    }

    issues
}

fn count(element: &Element, role: AnimRole) -> usize {
    element
        .anim
        .iter()
        .filter(|a| a.kind.role() == role)
        .count()
}

/// Animations d'entrée, y compris l'entrée simple (`enter`).
pub(super) fn entrances(element: &Element) -> usize {
    count(element, AnimRole::Entrance) + usize::from(element.enter.is_some())
}

/// Quelques mots pour retrouver l'élément : son type et son premier texte.
fn describe(element: &Element) -> String {
    let debug = format!("{:?}", element.shape);
    let variant = debug
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default();

    let mut kind = String::new();
    for (i, c) in variant.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            kind.push('_');
        }
        kind.extend(c.to_lowercase());
    }

    match element.shape.texts().find(|t| !t.trim().is_empty()) {
        Some(text) => format!("{kind} \"{}\"", text.replace('\n', " ")),
        None => kind,
    }
}
