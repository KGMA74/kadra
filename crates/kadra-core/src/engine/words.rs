//! Les paroles : transcription, corrections et sous-titres.

use super::*;
use crate::{align, model::Clip, render::room::Room};

/// Ce qui est dit dans le montage, en temps de la timeline.
#[derive(Debug, Clone, Serialize)]
pub struct Speech {
    pub words: Vec<Word>,
    pub findings: Vec<Finding>,

    /// Tout est transcrit.
    pub complete: bool,
}

/// Expression à remplacer dans une transcription.
#[derive(Debug, Clone, Deserialize)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

/// Nouveau texte d'un mot, désigné par son rang ; vide pour le retirer.
#[derive(Debug, Clone, Deserialize)]
pub struct WordEdit {
    pub index: usize,
    pub text: String,
}

/// Ce qu'une correction a changé.
#[derive(Debug, Clone, Serialize)]
pub struct Corrections {
    /// Nombre de fois où chaque expression a été trouvée.
    pub replaced: Vec<usize>,
    pub words: usize,
}

impl Engine {
    /// Lance la transcription d'un média en arrière-plan.
    pub fn start_transcription(self: &Arc<Self>, media_id: Uuid, hints: Hints) -> Result<Job> {
        let whisper = Whisper::discover(&self.tool_dirs)?;
        let hints = hints.checked()?;
        let (source, _) = self.audio_source(media_id)?;
        let (dir, project) = self.snapshot();
        let label = project.media(media_id)?.file_name();

        if self.jobs.is_running(JobKind::Transcribe, &label) {
            return Err(Error::invalid("cette transcription est déjà en cours"));
        }

        let (job, cancel) = self.start_job(JobKind::Transcribe, label);
        let (engine, id) = (Arc::clone(self), job.id);

        tokio::spawn(async move {
            let work = dir
                .join(CACHE_DIR)
                .join("tmp")
                .join(Uuid::new_v4().to_string());

            let result = async {
                tokio::fs::create_dir_all(&work).await?;
                let wav = work.join("audio.wav");
                engine.ffmpeg.speech_wav(&source, &wav).await?;
                let progress = |value| engine.job_progress(id, value);
                let transcript = whisper.run(&work, &hints, &cancel, progress).await?;
                save_transcript(&dir, media_id, &hints.correct(transcript)?).await
            }
            .await;
            let _ = tokio::fs::remove_dir_all(&work).await;
            engine.finish_job(id, result.map(|()| None));
        });

        Ok(job)
    }

    /// Paroles d'un média déjà transcrit, en temps du média.
    pub fn transcript(&self, media_id: Uuid) -> Result<Transcript> {
        let (dir, project) = self.snapshot();
        project.media(media_id)?;

        transcript_of(&dir, &project, media_id)
            .ok_or_else(|| Error::invalid(not_transcribed(&project, &[media_id])))
    }

    /// Corrige les mots d'un média sans toucher à leurs instants : d'abord ceux désignés par
    /// leur rang, puis les expressions.
    pub async fn fix_transcript(
        &self,
        media_id: Uuid,
        edits: &[WordEdit],
        replacements: &[Replacement],
    ) -> Result<Corrections> {
        let mut transcript = self.transcript(media_id)?;

        edit_words(&mut transcript.words, edits)?;
        let replaced = replacements
            .iter()
            .map(|r| replace_phrase(&mut transcript.words, r))
            .collect::<Result<_>>()?;

        save_transcript(&self.dir(), media_id, &transcript).await?;
        // Les paroles affichées ne font pas partie du projet : l'interface doit les relire.
        self.emit_project();

        Ok(Corrections {
            replaced,
            words: transcript.words.len(),
        })
    }

    /// Paroles du montage, en temps de la timeline.
    pub fn timeline_words(&self) -> Vec<Word> {
        let (dir, project) = self.snapshot();
        speech::timeline_words(&project, |id| transcript_of(&dir, &project, id))
    }

    /// Hésitations, reprises et longues pauses du montage.
    pub fn find_hesitations(&self) -> Vec<Finding> {
        speech::find_hesitations(&self.timeline_words())
    }

