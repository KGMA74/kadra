//! Rendu de la timeline par ffmpeg.

mod ass;
pub mod graph;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    ffmpeg::Ffmpeg,
    model::{MediaItem, Project},
    storage::CACHE_DIR,
    Error, Result,
};

use graph::{Plan, FONT_FILE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    #[serde(rename = "shorts_9x16")]
    Shorts,
    #[serde(rename = "youtube_16x9")]
    Youtube,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Aperçu 540p, rapide.
    Preview,
    Export(Preset),
}

impl Preset {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Shorts => "shorts",
            Self::Youtube => "youtube",
        }
    }
}

impl Quality {
    fn size(self, project: &Project) -> (u32, u32) {
        match self {
            Self::Preview => fit_short_side(project, 540),
            Self::Export(Preset::Shorts) => (1080, 1920),
            Self::Export(Preset::Youtube) => (1920, 1080),
        }
    }

    fn encoding(self) -> &'static [&'static str] {
        match self {
            Self::Preview => &["-preset", "veryfast", "-crf", "27", "-b:a", "128k"],
            Self::Export(_) => &["-preset", "medium", "-crf", "18", "-b:a", "192k"],
        }
    }
}

fn even(value: f64) -> u32 {
    ((value / 2.0).round() as u32 * 2).max(2)
}

fn fit_short_side(project: &Project, side: u32) -> (u32, u32) {
    let ratio = f64::from(side) / f64::from(project.width.min(project.height));
    (
        even(f64::from(project.width) * ratio),
        even(f64::from(project.height) * ratio),
    )
}

/// Dossier de travail supprimé à la fin du rendu.
struct WorkDir(PathBuf);

impl WorkDir {
    fn prepare(project_dir: &Path, plan: &Plan) -> Result<Self> {
        let dir = project_dir
            .join(CACHE_DIR)
            .join("tmp")
            .join(Uuid::new_v4().to_string());

        std::fs::create_dir_all(&dir)?;
        let work = Self(dir);
        std::fs::write(work.0.join("graph.txt"), &plan.graph)?;

        for (index, text) in plan.texts.iter().enumerate() {
            std::fs::write(work.0.join(graph::text_file(index)), text)?;
        }

        if let Some(script) = &plan.subtitles {
            std::fs::write(work.0.join(ass::FILE), script)?;
        }

        if !plan.texts.is_empty() || plan.subtitles.is_some() {
            std::fs::copy(find_font()?, work.0.join(FONT_FILE))?;
        }

        Ok(work)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, dir = %self.0.display(), "dossier temporaire non supprimé");
        }
    }
}

fn find_font() -> Result<PathBuf> {
    const CANDIDATES: [&str; 5] = [
        "C:/Windows/Fonts/arialbd.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ];

    CANDIDATES
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .ok_or_else(|| Error::invalid("aucune police système trouvée pour les textes"))
}

fn input_args(project: &Project, project_dir: &Path, plan: &Plan) -> Result<Vec<OsString>> {
    let mut args: Vec<OsString> = Vec::new();
    for input in &plan.inputs {
        let media = project.media(input.media_id)?;
        let path = project_dir.join(&media.path);

        if !path.is_file() {
            return Err(Error::invalid(format!(
                "fichier manquant : {}",
                media.path.display()
            )));
        }

        args.extend(["-protocol_whitelist", "file,pipe"].map(OsString::from));
        if !media.still {
            let (seek, duration) = (
                format!("{:.6}", input.seek),
                format!("{:.6}", input.duration),
            );

            args.extend(["-ss", &seek, "-t", &duration].map(OsString::from));
        }

        args.extend(["-i".into(), path.into()]);
    }

    args.extend(["-/filter_complex", "graph.txt", "-map", "[vout]"].map(OsString::from));
    Ok(args)
}

/// Rend la timeline dans `target` (MP4 H.264/AAC).
pub async fn render(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    quality: Quality,
    target: &Path,
    cancel: &CancellationToken,
    on_progress: impl FnMut(f64),
) -> Result<()> {
    let plan = graph::timeline(project, quality.size(project))?;
    let work = WorkDir::prepare(project_dir, &plan)?;

    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    // Rendu dans le dossier de travail : la cible n'apparaît qu'une fois complète.
    let partial = work.0.join("out.mp4");

    let mut args = input_args(project, project_dir, &plan)?;
    args.extend(["-map", "[aout]", "-c:v", "libx264", "-c:a", "aac"].map(OsString::from));
    args.extend(quality.encoding().iter().map(OsString::from));
    args.extend(["-r", &project.fps.to_string(), "-movflags", "+faststart"].map(OsString::from));
    args.push(partial.clone().into());

    ffmpeg
        .run_with_progress(args, &work.0, plan.duration, cancel, on_progress)
        .await?;

    tokio::fs::rename(&partial, target).await?;
    Ok(())
}

/// Image PNG de la timeline à un instant donné.
pub async fn frame_png(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    time: f64,
) -> Result<Vec<u8>> {
    let plan = graph::frame(project, time, fit_short_side(project, 540))?;
    let work = WorkDir::prepare(project_dir, &plan)?;
    let mut args = input_args(project, project_dir, &plan)?;
    args.extend(["-frames:v", "1", "-update", "1", "frame.png"].map(OsString::from));
    ffmpeg
        .run_with_progress(args, &work.0, 1.0, &CancellationToken::new(), |_| {})
        .await?;

    Ok(tokio::fs::read(work.0.join("frame.png")).await?)
}

/// Instants régulièrement répartis, au milieu de chaque tranche.
pub fn sheet_times(
    media: &MediaItem,
    start: Option<f64>,
    end: Option<f64>,
    count: usize,
) -> Result<Vec<f64>> {
    let from = start.unwrap_or(0.0).max(0.0);
    let to = end.unwrap_or(media.duration).min(media.duration);

    if !from.is_finite() || !to.is_finite() || to <= from {
        return Err(Error::invalid("l'intervalle demandé est vide"));
    }

    let count = count.clamp(1, 24);
    let slice = (to - from) / count as f64;
    // Garde une marge : rien à décoder après la dernière image.
    let last = (media.duration - 0.1).max(0.0);
    Ok((0..count)
        .map(|i| (from + slice * (i as f64 + 0.5)).min(last))
        .collect())
}

/// Planche d'images d'un média.
pub async fn sheet_jpg(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    media: &MediaItem,
    times: &[f64],
) -> Result<Vec<u8>> {
    let plan = graph::sheet(media, times);
    let work = WorkDir::prepare(project_dir, &plan)?;
    let mut args = input_args(project, project_dir, &plan)?;
    args.extend(["-frames:v", "1", "-update", "1", "-q:v", "4", "sheet.jpg"].map(OsString::from));
    ffmpeg
        .run_with_progress(args, &work.0, 1.0, &CancellationToken::new(), |_| {})
        .await?;

    Ok(tokio::fs::read(work.0.join("sheet.jpg")).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_times_cover_the_interval() {
        let media = &crate::model::tests::sample().media[0];
        let times = sheet_times(media, None, None, 4).unwrap();
        assert_eq!(times, [2.5, 7.5, 12.5, 17.5]);
        assert_eq!(sheet_times(media, Some(4.0), Some(6.0), 1).unwrap(), [5.0]);
        assert!(sheet_times(media, Some(6.0), Some(4.0), 1).is_err());
        assert_eq!(sheet_times(media, None, None, 999).unwrap().len(), 24);
    }

    #[test]
    fn preview_size_is_540p() {
        let p = Project::new("a");
        assert_eq!(Quality::Preview.size(&p), (540, 960));
    }
}
