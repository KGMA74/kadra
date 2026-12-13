//! Ce qu'on fait des paroles : sous-titres et repérage des hésitations.

use serde::Serialize;
use uuid::Uuid;

use crate::{
    analysis::Silence,
    intent::TimeRange,
    model::{Clip, Project, TextStyle, Track, TrackKind, TrackRole, EPSILON, MIN_CLIP_DURATION},
    transcribe::{Transcript, Word},
    Error, Result,
};

/// Pause au-delà de laquelle on change de sous-titre.
const PAUSE: f64 = 0.6;
/// Respiration gardée de chaque côté d'un passage coupé.
pub const BREATH: f64 = 0.1;

/// Mots d'hésitation, en français et en anglais.
const FILLERS: &[&str] = &[
    "euh", "heu", "eh", "hum", "hmm", "hem", "mmh", "mh", "ben", "bah", "uh", "um", "uhm", "erm",
    "er", "ah",
];

#[derive(Debug, Clone, Copy)]
pub struct CaptionLimits {
    pub max_words: usize,
    pub max_chars: usize,
}

impl Default for CaptionLimits {
    fn default() -> Self {
        Self {
            max_words: 4,
            max_chars: 20,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// « euh », « um »…
    Filler,

    /// Mot ou groupe de mots dit deux fois de suite : couvre la première.
    Repeat,
    Pause,
}

/// Passage qui pourrait être coupé.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub kind: FindingKind,
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Clips où l'on parle : la piste voix, sinon le son des vidéos.
pub fn speech_clips(project: &Project) -> Vec<&Clip> {
    let of = |keep: &dyn Fn(TrackKind, TrackRole) -> bool| -> Vec<&Clip> {
        project
            .tracks
            .iter()
            .filter(|t| !t.muted && keep(t.kind, t.role))
            .flat_map(|t| &t.clips)
            .filter(|c| {
                c.media_id
                    .and_then(|id| project.media(id).ok())
                    .is_some_and(|m| m.has_audio)
            })
            .collect()
    };

    let voice = of(&|kind, role| kind == TrackKind::Audio && role == TrackRole::Voice);

    if voice.is_empty() {
        of(&|kind, _| kind == TrackKind::Video)
    } else {
        voice
    }
}

/// Piste voix coupée alors qu'elle porte des clips : ses paroles sont ignorées.
pub fn muted_voice(project: &Project) -> Option<&Track> {
    project
        .tracks
        .iter()
        .find(|t| t.role == TrackRole::Voice && t.muted && !t.clips.is_empty())
}

/// Paroles en temps de la timeline.
pub fn timeline_words(
    project: &Project,
    transcript: impl Fn(Uuid) -> Option<Transcript>,
) -> Vec<Word> {
    sourced_words(project, transcript)
        .into_iter()
        .map(|(word, _)| word)
        .collect()
}

/// Paroles en temps de la timeline, chacune avec son média et son rang dans la
/// transcription de celui-ci.
pub fn sourced_words(
    project: &Project,
    transcript: impl Fn(Uuid) -> Option<Transcript>,
) -> Vec<(Word, (Uuid, usize))> {
    let mut words = Vec::new();
    for clip in speech_clips(project) {
        let Some(media_id) = clip.media_id else {
            continue;
        };
        let Some(transcript) = transcript(media_id) else {
            continue;
        };

        let kept = transcript.words.into_iter().enumerate().filter(|(_, w)| {
            let middle = (w.start + w.end) / 2.0;
            middle >= clip.in_point && middle < clip.out_point
        });

        words.extend(kept.map(|(index, w)| {
            let word = Word {
                start: clip.time_of(w.start).max(clip.start),
                end: clip.time_of(w.end).min(clip.end()),
                text: w.text,
            };

            (word, (media_id, index))
        }));
    }

    words.sort_by(|(a, _), (b, _)| a.start.total_cmp(&b.start));
    words
}

/// Regroupe les mots en sous-titres qui ne se chevauchent pas.
pub fn captions(words: &[Word], limits: CaptionLimits, style: &TextStyle) -> Vec<Clip> {
    let mut groups: Vec<Vec<&Word>> = Vec::new();
    for word in words {
        let fits = groups.last().is_some_and(|group| {
            let chars: usize = group.iter().map(|w| w.text.chars().count() + 1).sum();
            group.len() < limits.max_words.max(1)
                && chars + word.text.chars().count() <= limits.max_chars.max(1)
                && group.last().is_some_and(|last| {
                    word.start - last.end < PAUSE && !last.text.ends_with(['.', '!', '?', '…'])
                })
        });

        match groups.last_mut() {
            Some(group) if fits => group.push(word),
            _ => groups.push(vec![word]),
        }
    }

    let mut clips = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };

        let next = groups.get(index + 1).map_or(f64::INFINITY, |g| g[0].start);
        // Reste affiché jusqu'au suivant plutôt que de clignoter.
        let end = if next - last.end < PAUSE {
            next
        } else {
            last.end + 0.2
        };

        let duration = (end - first.start).max(0.3).min(next - first.start);

        if duration < MIN_CLIP_DURATION {
            continue;
        }

        let content: Vec<&str> = group.iter().map(|w| w.text.as_str()).collect();
        clips.push(Clip::text(
            first.start,
            duration,
            TextStyle {
                content: content.join(" "),
                word_times: group
                    .iter()
                    .map(|w| (w.start - first.start).max(0.0))
                    .collect(),
                ..style.clone()
            },
        ));
    }