    /// Remplace les sous-titres par les paroles déjà transcrites. Avec `zone`, seuls ceux
    /// qui la touchent sont refaits. Retourne le nombre de sous-titres écrits.
    pub fn add_captions(
        &self,
        limits: CaptionLimits,
        style: TextPatch,
        zone: Option<(f64, f64)>,
        origin: Origin,
    ) -> Result<usize> {
        let (clips, kept) = self.draft_captions(limits, style, zone)?;

        let count = clips.len();
        self.change(|editor| {
            let command = Box::new(SetCaptions::new(kept.into_iter().chain(clips).collect()));
            editor.history.execute(&mut editor.project, command, origin)
        })?;

        Ok(count)
    }

    /// Comme `add_captions`, là où ils couvrent le moins ce qui est à l'écran. Retourne
    /// aussi la hauteur choisie.
    pub async fn add_captions_clear(
        &self,
        limits: CaptionLimits,
        mut style: TextPatch,
        zone: Option<(f64, f64)>,
        bottom: Option<f64>,
        origin: Origin,
    ) -> Result<(usize, Room)> {
        let (clips, _) = self.draft_captions(limits, style.clone(), zone)?;
        let room = self.free_caption_height(&clips, bottom).await?;

        style.y = Some(room.y);
        Ok((self.add_captions(limits, style, zone, origin)?, room))
    }

    /// Nouveaux sous-titres, et ceux qui restent tels quels.
    fn draft_captions(
        &self,
        limits: CaptionLimits,
        style: TextPatch,
        zone: Option<(f64, f64)>,
    ) -> Result<(Vec<Clip>, Vec<Clip>)> {
        // De nouveaux sous-titres gardent l'allure des précédents.
        let project = self.state().project;
        let base = match looks::current_look(&project) {
            Some(style) => style,
            None => styles::preset(styles::CAPTIONS)?.apply(TextStyle::default())?,
        };

        let style = style.apply(base)?;
        let words = self.timeline_words();
        let (clips, kept) = match zone {
            None => (speech::captions(&words, limits, &style), Vec::new()),
            Some(zone) => speech::captions_in(&project, &words, zone, limits, &style)?,
        };

        // Une zone peut être devenue silencieuse ; pas tout le montage.
        if clips.is_empty() && (zone.is_none() || words.is_empty()) {
            return Err(Error::invalid(self.why_no_words()));
        }

        Ok((clips, kept))
    }

    /// Pourquoi le montage n'a pas de paroles, et quoi faire.
    fn why_no_words(&self) -> String {
        let (_, project) = self.snapshot();

        if let Some(track) = speech::muted_voice(&project) {
            return format!(
                "la piste « {} » est muette, ses paroles sont ignorées : rétablis d'abord son son",
                track.name
            );
        }

        let missing: Vec<Uuid> = self.untranscribed().into_iter().collect();
        if missing.is_empty() {
            "aucune parole transcrite sur la timeline".into()
        } else {
            not_transcribed(&project, &missing)
        }
    }

    /// Médias parlés du montage qui ne sont pas transcrits.
    fn untranscribed(&self) -> HashSet<Uuid> {
        let (dir, project) = self.snapshot();

        speech::speech_clips(&project)
            .iter()
            .filter_map(|c| c.media_id)
            .filter(|id| transcript_of(&dir, &project, *id).is_none())
            .collect()
    }

    /// Ce qui est dit dans le montage.
    pub fn speech(&self) -> Speech {
        let words = self.timeline_words();

        Speech {
            findings: speech::find_hesitations(&words),
            words,
            complete: self.untranscribed().is_empty(),
        }
    }

    /// Transcrit ce qui ne l'est pas.
    pub async fn transcribe_timeline(self: &Arc<Self>) -> Result<()> {
        for media_id in self.untranscribed() {
            let job = self.start_transcription(media_id, Hints::default())?;
            self.wait_job(job.id).await?;
        }

        if self.timeline_words().is_empty() {
            return Err(Error::invalid(
                match speech::muted_voice(&self.state().project) {
                    Some(_) => self.why_no_words(),
                    None => "aucune parole dans le montage".into(),
                },
            ));
        }

        Ok(())
    }

    /// Transcrit ce qui ne l'est pas, puis sous-titre le montage.
    pub async fn caption_timeline(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        self.transcribe_timeline().await?;
        self.add_captions(CaptionLimits::default(), TextPatch::default(), None, origin)
    }
}

fn transcript_file(dir: &Path, media_id: Uuid) -> PathBuf {
    dir.join(CACHE_DIR)
        .join(TRANSCRIPTS_DIR)
        .join(format!("{media_id}.json"))
}

