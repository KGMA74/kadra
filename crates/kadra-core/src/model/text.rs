//! Style des textes.

use serde::{Deserialize, Serialize};

use crate::{align, fonts, transcribe::Word, Error, Result};

/// Animation d'un texte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Animation {
    #[default]
    None,

    /// Grossit en rebondissant.
    Pop,

    /// Monte en apparaissant.
    Slide,

    /// Le mot prononcé change de couleur.
    Highlight,

    /// Un mot à la fois.
    Word,

    /// Les mots s'ajoutent un à un.
    Reveal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub content: String,

    /// Taille en pixels du canevas du projet.
    pub size: f64,

    /// `#RRGGBB`.
    pub color: String,

    /// `#RRGGBB` ou `#RRGGBBAA`.
    pub background: Option<String>,

    /// Épaisseur du contour en pixels.
    pub outline: f64,
    pub outline_color: String,

    /// Centre du texte, en fraction (0..1) du canevas.
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub animation: Animation,

    /// Couleur du mot prononcé et des mots entre astérisques.
    #[serde(default = "highlight")]
    pub highlight_color: String,

    /// Arial, ou l'une des polices livrées.
    #[serde(default = "default_font")]
    pub font: String,

    /// Décalage de l'ombre en pixels ; 0 : pas d'ombre.
    #[serde(default)]
    pub shadow: f64,

    /// Début de chaque mot depuis le début du clip ; ignoré s'il n'y en a pas autant que
    /// de mots.
    #[serde(default)]
    pub word_times: Vec<f64>,
}

fn highlight() -> String {
    "#FFD400".into()
}

fn default_font() -> String {
    fonts::DEFAULT.into()
}

/// Mot d'un texte et ce qui le sépare du précédent.
#[derive(Debug, Default)]
pub struct TextWord {
    pub text: String,

    /// Écrit entre astérisques : `*mot*`.
    pub marked: bool,
    space: Option<char>,
}

impl TextWord {
    /// Séparateur au format ASS.
    pub fn separator(&self) -> String {
        match self.space {
            Some('\n') => "\\N".into(),
            Some(_) => " ".into(),
            None => String::new(),
        }
    }
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            content: String::new(),
            size: 84.0,
            color: "#FFFFFF".into(),
            background: None,
            outline: 6.0,
            outline_color: "#000000".into(),
            x: 0.5,
            y: 0.6,
            animation: Animation::None,
            highlight_color: highlight(),
            font: default_font(),
            shadow: 0.0,
            word_times: Vec::new(),
        }
    }
}

impl TextStyle {
    pub fn words(&self) -> Vec<TextWord> {
        let mut words: Vec<TextWord> = Vec::new();
        let mut word = TextWord::default();

        for (c, marked) in marked_chars(&self.content) {
            if !matches!(c, ' ' | '\n') {
                word.text.push(c);
                word.marked |= marked;
                continue;
            }

            if !word.text.is_empty() {
                words.push(std::mem::take(&mut word));
            }

            // Entre deux mots, un retour à la ligne l'emporte sur les espaces.
            if !words.is_empty() && (c == '\n' || word.space.is_none()) {
                word.space = Some(c);
            }
        }

        if !word.text.is_empty() {
            words.push(word);
        }

        words
    }

    /// Ne garde que certains mots, désignés par leur numéro. Faux s'il n'en reste aucun.
    pub fn keep_words(&mut self, keep: impl Fn(usize) -> bool) -> bool {
        let mut content = String::new();

        for (_, word) in self.words().iter().enumerate().filter(|(i, _)| keep(*i)) {
            if !content.is_empty() {
                content.push(word.space.unwrap_or(' '));
            }

            match word.marked {
                true => content += &format!("*{}*", word.text),
                false => content += &word.text,
            }
        }

        let mut index = 0;
        self.word_times.retain(|_| {
            index += 1;
            keep(index - 1)
        });
        self.content = content;

        !self.content.is_empty()
    }