    clips
}

/// Sous-titres d'une zone, puis ceux d'à côté, gardés tels quels. Un sous-titre à cheval
/// sur le bord est refait en entier.
pub fn captions_in(
    project: &Project,
    words: &[Word],
    (start, end): (f64, f64),
    limits: CaptionLimits,
    style: &TextStyle,
) -> Result<(Vec<Clip>, Vec<Clip>)> {
    if !start.is_finite() || !end.is_finite() || end <= start {
        return Err(Error::invalid(format!(
            "passage invalide : de {start:.2} à {end:.2} s"
        )));
    }

    let (redone, kept): (Vec<Clip>, Vec<Clip>) = project
        .tracks
        .iter()
        .filter(|t| t.role == TrackRole::Captions)
        .flat_map(|t| t.clips.iter().cloned())
        .partition(|c| c.end() > start + EPSILON && c.start < end - EPSILON);

    let from = redone.iter().map(|c| c.start).fold(start, f64::min);
    let to = redone.iter().map(Clip::end).fold(end, f64::max);

    // Les sous-titres gardés bornent la place disponible.
    let floor = kept
        .iter()
        .filter(|c| c.start < from)
        .map(Clip::end)
        .fold(0.0, f64::max);
    let ceiling = kept
        .iter()
        .filter(|c| c.start >= from)
        .map(|c| c.start)
        .fold(f64::INFINITY, f64::min);

    let said: Vec<Word> = words
        .iter()
        .filter(|w| w.start >= from - 0.02 && w.start < to - 0.02)
        .map(|w| Word {
            start: w.start.max(floor),
            ..w.clone()
        })
        .collect();

    let mut clips = captions(&said, limits, style);
    if let Some(last) = clips.last_mut() {
        last.out_point = last.out_point.min(ceiling - last.start);
    }
    clips.retain(|c| c.duration() >= MIN_CLIP_DURATION);

    Ok((clips, kept))
}

