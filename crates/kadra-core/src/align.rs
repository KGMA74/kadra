//! Caler un texte connu sur des mots entendus : le texte est juste, les instants aussi.

use crate::{speech::normalize, transcribe::Word};

/// Ressemblance à partir de laquelle deux mots sont le même, mal entendu ou non.
const SAME: f64 = 0.55;

/// Durée laissée à un mot que rien n'a permis de situer.
const GUESS: f64 = 0.25;

#[derive(Debug, Clone, PartialEq)]
pub struct Aligned {
    pub words: Vec<Word>,

    /// Nombre de mots du texte retrouvés dans ce qui a été entendu.
    pub matched: usize,
}

/// Donne à chaque mot de `text` l'instant où il est dit.
///
/// Les mots reconnus servent de repères ; entre deux repères, ceux du texte se partagent le
/// temps des mots entendus.
pub fn align(heard: &[Word], text: &[String]) -> Aligned {
    let anchors = anchors(heard, text);
    let mut words = Vec::with_capacity(text.len());
    let (mut from, mut at) = (0, 0);

    for &(i, j) in &anchors {
        fill(&mut words, heard, from..i, &text[at..j]);
        words.push(Word {
            text: text[j].clone(),
            ..heard[i].clone()
        });

        (from, at) = (i + 1, j + 1);
    }

    fill(&mut words, heard, from..heard.len(), &text[at..]);

    Aligned {
        words,
        matched: anchors.len(),
    }
}

/// Place `text` sur les mots entendus `gap`, entre deux repères.
fn fill(words: &mut Vec<Word>, heard: &[Word], gap: std::ops::Range<usize>, text: &[String]) {
    if text.is_empty() {
        return;
    }

    if gap.len() == text.len() {
        words.extend(heard[gap].iter().zip(text).map(|(word, text)| Word {
            text: text.clone(),
            ..word.clone()
        }));
        return;
    }

    if let (Some(first), Some(last)) = (heard[gap.clone()].first(), heard[gap.clone()].last()) {
        words.extend(spread(text, first.start, last.end));
        return;
    }

    // Rien n'a été entendu ici : les mots tiennent dans le blanc, ou se serrent contre le
    // repère précédent.
    let next = heard.get(gap.end).map(|w| w.start);
    let from = words.last().map(|w| w.end);
    let wanted = GUESS * text.len() as f64;

    let (start, end) = match (from, next) {
        (Some(from), Some(next)) => (from, next.min(from + wanted).max(from)),
        (Some(from), None) => (from, from + wanted),
        (None, Some(next)) => ((next - wanted).max(0.0), next),
        (None, None) => (0.0, wanted),
    };

    if end - start >= 0.05 * text.len() as f64 {
        words.extend(spread(text, start, end));
        return;
    }

    let Some(last) = words.pop() else {
        words.extend(spread(text, start, end));
        return;
    };

    let shared: Vec<String> = std::iter::once(last.text)
        .chain(text.iter().cloned())
        .collect();
    words.extend(spread(&shared, last.start, end.max(last.end)));
}

/// Partage un intervalle entre des mots, selon leur longueur.
pub fn spread(text: &[String], start: f64, end: f64) -> Vec<Word> {
    let weight = |word: &String| word.chars().count() as f64 + 1.0;
    let total: f64 = text.iter().map(weight).sum();
    let mut before = 0.0;

    text.iter()
        .map(|word| {
            let from = start + (end - start) * before / total;
            before += weight(word);

            Word {
                start: from,
                end: start + (end - start) * before / total,
                text: word.clone(),
            }
        })
        .collect()
}

/// Mots d'un texte. Une ponctuation isolée reste avec le mot qui la précède.
pub fn split_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();

    for token in text.split_whitespace() {
        let alone = !token.chars().any(char::is_alphanumeric);

        match words.last_mut() {
            Some(last) if alone => attach(last, token),
            _ => words.push(token.into()),
        }
    }

    words
}

/// Ajoute une ponctuation à un mot, avec l'espace insécable du français.
pub fn attach(word: &mut String, punctuation: &str) {
    if punctuation.starts_with(['?', '!', ':', ';', '»']) {
        word.push('\u{a0}');
    }

    word.push_str(punctuation);
}

