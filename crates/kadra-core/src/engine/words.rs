//! Les paroles : transcription, corrections et sous-titres.

use super::{
    corrections::{edit_words, replace_phrase},
    *,
};
use crate::{model::Clip, render::room::Room};

/// Ce qui est dit dans le montage, en temps de la timeline.
#[derive(Debug, Clone, Serialize)]
pub struct Speech {
    pub words: Vec<Word>,

    /// D'où vient chaque mot, dans le même ordre.
    pub sources: Vec<WordSource>,
    pub findings: Vec<Finding>,

    /// Tout est transcrit.
    pub complete: bool,

    /// Nombre de médias où l'on parle.
    pub media: usize,
}

/// Place d'un mot dans la transcription de son média.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordSource {
    pub media_id: Uuid,
    pub index: usize,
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

    /// Médias du montage où l'on parle.
    pub(super) fn spoken_media(&self) -> HashSet<Uuid> {
        speech::speech_clips(&self.state().project)
            .iter()
            .filter_map(|c| c.media_id)
            .collect()
    }

    /// Ceux qui ne sont pas transcrits.
    fn untranscribed(&self) -> HashSet<Uuid> {
        let (dir, project) = self.snapshot();
        let mut media = self.spoken_media();
        media.retain(|id| transcript_of(&dir, &project, *id).is_none());

        media
    }

    /// Ce qui est dit dans le montage.
    pub fn speech(&self) -> Speech {
        let (dir, project) = self.snapshot();
        let said = speech::sourced_words(&project, |id| transcript_of(&dir, &project, id));
        let (words, sources): (Vec<Word>, Vec<WordSource>) = said
            .into_iter()
            .map(|(word, (media_id, index))| (word, WordSource { media_id, index }))
            .unzip();

        Speech {
            findings: speech::find_hesitations(&words),
            words,
            sources,
            complete: self.untranscribed().is_empty(),
            media: self.spoken_media().len(),
        }
    }

    /// Transcrit ce qui ne l'est pas ; avec `again`, tout le montage.
    pub async fn transcribe_timeline(self: &Arc<Self>, hints: &Hints, again: bool) -> Result<()> {
        let media = if again {
            self.spoken_media()
        } else {
            self.untranscribed()
        };

        if hints.script.is_some() && media.len() > 1 {
            return Err(Error::invalid(
                "le texte lu ne sert que si le montage n'a qu'un enregistrement de voix",
            ));
        }

        for media_id in media {
            let job = self.start_transcription(media_id, hints.clone())?;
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
    pub async fn caption_timeline(
        self: &Arc<Self>,
        hints: &Hints,
        origin: Origin,
    ) -> Result<usize> {
        self.transcribe_timeline(hints, false).await?;
        self.add_captions(CaptionLimits::default(), TextPatch::default(), None, origin)
    }
}

fn transcript_file(dir: &Path, media_id: Uuid) -> PathBuf {
    dir.join(CACHE_DIR)
        .join(TRANSCRIPTS_DIR)
        .join(format!("{media_id}.json"))
}

/// Paroles d'un média ; à défaut, celles du média dont il est la copie nettoyée.
pub(super) fn transcript_of(dir: &Path, project: &Project, media_id: Uuid) -> Option<Transcript> {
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

fn read_transcript(dir: &Path, media_id: Uuid) -> Option<Transcript> {
    let json = std::fs::read(transcript_file(dir, media_id)).ok()?;
    serde_json::from_slice(&json).ok()
}

pub(super) async fn save_transcript(
    dir: &Path,
    media_id: Uuid,
    transcript: &Transcript,
) -> Result<()> {
    let target = transcript_file(dir, media_id);
    tokio::fs::create_dir_all(dir.join(CACHE_DIR).join(TRANSCRIPTS_DIR)).await?;
    let partial = target.with_extension("part");
    tokio::fs::write(&partial, serde_json::to_vec(transcript)?).await?;
    tokio::fs::rename(&partial, &target).await?;

    Ok(())
}