    /// Début de chaque mot, depuis le début du clip. Sans mesure, les mots se partagent la
    /// durée selon leur longueur.
    pub fn word_starts(&self, duration: f64) -> Vec<f64> {
        let words = self.words();
        if self.word_times.len() == words.len() {
            return self.word_times.clone();
        }

        let weight = |word: &TextWord| word.text.chars().count() as f64 + 1.0;
        let total: f64 = words.iter().map(weight).sum();
        let mut before = 0.0;
        words
            .iter()
            .map(|word| {
                let start = duration * before / total;
                before += weight(word);
                start
            })
            .collect()
    }

    /// Change le texte en gardant les mots calés sur la voix. Les nouveaux mots se placent
    /// entre ceux qu'on reconnaît.
    pub fn set_content(&mut self, content: String, duration: f64) {
        let old = self.words();
        let times = std::mem::take(&mut self.word_times);
        self.content = content;

        if times.len() != old.len() || times.is_empty() {
            return;
        }

        let new: Vec<String> = self.words().into_iter().map(|w| w.text).collect();
        if new.len() == times.len() {
            self.word_times = times;
            return;
        }

        let heard: Vec<Word> = old
            .into_iter()
            .enumerate()
            .map(|(i, word)| Word {
                start: times[i],
                end: times.get(i + 1).copied().unwrap_or(duration).max(times[i]),
                text: word.text,
            })
            .collect();

        self.word_times = align::align(&heard, &new)
            .words
            .iter()
            .map(|w| w.start.clamp(0.0, duration))
            .collect();
    }

    pub fn validate(&self) -> Result<()> {
        if self.content.trim().is_empty() {
            return Err(Error::invalid("le texte est vide"));
        }

        if self.content.chars().count() > 500 {
            return Err(Error::invalid("le texte dépasse 500 caractères"));
        }

        if !(8.0..=400.0).contains(&self.size) {
            return Err(Error::invalid(
                "la taille du texte doit être entre 8 et 400",
            ));
        }

        if !(0.0..=40.0).contains(&self.outline) {
            return Err(Error::invalid("le contour doit être entre 0 et 40"));
        }

        if !(0.0..=40.0).contains(&self.shadow) {
            return Err(Error::invalid("l'ombre doit être entre 0 et 40"));
        }

        fonts::check(&self.font)?;

        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err(Error::invalid("la position du texte va de 0 à 1"));
        }

        if self.word_times.iter().any(|t| !t.is_finite() || *t < 0.0) {
            return Err(Error::invalid("le minutage des mots est invalide"));
        }

        for color in [
            Some(&self.color),
            Some(&self.outline_color),
            Some(&self.highlight_color),
            self.background.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if !is_hex_color(color) {
                return Err(Error::invalid(format!(
                    "couleur invalide : {color} (attendu : #RRGGBB)"
                )));
            }
        }

        Ok(())
    }
}

/// Caractères du texte sans les astérisques qui encadrent `*un passage*`, avec ce
/// qu'elles encadraient. Une astérisque seule reste telle quelle.
fn marked_chars(content: &str) -> Vec<(char, bool)> {
    let chars: Vec<char> = content.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        match closing_star(&chars, index) {
            Some(end) => {
                out.extend(chars[index + 1..end].iter().map(|c| (*c, true)));
                index = end + 1;
            }

            None => {
                out.push((chars[index], false));
                index += 1;
            }
        }
    }

    out
}

/// Fin du passage que cette astérisque ouvre.
fn closing_star(chars: &[char], start: usize) -> Option<usize> {
    let inside = |i: usize| {
        chars
            .get(i)
            .is_some_and(|c| !c.is_whitespace() && *c != '*')
    };
    if chars[start] != '*' || !inside(start + 1) {
        return None;
    }

    let end = (start + 1..chars.len()).find(|i| chars[*i] == '*')?;
    inside(end - 1).then_some(end)
}

/// `FFCC00` vaut `#FFCC00`. Le reste est rendu tel quel.
pub fn hex_color(value: String) -> String {
    let bare = matches!(value.len(), 6 | 8) && value.bytes().all(|b| b.is_ascii_hexdigit());

    match bare {
        true => format!("#{value}"),
        false => value,
    }
}

pub(super) fn is_hex_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}