/// Paires de mots semblables, dans l'ordre : la plus longue suite commune, pondérée par la
/// ressemblance.
fn anchors(heard: &[Word], text: &[String]) -> Vec<(usize, usize)> {
    let left: Vec<Vec<char>> = heard.iter().map(|w| letters(&w.text)).collect();
    let right: Vec<Vec<char>> = text.iter().map(|w| letters(w)).collect();
    let columns = right.len() + 1;

    // Meilleur total pour les suites qui commencent à (i, j).
    let mut best = vec![0.0_f32; (left.len() + 1) * columns];
    for i in (0..left.len()).rev() {
        for j in (0..right.len()).rev() {
            let skip = best[(i + 1) * columns + j].max(best[i * columns + j + 1]);
            let like = likeness(&left[i], &right[j]);

            best[i * columns + j] = if like >= SAME {
                skip.max(like as f32 + best[(i + 1) * columns + j + 1])
            } else {
                skip
            };
        }
    }

    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);

    while i < left.len() && j < right.len() {
        let here = best[i * columns + j];

        if here == best[(i + 1) * columns + j] {
            i += 1;
        } else if here == best[i * columns + j + 1] {
            j += 1;
        } else {
            pairs.push((i, j));
            (i, j) = (i + 1, j + 1);
        }
    }

    pairs
}

fn letters(word: &str) -> Vec<char> {
    normalize(word).chars().collect()
}

/// De 0 à 1 : part des lettres communes, par la distance d'édition.
fn likeness(a: &[char], b: &[char]) -> f64 {
    let longest = a.len().max(b.len());
    let shortest = a.len().min(b.len());

    // Trop différents en longueur pour atteindre le seuil : inutile de comparer.
    if longest == 0 || (shortest as f64) < SAME * longest as f64 {
        return 0.0;
    }

    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;

        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }

    1.0 - row[b.len()] as f64 / longest as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(list: &[(&str, f64, f64)]) -> Vec<Word> {
        list.iter()
            .map(|(text, start, end)| Word {
                start: *start,
                end: *end,
                text: (*text).into(),
            })
            .collect()
    }

    fn starts(words: &[Word]) -> Vec<(&str, f64)> {
        words
            .iter()
            .map(|w| (w.text.as_str(), (w.start * 100.0).round() / 100.0))
            .collect()
    }

    #[test]
    fn misheard_words_keep_their_times() {
        let heard = heard(&[
            ("carte", 0.0, 0.4),
            ("diffusée", 0.4, 1.0),
            ("mauva", 1.2, 1.5),
            ("monnaie,", 1.5, 2.0),
            ("Terzi", 2.5, 2.8),
            ("api", 2.8, 3.0),
            ("ti", 3.0, 3.2),
            ("partout.", 3.4, 4.0),
        ]);

        let found = align(
            &heard,
            &split_words("carte refusée Moov Money, ChatGPT partout."),
        );

        assert_eq!(
            starts(&found.words),
            [
                ("carte", 0.0),
                ("refusée", 0.4),
                ("Moov", 1.2),
                // Trois mots pour cinq entendus : ils se partagent le passage.
                ("Money,", 1.7),
                ("ChatGPT", 2.4),
                ("partout.", 3.4),
            ]
        );
        assert_eq!(found.matched, 3);
    }

    #[test]
    fn unheard_words_find_a_place() {
        let words = heard(&[("un", 1.0, 1.2), ("deux", 1.2, 1.5), ("quatre", 3.0, 3.4)]);

        let found = align(&words, &split_words("zéro un deux trois quatre cinq"));
        assert_eq!(
            starts(&found.words),
            [
                ("zéro", 0.75),
                ("un", 1.0),
                ("deux", 1.2),
                ("trois", 1.5),
                ("quatre", 3.0),
                ("cinq", 3.4),
            ]
        );

        // Sans blanc où se glisser, un mot partage le temps de son voisin.
        let tight = align(&words, &split_words("un petit deux"));
        assert!(tight.words[1].start > 1.0 && tight.words[1].end <= 1.2 + 1e-9);

        for pair in found.words.windows(2) {
            assert!(pair[1].start >= pair[0].start);
        }
    }

    #[test]
    fn punctuation_stays_with_its_word() {
        assert_eq!(
            split_words("Salut ! Ça va ?\nOui."),
            ["Salut\u{a0}!", "Ça", "va\u{a0}?", "Oui."]
        );
        assert!(align(&[], &[]).words.is_empty());
        assert_eq!(align(&[], &split_words("a b")).words.len(), 2);
    }
}
