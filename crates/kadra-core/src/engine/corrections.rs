//! Corriger une transcription : les mots changent, pas leurs instants.

use std::ops::Range;

use super::words::{Replacement, WordEdit};
use crate::{align, speech::normalize, transcribe::Word, Error, Result};

/// Mots qui ne prennent une majuscule qu'en début de phrase.
const COMMON: &[&str] = &[
    "a", "ah", "alors", "and", "après", "au", "aussi", "aux", "avec", "avant", "but", "c", "ce",
    "cela", "ces", "cette", "comme", "comment", "d", "dans", "de", "des", "donc", "du", "elle",
    "elles", "en", "est", "et", "for", "he", "how", "if", "il", "ils", "in", "it", "j", "je", "l",
    "la", "le", "les", "leur", "ma", "mais", "même", "mes", "mon", "my", "n", "ne", "non", "nos",
    "notre", "nous", "on", "or", "ou", "où", "oui", "par", "parce", "pas", "plus", "pour",
    "pourquoi", "puis", "quand", "que", "qui", "quoi", "s", "sa", "sans", "ses", "she", "si", "so",
    "son", "sur", "t", "ta", "tes", "that", "the", "then", "they", "this", "to", "ton", "tous",
    "tout", "tu", "un", "une", "very", "vos", "votre", "vous", "we", "what", "when", "why", "y",
    "you", "your", "ça",
];

pub fn edit_words(words: &mut Vec<Word>, edits: &[WordEdit]) -> Result<()> {
    if let Some(edit) = edits.iter().find(|e| e.index >= words.len()) {
        return Err(Error::invalid(format!(
            "le mot {} n'existe pas : la transcription en compte {}",
            edit.index,
            words.len()
        )));
    }

    // Du dernier au premier : les rangs suivants changent quand un mot en devient deux.
    let mut ordered: Vec<&WordEdit> = edits.iter().collect();
    ordered.sort_by_key(|e| std::cmp::Reverse(e.index));
    if ordered
        .windows(2)
        .any(|pair| pair[0].index == pair[1].index)
    {
        return Err(Error::invalid("un même mot est corrigé deux fois"));
    }

    for edit in ordered {
        // Le même mot sans sa ponctuation : c'est elle qu'on veut retirer.
        let old = &words[edit.index].text;
        let unmarked = !ending(old).is_empty() && edit.text.trim() == without_ending(old);

        rewrite(words, edit.index..edit.index + 1, &edit.text, !unmarked);
    }

    Ok(())
}

/// Remplace une expression partout où elle est dite. Retourne le nombre de fois.
pub fn replace_phrase(words: &mut Vec<Word>, replacement: &Replacement) -> Result<usize> {
    replace_elsewhere(words, replacement, 0..0)
}

/// Remplace une expression partout, sauf dans quelques mots déjà corrigés.
pub fn replace_elsewhere(
    words: &mut Vec<Word>,
    replacement: &Replacement,
    mut fixed: Range<usize>,
) -> Result<usize> {
    let written = align::split_words(&replacement.from);
    let from: Vec<String> = written.iter().map(|w| normalize(w)).collect();

    if from.iter().all(String::is_empty) {
        return Err(Error::invalid("l'expression à remplacer est vide"));
    }

    // Une ponctuation écrite dans l'expression cherchée est remplacée avec elle.
    let keep = written.last().is_none_or(|w| ending(w).is_empty());
    let mut count = 0;
    let mut index = 0;

    while index + from.len() <= words.len() {
        let range = index..index + from.len();
        if range.start < fixed.end && range.end > fixed.start {
            index = fixed.end;
            continue;
        }

        let same = words[range.clone()]
            .iter()
            .zip(&from)
            .all(|(word, wanted)| normalize(&word.text) == *wanted);

        if same {
            let written = rewrite(words, range, &replacement.to, keep);
            if index < fixed.start {
                let shift = |rank: usize| rank + written - from.len();
                fixed = shift(fixed.start)..shift(fixed.end);
            }

            index += written;
            count += 1;
        } else {
            index += 1;
        }
    }

    Ok(count)
}

