//! La voix : analyse, transcription, sous-titres, nettoyage et silences.

use super::*;

/// Ce qui est dit dans le montage, en temps de la timeline.
#[derive(Debug, Clone, Serialize)]
pub struct Speech {
    pub words: Vec<Word>,
    pub findings: Vec<Finding>,

    /// Tout est transcrit.
    pub complete: bool,
}

impl Engine {
    /// Silences d'un média, en temps du média.
    pub async fn detect_silences(
        &self,
        media_id: Uuid,
        threshold_db: f64,
        min_duration: f64,
    ) -> Result<Vec<Silence>> {
        let (path, duration) = self.audio_source(media_id)?;
        analysis::detect_silences(&self.ffmpeg, &path, duration, threshold_db, min_duration).await
    }

    pub async fn loudness(&self, media_id: Uuid) -> Result<Loudness> {
        let (path, _) = self.audio_source(media_id)?;
        analysis::loudness(&self.ffmpeg, &path).await
    }

    pub(super) fn audio_source(&self, media_id: Uuid) -> Result<(PathBuf, f64)> {
        let editor = lock(&self.editor);
        let media = editor.project.media(media_id)?;

        if !media.has_audio {
            return Err(Error::invalid(format!(
                "« {} » n'a pas de son",
                media.file_name()
            )));
        }

        Ok((editor.dir.join(&media.path), media.duration))
    }

    // --- Paroles ----------------------------------------------------------

    /// Lance la transcription d'un média en arrière-plan.
    pub fn start_transcription(
        self: &Arc<Self>,
        media_id: Uuid,
        language: Option<&str>,
    ) -> Result<Job> {
        let whisper = Whisper::discover(&self.tool_dirs)?;
        let language = check_language(language)?;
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
                let transcript = whisper.run(&work, &language, &cancel, progress).await?;
                save_transcript(&dir, media_id, &transcript).await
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
        let media = project.media(media_id)?;

        read_transcript(&dir, media_id).ok_or_else(|| {
            Error::invalid(format!(
                "« {} » n'est pas encore transcrit",
                media.file_name()
            ))
        })
    }

    /// Paroles du montage, en temps de la timeline.
    pub fn timeline_words(&self) -> Vec<Word> {
        let (dir, project) = self.snapshot();
        speech::timeline_words(&project, |id| read_transcript(&dir, id))
    }

    /// Hésitations, reprises et longues pauses du montage.
    pub fn find_hesitations(&self) -> Vec<Finding> {
        speech::find_hesitations(&self.timeline_words())
    }

    /// Remplace les sous-titres par les paroles déjà transcrites. Retourne leur nombre.
    pub fn add_captions(
        &self,
        limits: CaptionLimits,
        style: TextPatch,
        origin: Origin,
    ) -> Result<usize> {
        // De nouveaux sous-titres gardent l'allure des précédents.
        let project = self.state().project;
        let current = project
            .tracks
            .iter()
            .filter(|t| t.role == TrackRole::Captions)
            .flat_map(|t| &t.clips)
            .find_map(|c| c.text.clone());

        let base = match current {
            Some(style) => style,
            None => styles::preset(styles::CAPTIONS)?.apply(TextStyle::default())?,
        };

        let style = style.apply(base)?;
        let clips = speech::captions(&self.timeline_words(), limits, &style);

        if clips.is_empty() {
            return Err(Error::invalid("aucune parole transcrite sur la timeline"));
        }

        let count = clips.len();
        self.change(|editor| {
            let command = Box::new(SetCaptions::new(clips));
            editor.history.execute(&mut editor.project, command, origin)
        })?;

        Ok(count)
    }

    /// Médias parlés du montage qui ne sont pas transcrits.
    fn untranscribed(&self) -> HashSet<Uuid> {
        let (dir, project) = self.snapshot();

        speech::speech_clips(&project)
            .iter()
            .filter_map(|c| c.media_id)
            .filter(|id| read_transcript(&dir, *id).is_none())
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
            let job = self.start_transcription(media_id, None)?;
            self.wait_job(job.id).await?;
        }

