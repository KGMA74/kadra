//! La voix : analyse, nettoyage et silences.

use super::*;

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
            let job = self.start_cleaning(*id, true, origin)?;
            self.wait_job(job.id).await?;
        }

        Ok(media.len())
    }

    /// Nettoie le son d'un média en arrière-plan. Avec `replace`, la copie nettoyée prend
    /// sa place dans tous les clips ; sinon elle s'ajoute seulement aux médias.
    pub fn start_cleaning(
        self: &Arc<Self>,
        media_id: Uuid,
        replace: bool,
        origin: Origin,
    ) -> Result<Job> {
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
                .clean(session, &dir, &media, (replace, origin), id, &cancel)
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
        (replace, origin): (bool, Origin),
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

        let result = self.change(|editor| {
            if editor.session != session {
                return Err(Error::Cancelled);
            }

            let mut commands: Vec<Box<dyn EditCommand>> =
                vec![Box::new(ImportMedia::new(item.clone()))];

            if replace {
                commands.push(Box::new(ReplaceMedia::new(media.id, item.id)));
            }

            let command = Box::new(Batch::new("Nettoyer la voix".into(), commands));
            editor.history.execute(&mut editor.project, command, origin)
        });

        if result.is_err() {
            let _ = tokio::fs::remove_file(dir.join(&item.path)).await;
        }

        result?;
        self.jobs.created(job, item.id);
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
            cleaned_from: Some(media.id),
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

    pub(super) async fn wait_job(&self, id: Uuid) -> Result<()> {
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
    media.cleaned_from.is_some() || media.file_name().contains(denoise::SUFFIX)
}
