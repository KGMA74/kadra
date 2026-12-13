//! Corriger ce qui est dit depuis les paroles du montage : la transcription change, et les
//! sous-titres concernés avec elle.

use super::{
    corrections::{replace_elsewhere, rewrite},
    looks::{caption_clips, captions_locked},
    words::{save_transcript, Replacement, WordSource},
    *,
};
use crate::model::Clip;

/// Écart toléré entre le début d'un sous-titre et celui de son premier mot.
const SLACK: f64 = 0.02;

/// Passage des paroles à réécrire.
#[derive(Debug, Clone, Deserialize)]
pub struct Rewording {
    /// Premier mot, et nombre de mots, dans la transcription d'un même média.
    #[serde(flatten)]
    pub from: WordSource,
    pub count: usize,

    /// Ce qui est vraiment dit ; vide pour retirer les mots.
    pub text: String,

    /// Corriger aussi la même expression ailleurs dans le montage.
    #[serde(default)]
    pub everywhere: bool,
}

/// Ce qu'une correction a changé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Reworded {
    /// Passages corrigés, celui qui est désigné compris.
    pub passages: usize,
    pub captions: usize,
}

impl Engine {
    /// Réécrit quelques mots, puis les sous-titres qui les montrent. Un sous-titre déjà
    /// retouché à la main reste tel quel.
    pub async fn reword(&self, wanted: &Rewording, origin: Origin) -> Result<Reworded> {
        let Rewording { from, count, .. } = *wanted;
        let before = self.timeline_words();
        let mut transcript = self.transcript(from.media_id)?;

        let range = from.index..from.index.saturating_add(count);
        if range.is_empty() || range.end > transcript.words.len() {
            return Err(Error::invalid(
                "ces mots ne sont plus dans la transcription",
            ));
        }

        let heard: Vec<&str> = transcript.words[range.clone()]
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        let phrase = Replacement {
            from: bare(&heard.join(" ")).into(),
            to: bare(&wanted.text).into(),
        };

        // Écrit tel quel : la ponctuation était sous les yeux de l'utilisateur.
        let written = rewrite(&mut transcript.words, range, &wanted.text, false);
        let mut passages = 1;

        if wanted.everywhere {
            let fixed = from.index..from.index + written;
            passages += replace_elsewhere(&mut transcript.words, &phrase, fixed)?;

            for media_id in self.spoken_media() {
                if media_id != from.media_id {
                    passages += self.replace_in(media_id, &phrase).await?;
                }
            }
        }

        save_transcript(&self.dir(), from.media_id, &transcript).await?;
        let captions = self.refresh_captions(&before, origin)?;

        Ok(Reworded { passages, captions })
    }

    async fn replace_in(&self, media_id: Uuid, phrase: &Replacement) -> Result<usize> {
        // Un média pas encore transcrit n'a rien à corriger.
        let Ok(mut transcript) = self.transcript(media_id) else {
            return Ok(0);
        };

        let count = replace_elsewhere(&mut transcript.words, phrase, 0..0)?;
        if count > 0 {
            save_transcript(&self.dir(), media_id, &transcript).await?;
        }

        Ok(count)
    }

    /// Réécrit les sous-titres dont les paroles ne sont plus celles de `before`.
    fn refresh_captions(&self, before: &[Word], origin: Origin) -> Result<usize> {
        let after = self.timeline_words();

        self.change(|editor| {
            if captions_locked(&editor.project) {
                return Ok(0);
            }

            let mut changed = 0;
            let mut clips = Vec::new();

            for clip in caption_clips(&editor.project) {
                let (old, new) = (said_in(&clip, before), said_in(&clip, &after));

                if same_text(&old, &new) || !shows(&clip, &old) {
                    clips.push(clip);
                } else {
                    changed += 1;
                    clips.extend(retold(&clip, &new));
                }
            }

            if changed > 0 {
                let command = Batch::new(
                    "Corriger les sous-titres".into(),
                    vec![Box::new(SetCaptions::new(clips))],
                );
                editor
                    .history
                    .execute(&mut editor.project, Box::new(command), origin)?;
            }

            Ok(changed)
        })
    }
}

/// L'expression sans la ponctuation qui la suit.
fn bare(text: &str) -> &str {
    text.trim()
        .trim_end_matches(|c: char| !c.is_alphanumeric())
        .trim_end()
}

fn said_in(clip: &Clip, words: &[Word]) -> Vec<Word> {
    words
        .iter()
        .filter(|w| w.start >= clip.start - SLACK && w.start < clip.end() - SLACK)
        .cloned()
        .collect()
}

fn same_text(a: &[Word], b: &[Word]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.text == b.text)
}

/// Le sous-titre montre-t-il ces mots, sans retouche ?
fn shows(clip: &Clip, words: &[Word]) -> bool {
    let shown = clip.text.as_ref().map_or("", |t| t.content.as_str());
    let shown = shown.split_whitespace().map(speech::normalize);

    shown
        .filter(|w| !w.is_empty())
        .eq(words.iter().flat_map(|w| {
            w.text
                .split_whitespace()
                .map(speech::normalize)
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
        }))
}

/// Le même sous-titre avec ces mots, ou rien s'il n'en reste aucun.
fn retold(clip: &Clip, words: &[Word]) -> Option<Clip> {
    let style = clip.text.clone()?;
    let content: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    let word_times = words
        .iter()
        .map(|w| (w.start - clip.start).max(0.0))
        .collect();

    (!words.is_empty()).then(|| Clip {
        text: Some(TextStyle {
            content: content.join(" "),
            word_times,
            ..style
        }),
        ..clip.clone()
    })
}
