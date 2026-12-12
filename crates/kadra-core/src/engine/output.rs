//! Ce qui sort du montage : images, aperçus et exports.

use super::*;

impl Engine {
    /// Image PNG de la timeline (petit côté de 540 px).
    pub async fn frame_png(&self, time: f64) -> Result<Vec<u8>> {
        let (dir, project) = self.snapshot();
        render::frame_png(&self.ffmpeg, &project, &dir, time).await
    }

    /// Planche JPEG d'images d'un média, réparties entre deux instants de la source.
    pub async fn media_sheet(
        &self,
        media_id: Uuid,
        start: Option<f64>,
        end: Option<f64>,
        count: usize,
    ) -> Result<Vec<u8>> {
        let (dir, project) = self.snapshot();
        let media = project.media(media_id)?;

        if !media.has_video() {
            return Err(Error::invalid(format!(
                "« {} » n'a pas d'image",
                media.file_name()
            )));
        }

        let times = if media.still {
            vec![0.0]
        } else {
            render::sheet_times(media, start, end, count)?
        };

        render::sheet_jpg(&self.ffmpeg, &project, &dir, media, &times).await
    }

    /// Niveaux de la voix et de la musique au fil du montage.
    pub async fn analyze_mix(&self) -> Result<MixReport> {
        let (dir, project) = self.snapshot();
        render::mix::analyze(&self.ffmpeg, &project, &dir)
            .await?
            .ok_or_else(|| Error::invalid("le montage n'a pas de son"))
    }

    /// Lance un rendu en arrière-plan. Les exports vont dans `exports/`.
    pub fn start_render(self: &Arc<Self>, quality: Quality, name: Option<&str>) -> Result<Job> {
        let (dir, project) = self.snapshot();
        render::graph::timeline(&project, (project.width, project.height))?;

        let (kind, label) = match quality {
            Quality::Preview => (JobKind::Preview, "Aperçu 540p".to_owned()),
            Quality::Excerpt { start, end } => {
                let (from, to) = (start as f64 / 1000.0, end as f64 / 1000.0);
                if start + 100 > end || from >= project.duration() {
                    return Err(Error::invalid(format!(
                        "passage invalide : de {from:.2} à {to:.2} s"
                    )));
                }

                (JobKind::Preview, "Aperçu d'un passage".to_owned())
            }
            Quality::Export(options) => {
                options.validate()?;
                let preset = options.preset;
                let name = name
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or(&project.name);

                let name = name.trim().trim_end_matches(".mp4");
                let label = paths::sanitize_file_stem(&format!("{name}-{}", preset.slug()));

                (JobKind::Export, label)
            }
        };

        if self.jobs.is_running(kind, &label) {
            return Err(Error::invalid("ce rendu est déjà en cours"));
        }

        let (job, cancel) = self.start_job(kind, label.clone());
        let (engine, id) = (Arc::clone(self), job.id);

        tokio::spawn(async move {
            let target = match quality {
                Quality::Preview => dir.join(CACHE_DIR).join("preview.mp4"),
                Quality::Excerpt { .. } => dir.join(CACHE_DIR).join("preview-part.mp4"),
                Quality::Export(_) => paths::unique_path(&dir.join(EXPORT_DIR), &label, "mp4"),
            };

            let progress = |value| engine.job_progress(id, value);
            let result = render::render(
                &engine.ffmpeg,
                &project,
                &dir,
                quality,
                &target,
                &cancel,
                progress,
            )
            .await;
            engine.finish_job(id, result.map(|()| Some(target)));
        });

        Ok(job)
    }
}