/// Hésitations, reprises et longues pauses, dans l'ordre.
pub fn find_hesitations(words: &[Word]) -> Vec<Finding> {
    let plain: Vec<String> = words.iter().map(|w| normalize(&w.text)).collect();
    let mut findings = Vec::new();
    let mut i = 0;

    while i < words.len() {
        let next_start = |index: usize| words.get(index).map(|w| w.start);
        if FILLERS.contains(&plain[i].as_str()) {
            let end = next_start(i + 1).filter(|next| next - words[i].end < PAUSE);
            findings.push(Finding {
                kind: FindingKind::Filler,
                start: words[i].start,
                end: end.unwrap_or(words[i].end),
                text: words[i].text.clone(),
            });
        } else if let Some(length) = repeat_length(&plain[i..]) {
            let said: Vec<&str> = words[i..i + length]
                .iter()
                .map(|w| w.text.as_str())
                .collect();

            findings.push(Finding {
                kind: FindingKind::Repeat,
                start: words[i].start,
                end: words[i + length].start,
                text: said.join(" "),
            });

            i += length;
            continue;
        }

        if let Some(next) = next_start(i + 1) {
            if next - words[i].end >= PAUSE {
                findings.push(Finding {
                    kind: FindingKind::Pause,
                    start: words[i].end + BREATH,
                    end: next - BREATH,
                    text: String::new(),
                });
            }
        }

        i += 1;
    }

    findings.retain(|f| f.end > f.start);
    findings
}

/// Nombre de mots aussitôt répétés, le plus long d'abord.
fn repeat_length(words: &[String]) -> Option<usize> {
    (1..=4).rev().find(|&n| {
        words.len() >= 2 * n
            && words[..n] == words[n..2 * n]
            && words[..n].iter().all(|w| !w.is_empty())
    })
}