/// Paroles d'un média ; à défaut, celles du média dont il est la copie nettoyée.
fn transcript_of(dir: &Path, project: &Project, media_id: Uuid) -> Option<Transcript> {
    read_transcript(dir, media_id).or_else(|| {
        let original = project.media(media_id).ok()?.cleaned_from?;
        read_transcript(dir, original)
    })
}

fn not_transcribed(project: &Project, media: &[Uuid]) -> String {
    let names: Vec<String> = media
        .iter()
        .filter_map(|id| project.media(*id).ok())
        .map(|m| format!("« {} » ({})", m.file_name(), m.id))
        .collect();

    format!(
        "pas encore transcrit : {}. Lance d'abord la transcription (transcribe)",
        names.join(", ")
    )
}

fn edit_words(words: &mut Vec<Word>, edits: &[WordEdit]) -> Result<()> {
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
        rewrite(words, edit.index..edit.index + 1, &edit.text);
    }

    Ok(())
}

/// Remplace une expression partout où elle est dite. Retourne le nombre de fois.
fn replace_phrase(words: &mut Vec<Word>, replacement: &Replacement) -> Result<usize> {
    let from: Vec<String> = align::split_words(&replacement.from)
        .iter()
        .map(|w| speech::normalize(w))
        .collect();

    if from.iter().all(String::is_empty) {
        return Err(Error::invalid("l'expression à remplacer est vide"));
    }

    let mut count = 0;
    let mut index = 0;

    while index + from.len() <= words.len() {
        let range = index..index + from.len();
        let same = words[range.clone()]
            .iter()
            .zip(&from)
            .all(|(word, wanted)| speech::normalize(&word.text) == *wanted);

        if same {
            index += rewrite(words, range, &replacement.to);
            count += 1;
        } else {
            index += 1;
        }
    }

    Ok(count)
}

/// Écrit `text` à la place de quelques mots, sur le même temps. La ponctuation finale est
/// gardée si le nouveau texte n'en a pas. Retourne le nombre de mots écrits.
fn rewrite(words: &mut Vec<Word>, range: std::ops::Range<usize>, text: &str) -> usize {
    let mut fresh = align::split_words(text);
    let old = &words[range.clone()];

    if let (Some(last), Some(before)) = (fresh.last_mut(), old.last()) {
        if last.ends_with(char::is_alphanumeric) {
            let end = before.text.trim_end_matches(|c: char| !c.is_alphanumeric());
            last.push_str(&before.text[end.len()..]);
        }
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
        match (old.first(), old.last()) {
            (Some(first), Some(last)) => align::spread(&fresh, first.start, last.end),
            _ => Vec::new(),
        }
    };

    words.splice(range, timed);
    fresh.len()
}

fn read_transcript(dir: &Path, media_id: Uuid) -> Option<Transcript> {
    let json = std::fs::read(transcript_file(dir, media_id)).ok()?;
    serde_json::from_slice(&json).ok()
}

async fn save_transcript(dir: &Path, media_id: Uuid, transcript: &Transcript) -> Result<()> {
    let target = transcript_file(dir, media_id);
    tokio::fs::create_dir_all(dir.join(CACHE_DIR).join(TRANSCRIPTS_DIR)).await?;
    let partial = target.with_extension("part");
    tokio::fs::write(&partial, serde_json::to_vec(transcript)?).await?;
    tokio::fs::rename(&partial, &target).await?;

    Ok(())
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
        words.join(" ")
    }

    fn replace(words: &mut Vec<Word>, from: &str, to: &str) -> usize {
        let replacement = Replacement {
            from: from.into(),
            to: to.into(),
        };
        replace_phrase(words, &replacement).unwrap()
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
    fn words_are_edited_by_rank() {
        let mut words = said("un euh trois quatre");
        let edit = |index, text: &str| WordEdit {
            index,
            text: text.into(),
        };

        edit_words(&mut words, &[edit(1, ""), edit(3, "quatre cinq")]).unwrap();
        assert_eq!(text(&words), "un trois quatre cinq");
        assert_eq!(words[1].start, 2.0);

        assert!(edit_words(&mut words, &[edit(4, "x")]).is_err());
        assert!(edit_words(&mut words, &[edit(0, "x"), edit(0, "y")]).is_err());
    }
}
