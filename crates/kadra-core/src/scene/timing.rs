//! Instants d'une scène : en secondes, ou calés sur un mot de la voix.

use serde::{Deserialize, Serialize};

use super::{AnimRole, Element, Layout, Scene, Shape, MAX_DURATION};
use crate::{speech::normalize, transcribe::Word, Error, Result};

/// Un mot commence rarement pile au début de la scène.
const MARGIN: f64 = 0.15;

/// Temps laissé après le dernier évènement quand la scène ne dit pas sa durée.
const REST: f32 = 2.5;

/// Écart entre deux champs d'un formulaire qui se remplit.
const FIELD_STEP: f32 = 0.5;

/// Écart entre les entrées de deux éléments voisins d'une pile ou d'une grille.
const STAGGER: f32 = 0.08;

/// Instant de la scène. Un mot devient des secondes dans `Scene::settle`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum At {
    Seconds(f32),
    Word(Cue),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub word: String,
    #[serde(default)]
    pub offset: f32,
}

/// Réglage qui vaut toujours, jamais, ou à partir d'un instant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Switch {
    Flag(bool),
    From(At),
}

/// Ce que dit la voix autour de la scène.
#[derive(Debug, Clone, Copy, Default)]
pub struct Voice<'a> {
    /// En temps de la timeline.
    pub words: &'a [Word],

    /// Place de la scène sur la timeline ; inconnue, aucun mot ne peut être cherché.
    pub start: Option<f64>,
}

/// Mot entendu et son instant dans la scène.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Heard {
    pub word: String,
    pub at: f32,
}

impl At {
    pub fn seconds(&self) -> f32 {
        match self {
            Self::Seconds(seconds) => *seconds,
            Self::Word(_) => 0.0,
        }
    }
}

impl Switch {
    pub fn is_on(&self, t: f32) -> bool {
        match self {
            Self::Flag(on) => *on,
            Self::From(at) => t >= at.seconds(),
        }
    }
}

impl Element {
    pub fn start(&self) -> f32 {
        self.at.as_ref().map_or(0.0, At::seconds)
    }
}

impl Voice<'_> {
    /// Premier endroit de la scène où l'expression est dite. Le mot exact passe avant un
    /// mot qui commence pareil : « un » avant « une ».
    fn find(&self, expression: &str) -> Result<f32> {
        let Some(start) = self.start else {
            return Err(Error::invalid(
                "donne start, la place de la scène sur la timeline, pour la caler sur des mots",
            ));
        };

        let wanted: Vec<String> = expression
            .split_whitespace()
            .map(normalize)
            .filter(|w| !w.is_empty())
            .collect();
        let end = start + f64::from(MAX_DURATION);
        let said: Vec<(f64, String)> = self
            .words
            .iter()
            .filter(|w| w.start >= start - MARGIN && w.start < end)
            .map(|w| (w.start, normalize(&w.text)))
            .filter(|(_, text)| !text.is_empty())
            .collect();

        let place = |last_matches: fn(&str, &str) -> bool| {
            let (last, first) = wanted.split_last()?;
            said.windows(wanted.len())
                .find(|run| {
                    let exact = first.iter().zip(run.iter()).all(|(a, b)| *a == b.1);
                    exact && last_matches(&run[run.len() - 1].1, last)
                })
                .map(|run| run[0].0)
        };

        place(|said, wanted| said == wanted)
            .or_else(|| place(|said, wanted| said.starts_with(wanted)))
            .map(|time| (time - start).max(0.0) as f32)
            .ok_or_else(|| {
                Error::invalid(format!(
                    "« {expression} » n'est pas dit pendant la scène (voir get_transcript)"
                ))
            })
    }
}

/// Passe en secondes tous les instants de la scène.
struct Clock<'a> {
    voice: Voice<'a>,
    heard: Vec<Heard>,

    /// Dernier évènement rencontré.
    last: f32,
}