        if self.timeline_words().is_empty() {
            return Err(Error::invalid("aucune parole dans le montage"));
        }

        Ok(())
    }

    /// Transcrit ce qui ne l'est pas, puis sous-titre le montage.
    pub async fn caption_timeline(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        self.transcribe_timeline().await?;
        self.add_captions(CaptionLimits::default(), TextPatch::default(), origin)
    }

    // --- Nettoyage de la voix ---------------------------------------------

    /// Nettoie la voix de tout le montage. Retourne le nombre de médias nettoyés.
    pub async fn clean_timeline(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        let (_, project) = self.snapshot();
        let media: HashSet<Uuid> = speech::speech_clips(&project)
            .iter()
            .filter_map(|c| c.media_id)
            .filter(|id| project.media(*id).is_ok_and(|m| !is_clean(m)))
            .collect();

        if media.is_empty() {
            return Err(Error::invalid("aucune voix à nettoyer sur la timeline"));
        }

        for id in &media {
            let job = self.start_cleaning(*id, origin)?;
            self.wait_job(job.id).await?;
        }

        Ok(media.len())
    }

    /// Nettoie le son d'un média en arrière-plan : la copie nettoyée le remplace dans
    /// tous les clips.
    pub fn start_cleaning(self: &Arc<Self>, media_id: Uuid, origin: Origin) -> Result<Job> {
        self.audio_source(media_id)?;
        let (session, dir, media) = {
            let editor = lock(&self.editor);
            let media = editor.project.media(media_id)?.clone();

            (editor.session, editor.dir.clone(), media)
        };

        let label = media.file_name();

        if is_clean(&media) {
            return Err(Error::invalid(format!("« {label} » est déjà nettoyé")));
        }

        if media.duration > denoise::MAX_DURATION {
            return Err(Error::invalid(
                "ce média est trop long à nettoyer (30 minutes au plus)",
            ));
        }

        if self.jobs.is_running(JobKind::Clean, &label) {
            return Err(Error::invalid("ce nettoyage est déjà en cours"));
        }

        let (job, cancel) = self.start_job(JobKind::Clean, label);
        let (engine, id) = (Arc::clone(self), job.id);

        tokio::spawn(async move {
            let result = engine
                .clean(session, &dir, &media, origin, id, &cancel)
                .await;

            engine.finish_job(id, result.map(|()| None));
        });

        Ok(job)
    }

    async fn clean(
        self: &Arc<Self>,
        session: u64,
        dir: &Path,
        media: &MediaItem,
        origin: Origin,
        job: Uuid,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let work = dir
            .join(CACHE_DIR)
            .join("tmp")
            .join(Uuid::new_v4().to_string());

        let made = self.clean_copy(dir, &work, media, job, cancel).await;
        let _ = tokio::fs::remove_dir_all(&work).await;
        let item = made?;

        if let Some(transcript) = read_transcript(dir, media.id) {
            save_transcript(dir, item.id, &transcript).await?;
        }

        let result = self.change(|editor| {
            if editor.session != session {
                return Err(Error::Cancelled);
            }

            let commands: Vec<Box<dyn EditCommand>> = vec![
                Box::new(ImportMedia::new(item.clone())),
                Box::new(ReplaceMedia::new(media.id, item.id)),
            ];

            let command = Box::new(Batch::new("Nettoyer la voix".into(), commands));
            editor.history.execute(&mut editor.project, command, origin)
        });

        if result.is_err() {
            let _ = tokio::fs::remove_file(dir.join(&item.path)).await;
        }

        result?;
        self.derive_missing();

        Ok(())
    }

    /// Crée dans `media/` une copie de `media` au son nettoyé.
    async fn clean_copy(
        self: &Arc<Self>,
        dir: &Path,
        work: &Path,
        media: &MediaItem,
        job: Uuid,
        cancel: &CancellationToken,
    ) -> Result<MediaItem> {
        let media_dir = dir.join(MEDIA_DIR);
        tokio::fs::create_dir_all(work).await?;
        tokio::fs::create_dir_all(&media_dir).await?;
        let source = dir.join(&media.path);
        let (raw, clean) = (work.join("in.f32"), work.join("out.f32"));
        self.ffmpeg.raw_audio(&source, &raw, cancel).await?;

        let (engine, token, to) = (Arc::clone(self), cancel.clone(), clean.clone());
        tokio::task::spawn_blocking(move || {
            denoise::denoise_file(&raw, &to, |value| {
                engine.job_progress(job, 0.9 * value);
                !token.is_cancelled()
            })
        })
        .await
        .map_err(|error| Error::invalid(format!("nettoyage interrompu : {error}")))??;

        let ext = match media.path.extension().and_then(|e| e.to_str()) {
            _ if !media.has_video() => "wav",
            Some(ext) if ["mp4", "mov", "m4v"].contains(&ext.to_ascii_lowercase().as_str()) => ext,
            _ => "mkv",
        };

        let partial = work.join(format!("clean.{ext}"));
        let video = media.has_video().then_some(source.as_path());
        self.ffmpeg
            .clean_audio(&clean, video, &partial, media.duration, cancel)
            .await?;

        let stem = media.path.file_stem().unwrap_or_default().to_string_lossy();
        let stem = format!("{}{}", paths::sanitize_file_stem(&stem), denoise::SUFFIX);
        let target = paths::unique_path(&media_dir, &stem, ext);
        tokio::fs::rename(&partial, &target).await?;

        Ok(MediaItem {
            id: Uuid::new_v4(),
            path: Path::new(MEDIA_DIR).join(file_name(&target)),
            proxy_path: None,
            thumbnail_path: None,
            ..media.clone()
        })
    }

    /// Coupe les silences de la voix sur toute la timeline. Retourne la durée gagnée.
    pub async fn cut_silences(&self, origin: Origin) -> Result<f64> {
        let before = self.state();
        let mut ranges: Vec<TimeRange> = Vec::new();

        for clip in speech::speech_clips(&before.project) {
            if let Some(media_id) = clip.media_id {
                let silences = self.detect_silences(media_id, -35.0, 0.5).await?;
                ranges.extend(speech::silences_to_cut(clip, &silences));
            }
        }

        if ranges.is_empty() {
            return Err(Error::invalid("aucun silence à couper"));
        }

        let ranges = ranges.iter().map(|r| (r.start, r.end)).collect();
        let duration = self.change(|editor| {
            // Pas la révision : un proxy terminé entre-temps la change aussi.
            if editor.project.tracks != before.project.tracks {
                return Err(Error::invalid("le montage a changé pendant l'analyse"));
            }

            let command = Box::new(CutRanges::new(ranges));
            editor
                .history
                .execute(&mut editor.project, command, origin)?;

            Ok(editor.project.duration())
        })?;

        Ok(before.duration - duration)
    }

    async fn wait_job(&self, id: Uuid) -> Result<()> {
        loop {
            let job = self.jobs.get(id)?;
            match job.status {
                JobStatus::Running => tokio::time::sleep(Duration::from_millis(200)).await,
                JobStatus::Done => return Ok(()),
                JobStatus::Cancelled => return Err(Error::Cancelled),
                JobStatus::Failed => return Err(Error::invalid(job.error.unwrap_or_default())),
            }
        }
    }
}

fn is_clean(media: &MediaItem) -> bool {
    media.file_name().contains(denoise::SUFFIX)
}

fn transcript_file(dir: &Path, media_id: Uuid) -> PathBuf {
    dir.join(CACHE_DIR)
        .join(TRANSCRIPTS_DIR)
        .join(format!("{media_id}.json"))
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