/// Lettres d'un mot, sans casse ni ponctuation, pour comparer.
pub fn normalize(word: &str) -> String {
    word.chars()
        .map(|c| if c == '’' { '\'' } else { c })
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Silences d'un média ramenés à un clip, en temps de la timeline.
pub fn silences_in(clip: &Clip, silences: &[Silence]) -> Vec<TimeRange> {
    silences
        .iter()
        .map(|s| (s.start.max(clip.in_point), s.end.min(clip.out_point)))
        .filter(|(start, end)| end > start)
        .map(|(start, end)| TimeRange {
            start: clip.time_of(start),
            end: clip.time_of(end),
        })
        .collect()
}

/// Silences d'un clip à couper, moins la respiration.
pub fn silences_to_cut(clip: &Clip, silences: &[Silence]) -> Vec<TimeRange> {
    silences_in(clip, silences)
        .into_iter()
        .map(|s| TimeRange {
            start: s.start + BREATH,
            end: s.end - BREATH,
        })
        .filter(|s| s.end - s.start >= 0.1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    #[test]
    fn captions_of_one_part_leave_the_others() {
        let said = words(&[
            ("un", 0.0, 0.5),
            ("deux.", 0.5, 1.0),
            ("trois", 2.0, 2.5),
            ("quatre.", 2.5, 3.0),
            ("cinq", 4.0, 4.5),
            ("six.", 4.5, 5.0),
        ]);
        let (limits, style) = (CaptionLimits::default(), TextStyle::default());
        let mut p = sample();
        let mut track = Track::new(TrackKind::Text, TrackRole::Captions, "Sous-titres");
        track.clips = captions(&said, limits, &style);

        // Une correction à la main, hors de la zone.
        track.clips[0].text.as_mut().unwrap().content = "UN DEUX".into();
        let by_hand = track.clips[0].clone();
        p.tracks.insert(0, track);

        // Le bord tombe au milieu du deuxième : il est refait en entier.
        let zone = (2.6, 3.5);
        let (made, kept) = captions_in(&p, &said, zone, limits, &style).unwrap();
        assert_eq!(spans(&made)[0].0, "trois quatre.");
        assert_eq!(made.len(), 1);
        assert_eq!(kept[0], by_hand);
        assert_eq!(kept.len(), 2);
        assert!(made[0].start >= kept[0].end() && made[0].end() <= kept[1].start);

        assert!(captions_in(&p, &said, (3.0, 3.0), limits, &style).is_err());
    }

    fn words(list: &[(&str, f64, f64)]) -> Vec<Word> {
        list.iter()
            .map(|(text, start, end)| Word {
                start: *start,
                end: *end,
                text: (*text).into(),
            })
            .collect()
    }

    fn spans(clips: &[Clip]) -> Vec<(String, f64, f64)> {
        clips
            .iter()
            .map(|c| {
                let text = c.text.as_ref().unwrap().content.clone();
                (text, c.start, (c.end() * 100.0).round() / 100.0)
            })
            .collect()
    }

    #[test]
    fn captions_break_on_length_sentence_and_pause() {
        let said = words(&[
            ("Voici", 0.0, 0.3),
            ("trois", 0.3, 0.6),
            ("astuces.", 0.6, 1.0),
            ("La", 1.1, 1.2),
            ("première", 1.2, 1.6),
            ("est", 3.0, 3.2),
            ("anticonstitutionnellement", 3.2, 4.0),
        ]);

        let clips = captions(&said, CaptionLimits::default(), &TextStyle::default());
        assert_eq!(
            spans(&clips),
            [
                ("Voici trois astuces.".into(), 0.0, 1.1),
                ("La première".into(), 1.1, 1.8),
                ("est".into(), 3.0, 3.2),
                ("anticonstitutionnellement".into(), 3.2, 4.2),
            ]
        );

        let text = clips[0].text.as_ref().unwrap();
        assert_eq!(text.word_times, [0.0, 0.3, 0.6]);

        let one = CaptionLimits {
            max_words: 1,
            max_chars: 20,
        };

        let clips = captions(&said, one, &TextStyle::default());
        assert_eq!(clips.len(), said.len());

        for pair in clips.windows(2) {
            assert!(pair[0].end() <= pair[1].start + 1e-9);
        }

        assert!(captions(&[], one, &TextStyle::default()).is_empty());
    }

    #[test]
    fn finds_fillers_repeats_and_pauses() {
        let said = words(&[
            ("Je", 0.0, 0.2),
            ("Je", 0.2, 0.4),
            ("euh,", 0.4, 0.7),
            ("vais", 0.8, 1.0),
            ("vous", 1.0, 1.2),
            ("montrer.", 1.2, 1.5),
            ("Regardez", 3.0, 3.5),
        ]);

        let found: Vec<(FindingKind, f64, f64)> = find_hesitations(&said)
            .into_iter()
            .map(|f| (f.kind, f.start, f.end))
            .collect();

        assert_eq!(
            found,
            [
                (FindingKind::Repeat, 0.0, 0.2),
                (FindingKind::Filler, 0.4, 0.8),
                (FindingKind::Pause, 1.5 + BREATH, 3.0 - BREATH),
            ]
        );

        let twice = words(&[
            ("on", 0.0, 0.1),
            ("va", 0.1, 0.2),
            ("on", 0.2, 0.3),
            ("va", 0.3, 0.4),
            ("voir", 0.4, 0.5),
        ]);

        let found = find_hesitations(&twice);
        assert_eq!((found.len(), found[0].text.as_str()), (1, "on va"));
    }

    #[test]
    fn words_follow_their_clip() {
        let p = sample();
        let voice = &p.tracks[2].clips[0];
        let said = words(&[
            ("avant", 0.0, 0.4),
            ("dedans", 5.0, 5.5),
            ("après", 7.0, 7.5),
        ]);

        let found = timeline_words(&p, |id| {
            (Some(id) == voice.media_id).then(|| Transcript {
                language: "fr".into(),
                words: said.clone(),
            })
        });

        let found: Vec<(&str, f64)> = found.iter().map(|w| (w.text.as_str(), w.start)).collect();
        assert_eq!(found, [("avant", 0.5), ("dedans", 5.5)]);
    }

    #[test]
    fn silences_keep_a_breath() {
        let p = sample();
        let silence = |start, end| Silence { start, end };

        let found = silences_to_cut(
            &p.tracks[2].clips[0],
            &[silence(1.0, 2.0), silence(3.0, 3.2), silence(5.5, 8.0)],
        );

        let found: Vec<(f64, f64)> = found.iter().map(|r| (r.start, r.end)).collect();
        assert_eq!(found.len(), 2);
        assert!((found[0].0 - 1.6).abs() < 1e-9 && (found[0].1 - 2.4).abs() < 1e-9);
        assert!((found[1].1 - 6.4).abs() < 1e-9);
    }
}