impl Clock<'_> {
    fn settle(&mut self, at: &mut At) -> Result<f32> {
        if let At::Word(cue) = at {
            let time = (self.voice.find(&cue.word)? + cue.offset).max(0.0);
            self.heard.push(Heard {
                word: cue.word.clone(),
                at: (time * 100.0).round() / 100.0,
            });
            *at = At::Seconds(time);
        }

        let time = at.seconds();
        if !time.is_finite() {
            return Err(Error::invalid("une valeur de la scène n'est pas un nombre"));
        }

        self.last = self.last.max(time);
        Ok(time)
    }

    fn settle_switch(&mut self, switch: &mut Switch) -> Result<()> {
        match switch {
            Switch::From(at) => self.settle(at).map(|_| ()),
            Switch::Flag(_) => Ok(()),
        }
    }

    /// `base` : arrivée de ce qui contient l'élément ; il ne peut pas venir avant.
    fn element(&mut self, element: &mut Element, base: f32) -> Result<()> {
        let wanted = match &mut element.at {
            Some(at) => self.settle(at)?,
            None => base,
        };
        let start = wanted.max(base) + element.delay.max(0.0);
        element.at = Some(At::Seconds(start));
        self.last = self.last.max(start);

        if let Some(until) = &mut element.until {
            self.settle(until)?;
        }

        for anim in &mut element.anim {
            let begin = match &mut anim.at {
                Some(at) => self.settle(at)?,
                None => start,
            };
            let length = anim.length();
            if length.is_finite() && length > 0.0 {
                self.last = self.last.max(begin + length);
            }
        }

        match &mut element.shape {
            Shape::Group {
                layout,
                children,
                stagger,
                ..
            } => {
                if *layout == Layout::Free {
                    self.children(children, start)?;
                    replace_badges(children);
                } else {
                    self.staggered(children, start, stagger.unwrap_or(STAGGER))?;
                }
            }

            Shape::Solid { front, back, .. } => {
                self.element(front, start)?;
                if let Some(back) = back {
                    self.element(back, start)?;
                }
            }

            Shape::Board { children, .. } | Shape::Object { children } => {
                self.children(children, start)?;
            }

            Shape::Scene3d {
                camera, children, ..
            } => {
                for step in &mut camera.moves {
                    let begin = match &mut step.at {
                        Some(at) => self.settle(at)?,
                        None => start,
                    };
                    self.last = self.last.max(begin + step.duration.max(0.0));
                }
                self.children(children, start)?;
            }

            Shape::Phone { screens, .. } => {
                let mut from = start;
                for screen in screens {
                    if let Some(at) = &mut screen.from {
                        from = self.settle(at)?.max(start);
                    }
                    screen.from = Some(At::Seconds(from));
                    self.screen(&mut screen.content, from)?;

                    // Sans `from`, l'écran suivant vient quand celui-ci s'en va.
                    if let Some(at) = &mut screen.until {
                        from = self.settle(at)?;
                    }
                }
            }

            Shape::Option { selected, .. } => self.settle_switch(selected)?,
            Shape::Field {
                filled: Some(filled),
                ..
            } => self.settle_switch(filled)?,

            Shape::Button {
                then: Some(then), ..
            }
            | Shape::ListRow {
                then: Some(then), ..
            } => self.last = self.last.max(start + then.after),

            _ => {}
        }

        // Le dos fait partie de l'élément : il a le même début.
        let back = element.transform3d.as_mut().and_then(|t| t.back.as_mut());
        back.map_or(Ok(()), |back| self.element(back, start))
    }

    /// Dans un écran, un encart de réussite sans instant vient après le reste.
    fn screen(&mut self, content: &mut [Element], from: f32) -> Result<()> {
        let before = std::mem::replace(&mut self.last, from);
        let is_late = |e: &Element| matches!(e.shape, Shape::Success { .. }) && e.at.is_none();
        let late: Vec<bool> = content.iter().map(is_late).collect();
        self.children(content, from)?;

        for (element, _) in content.iter_mut().zip(late).filter(|(_, late)| *late) {
            element.at = Some(At::Seconds(self.last + FIELD_STEP));
        }
        self.last = self.last.max(before);
        Ok(())
    }

    /// Dans une pile ou une grille, les éléments qui entrent sans instant à eux entrent l'un
    /// après l'autre, `step` secondes d'écart : l'œil suit l'ordre de lecture.
    fn staggered(&mut self, children: &mut [Element], base: f32, step: f32) -> Result<()> {
        let step = step.clamp(0.0, 1.0);
        let mut turn = 0.0;

        for child in children.iter_mut() {
            let enters = child.enter.is_some()
                || child
                    .anim
                    .iter()
                    .any(|a| a.kind.role() == AnimRole::Entrance);
            if enters && child.at.is_none() {
                self.element(child, base + turn * step)?;
                turn += 1.0;
            } else {
                self.element(child, base)?;
            }
        }

        fill_fields(children, &mut self.last);
        Ok(())
    }

    fn children(&mut self, children: &mut [Element], base: f32) -> Result<()> {
        for child in children.iter_mut() {
            self.element(child, base)?;
        }

        fill_fields(children, &mut self.last);
        Ok(())
    }
}