/// Écrit `text` à la place de quelques mots, sur le même temps, et remet d'accord la
/// ponctuation et les majuscules autour. Avec `keep`, la ponctuation finale reste si le
/// nouveau texte n'en a pas. Retourne le nombre de mots écrits.
pub fn rewrite(words: &mut Vec<Word>, range: Range<usize>, text: &str, keep: bool) -> usize {
    let mut fresh = align::split_words(text);
    let old = words[range.clone()].to_vec();
    let (Some(first), Some(last)) = (old.first(), old.last()) else {
        return 0;
    };

    let mark = ending(&last.text);
    let ended = ends_sentence(&last.text);
    let opened = starts_upper(&first.text)
        && (range.start == 0 || ends_sentence(&words[range.start - 1].text));

    // Un point suivi d'une minuscule n'a pas sa place au milieu de la phrase.
    let next_is_lower = words
        .get(range.end)
        .is_some_and(|w| w.text.starts_with(char::is_lowercase));
    let stray = next_is_lower && matches!(mark.trim_start(), "." | "?" | "!");

    if keep && !stray {
        match fresh.last_mut() {
            Some(word) if ending(word).is_empty() => word.push_str(mark),
            Some(_) => {}
            // Le mot retiré finissait la phrase : c'est le précédent qui la finit.
            None if ended && range.start > 0 => {
                let before = &mut words[range.start - 1].text;
                if ending(before).is_empty() {
                    before.push_str(mark);
                }
            }
            None => {}
        }
    }

    if let (true, Some(word)) = (opened, fresh.first_mut()) {
        capitalize(word);
    }

    let timed = if fresh.len() == old.len() {
        old.iter()
            .zip(&fresh)
            .map(|(word, text)| Word {
                text: text.clone(),
                ..word.clone()
            })
            .collect()
    } else {
        align::spread(&fresh, first.start, last.end)
    };

    words.splice(range.clone(), timed);

    let next = range.start + fresh.len();
    let ends_now = next > 0 && ends_sentence(&words[next - 1].text);
    let opens_next = (ends_now && !ended) || (fresh.is_empty() && opened);

    if next < words.len() {
        if opens_next {
            capitalize(&mut words[next].text);
        } else if ended && !ends_now && next > 0 && is_common(words, next) {
            words[next].text = lower_first(&words[next].text);
        }
    }

    fresh.len()
}

/// Ponctuation à la fin d'un mot, avec l'espace qui la précède.
fn ending(word: &str) -> &str {
    &word[without_ending(word).len()..]
}

fn without_ending(word: &str) -> &str {
    word.trim_end_matches(|c: char| !c.is_alphanumeric())
}

fn ends_sentence(word: &str) -> bool {
    ending(word).contains(['.', '?', '!', '…'])
}

fn starts_upper(word: &str) -> bool {
    word.starts_with(char::is_uppercase)
}

/// Majuscule à un mot ordinaire ; « iPhone » ou « kadra.app » restent comme ils sont écrits.
fn capitalize(word: &mut String) {
    let plain = without_ending(word)
        .chars()
        .all(|c| c.is_lowercase() || matches!(c, '\'' | '’' | '-'));

    let mut letters = word.chars();
    if let (true, Some(first)) = (plain, letters.next()) {
        *word = first.to_uppercase().chain(letters).collect();
    }
}

fn lower_first(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .into_iter()
        .flat_map(char::to_lowercase)
        .chain(letters)
        .collect()
}

/// Un mot ordinaire, et non un nom propre : courant, ou écrit ailleurs en minuscules.
fn is_common(words: &[Word], index: usize) -> bool {
    let word = normalize(&words[index].text);
    let stem = word.split('\'').next().unwrap_or_default();

    COMMON.contains(&stem)
        || words
            .iter()
            .any(|w| w.text.starts_with(char::is_lowercase) && normalize(&w.text) == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Vec<Word> {
        align::split_words(text)
            .into_iter()
            .enumerate()
            .map(|(i, text)| Word {
                start: i as f64,
                end: i as f64 + 0.8,
                text,
            })
            .collect()
    }

    fn text(words: &[Word]) -> String {
        let words: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ").replace('\u{a0}', " ")
    }

    fn replace(words: &mut Vec<Word>, from: &str, to: &str) -> usize {
        let replacement = Replacement {
            from: from.into(),
            to: to.into(),
        };
        replace_phrase(words, &replacement).unwrap()
    }

    /// Le texte après un remplacement.
    fn replaced(heard: &str, from: &str, to: &str) -> String {
        let mut words = said(heard);
        assert_eq!(replace(&mut words, from, to), 1, "{heard}");
        text(&words)
    }

    fn edit(index: usize, text: &str) -> WordEdit {
        WordEdit {
            index,
            text: text.into(),
        }
    }

    #[test]
    fn phrases_are_replaced_on_the_same_time() {
        let mut words = said("Orange monnaie, mauva monnaie, et Mauva Monnaie. Terzi api ti");

        assert_eq!(replace(&mut words, "mauva monnaie", "Moov Money"), 2);
        assert_eq!(replace(&mut words, "Terzi api ti", "ChatGPT"), 1);
        assert_eq!(replace(&mut words, "absent", "rien"), 0);
        assert_eq!(
            text(&words),
            "Orange monnaie, Moov Money, et Moov Money. ChatGPT"
        );
        assert_eq!((words[2].start, words[3].start), (2.0, 3.0));

        // Trois mots entendus, un seul dit : il prend tout leur temps.
        assert_eq!((words[7].start, words[7].end), (7.0, 9.8));
        assert_eq!(replace(&mut words, "chatgpt", "Chat GPT"), 1);
        assert!(words[8].start > 8.0 && words[8].end == 9.8);
    }

    #[test]
    fn a_phrase_already_fixed_is_left_alone() {
        let mut words = said("Moov ici, Moov Money là, Moov partout");
        let replacement = Replacement {
            from: "moov".into(),
            to: "Moov Money".into(),
        };

        let count = replace_elsewhere(&mut words, &replacement, 2..4).unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            text(&words),
            "Moov Money ici, Moov Money là, Moov Money partout"
        );
    }

    #[test]
    fn words_are_edited_by_rank() {
        let mut words = said("un euh trois quatre");

        edit_words(&mut words, &[edit(1, ""), edit(3, "quatre cinq")]).unwrap();
        assert_eq!(text(&words), "un trois quatre cinq");
        assert_eq!(words[1].start, 2.0);

        assert!(edit_words(&mut words, &[edit(4, "x")]).is_err());
        assert!(edit_words(&mut words, &[edit(0, "x"), edit(0, "y")]).is_err());
    }

    #[test]
    fn punctuation_follows_the_new_text() {
        // Écrite dans l'expression cherchée, la ponctuation part avec elle.
        let heard = "Avec ton télé faune ? Tu paies Moov.";
        assert_eq!(
            replaced(heard, "télé faune ?", "téléphone"),
            "Avec ton téléphone tu paies Moov."
        );
        assert_eq!(
            replaced(heard, "télé faune", "téléphone"),
            "Avec ton téléphone ? Tu paies Moov."
        );

        // Un nom propre garde sa majuscule, une phrase qui commence en prend une.
        assert_eq!(
            replaced("Va voir. Orange paie", "voir.", "chez"),
            "Va chez Orange paie"
        );
        assert_eq!(
            replaced("tu paies et tu pars", "paies", "paies."),
            "tu paies. Et tu pars"
        );
        assert_eq!(
            replaced("Fini. Mauva paie. Oui", "mauva", "elle"),
            "Fini. Elle paie. Oui"
        );
        assert_eq!(
            replaced("Fini. Aille faune arrive", "aille faune", "iPhone"),
            "Fini. iPhone arrive"
        );

        // Un point orphelin au milieu d'une phrase disparaît, pas des points de suspension.
        assert_eq!(
            replaced("ton télé. et ta carte", "télé", "téléphone"),
            "ton téléphone et ta carte"
        );
        assert_eq!(
            replaced("ton télé… et ta carte", "télé", "téléphone"),
            "ton téléphone… et ta carte"
        );
    }

    #[test]
    fn removed_words_leave_clean_sentences() {
        assert_eq!(
            replaced("C'est fini euh. Oui", "euh", ""),
            "C'est fini. Oui"
        );
        assert_eq!(replaced("Euh, je paie", "euh", ""), "Je paie");
        assert_eq!(replaced("Bon euh, je paie", "euh", ""), "Bon je paie");
        assert_eq!(replaced("euh", "euh", ""), "");
    }

    #[test]
    fn an_edit_can_remove_only_the_punctuation() {
        let mut words = said("ton téléphone ? Tu paies, oui");

        edit_words(&mut words, &[edit(1, "téléphone"), edit(3, "payes")]).unwrap();
        assert_eq!(text(&words), "ton téléphone tu payes, oui");
    }
}