/// Les champs d'un formulaire se remplissent l'un après l'autre.
fn fill_fields(children: &mut [Element], last: &mut f32) {
    let mut turn = 1.0;
    for child in children {
        let start = child.start();
        if let Shape::Field { filled, .. } = &mut child.shape {
            if filled.is_none() {
                let at = start + turn * FIELD_STEP;
                *filled = Some(Switch::From(At::Seconds(at)));
                *last = last.max(at);
                turn += 1.0;
            }
        }
    }
}

/// Une étape numérotée remplace celle d'avant au même endroit.
fn replace_badges(children: &mut [Element]) {
    let is_badge = |e: &Element| matches!(e.shape, Shape::Badge { .. });

    for i in 0..children.len() {
        if !is_badge(&children[i]) || children[i].until.is_some() {
            continue;
        }

        let (place, start) = ((children[i].x, children[i].y), children[i].start());
        let next = children[i + 1..]
            .iter()
            .filter(|e| is_badge(e) && (e.x, e.y) == place && e.start() > start)
            .map(Element::start)
            .reduce(f32::min);
        children[i].until = next.map(At::Seconds);
    }
}

impl Scene {
    /// Cale les instants sur la voix et fixe la durée. Retourne les mots trouvés.
    pub fn settle(&mut self, voice: Voice) -> Result<Vec<Heard>> {
        let mut clock = Clock {
            voice,
            heard: Vec::new(),
            last: 0.0,
        };

        clock.element(&mut self.root, 0.0)?;
        self.duration
            .get_or_insert((clock.last + REST).min(MAX_DURATION));

        Ok(clock.heard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(text: &str) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, word)| Word {
                start: 10.0 + i as f64,
                end: 10.5 + i as f64,
                text: word.into(),
            })
            .collect()
    }

    fn children(scene: &Scene) -> &[Element] {
        match &scene.root.shape {
            Shape::Group { children, .. } => children,
            _ => panic!("la racine est un groupe"),
        }
    }

    #[test]
    fn words_trigger_elements() {
        let said = words("Une carte. Un, recharge avec Orange Money, sans frais cachés !");
        let voice = Voice {
            words: &said,
            start: Some(10.0),
        };

        assert_eq!(voice.find("un").unwrap(), 2.0);
        assert_eq!(voice.find("CART").unwrap(), 1.0);
        assert_eq!(voice.find("orange money").unwrap(), 5.0);
        assert_eq!(voice.find("frais cach").unwrap(), 8.0);
        assert!(voice.find("banque").is_err());
        assert!(voice.find("?!").is_err());

        // Ce qui est dit avant la scène ne compte pas.
        let later = Voice {
            start: Some(11.5),
            ..voice
        };
        assert!(later.find("une").is_err());
        assert!(Voice::default().find("un").is_err());

        let mut scene = Scene::read(json!({ "children": [
            { "type": "text", "text": "a", "at": { "word": "orange", "offset": -0.25 } },
            { "type": "text", "text": "b", "at": 1, "until": { "word": "frais" }, "delay": 0.5 }
        ]}))
        .unwrap();
        let heard = scene.settle(voice).unwrap();

        assert_eq!(
            heard.iter().map(|h| h.at).collect::<Vec<_>>(),
            vec![4.75, 8.0]
        );
        assert_eq!(children(&scene)[0].start(), 4.75);
        assert_eq!(children(&scene)[1].start(), 1.5);
        assert_eq!(scene.duration, Some(10.5));
    }

    #[test]
    fn screens_fields_and_badges_follow_each_other() {
        let mut scene = Scene::read(json!({ "children": [
            { "type": "badge", "number": 1, "label": "Un", "y": 0.1 },
            { "type": "badge", "number": 2, "label": "Deux", "y": 0.1, "at": 3 },
            { "type": "phone", "screens": [
                { "until": 3, "content": [
                    { "type": "field", "label": "Nom", "value": "Awa" },
                    { "type": "field", "label": "Ville", "value": "Bobo" }
                ]},
                { "content": [{ "type": "button", "text": "Payer", "then": "Payé" }] }
            ]}
        ]}))
        .unwrap();
        scene.settle(Voice::default()).unwrap();

        let all = children(&scene);
        assert!(all[0].pose(2.9).is_some() && all[0].pose(3.0).is_none());
        assert!(all[1].pose(3.0).is_some());

        let Shape::Phone { screens, .. } = &all[2].shape else {
            panic!("un téléphone");
        };
        assert_eq!(screens[1].content[0].start(), 3.0);

        let filled = |i: usize, t: f32| match &screens[0].content[i].shape {
            Shape::Field {
                filled: Some(filled),
                ..
            } => filled.is_on(t),
            _ => false,
        };
        assert!(filled(0, 0.5) && !filled(1, 0.9) && filled(1, 1.0));
    }
}
