//! Rendu de la timeline par ffmpeg.

mod ass;
pub mod graph;
pub mod mix;
pub mod room;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    analysis,
    ffmpeg::{Encoder, Ffmpeg},
    fonts,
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

    /// À la taille du projet.
    #[serde(rename = "project")]
    Project,

    /// Vertical, à un débit que le site ne trouve pas trop lourd.
    #[serde(rename = "tiktok")]
    Tiktok,
    #[serde(rename = "reels")]
    Reels,
}

/// Mégabits par seconde possibles.
const BITRATES: std::ops::RangeInclusive<u32> = 1..=80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOptions {
    pub preset: Preset,

    /// Encoder avec la carte graphique, si elle le permet.
    pub hardware: bool,

    /// Amener le son au volume attendu par YouTube et TikTok.
    pub normalize: bool,

    /// Débit de l'image. Absent : celui du préréglage, ou à qualité constante.
    #[serde(default)]
    pub bitrate_mbps: Option<u32>,
}

impl ExportOptions {
    pub fn new(preset: Preset) -> Self {
        Self {
            preset,
            hardware: true,
            normalize: true,
            bitrate_mbps: None,
        }
    }

    fn bitrate(self) -> Option<u32> {
        self.bitrate_mbps.or(match self.preset {
            Preset::Tiktok | Preset::Reels => Some(12),
            _ => None,
        })
    }

    pub fn validate(self) -> Result<()> {
        match self.bitrate_mbps {
            Some(rate) if !BITRATES.contains(&rate) => {
                Err(Error::invalid("le débit va de 1 à 80 Mbit/s"))
            }
            _ => Ok(()),
        }
    }
}

/// Volume visé à l'export, en LUFS.
const TARGET_LUFS: f64 = -14.0;
/// Sous ce volume, le montage est silencieux : rien à amplifier.
const SILENCE_LUFS: f64 = -60.0;
const MAX_GAIN: f64 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Aperçu 540p, rapide.
    Preview,

    /// Aperçu d'un passage, en millisecondes.
    Excerpt {
        start: u64,
        end: u64,
    },
    Export(ExportOptions),
}

impl Preset {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Shorts => "shorts",
            Self::Youtube => "youtube",
            Self::Project => "video",
            Self::Tiktok => "tiktok",
            Self::Reels => "reels",
        }
    }
}

impl Quality {
    fn size(self, project: &Project) -> (u32, u32) {
        match self {
            Self::Preview | Self::Excerpt { .. } => fit_short_side(project, 540),
            Self::Export(options) => match options.preset {
                Preset::Shorts | Preset::Tiktok | Preset::Reels => (1080, 1920),
                Preset::Youtube => (1920, 1080),
                Preset::Project => (project.width, project.height),
            },
        }
    }

    /// Encodeurs à essayer, dans l'ordre.
    async fn encoders(self, ffmpeg: &Ffmpeg) -> Vec<Encoder> {
        match self {
            Self::Preview | Self::Excerpt { .. } => vec![Encoder {
                name: "libx264",
                options: &["-preset", "veryfast", "-crf", "27"],
            }],

            Self::Export(options) => {
                let hardware = match options.hardware {
                    true => ffmpeg.hardware_encoder().await,
                    false => None,
                };

                hardware.into_iter().chain([Encoder::SOFTWARE]).collect()
            }
        }
    }

    fn audio_bitrate(self) -> &'static str {
        match self {
            Self::Preview | Self::Excerpt { .. } => "128k",
            Self::Export(_) => "192k",
        }
    }
}

/// Réglages d'un encodeur pour un débit donné, à la place de sa qualité constante.
fn bitrate_args(encoder: Encoder, mbps: u32) -> Vec<String> {
    let mut args: Vec<String> = match encoder.name {
        "libx264" => vec!["-preset".into(), "medium".into()],
        "h264_nvenc" => vec!["-preset".into(), "p5".into(), "-rc".into(), "vbr".into()],
        "h264_amf" => vec![
            "-quality".into(),
            "quality".into(),
            "-rc".into(),
            "vbr_peak".into(),
        ],
        _ => Vec::new(),
    };

    let rates = [
        ("-b:v", mbps),
        ("-maxrate", mbps * 3 / 2),
        ("-bufsize", mbps * 2),
    ];
    for (option, rate) in rates {
        args.extend([option.into(), format!("{}k", rate.max(1) * 1000)]);
    }

    args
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

        for (name, content) in &plan.files {
            std::fs::write(work.0.join(name), content)?;
        }

        if !plan.files.is_empty() {
            std::fs::copy(find_font()?, work.0.join(FONT_FILE))?;
        }

        for font in fonts::BUNDLED.iter() {
            let mention = format!(",{},", font.name);
            if plan.files.iter().any(|(_, text)| text.contains(&mention)) {
                std::fs::write(work.0.join(font.file), font.data)?;
            }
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

    Ok(args)
}

/// Entrées, graphe et image d'un rendu.
fn video_args(project: &Project, project_dir: &Path, plan: &Plan) -> Result<Vec<OsString>> {
    let mut args = input_args(project, project_dir, plan)?;
    args.extend(["-/filter_complex", "graph.txt", "-map", "[vout]"].map(OsString::from));

    Ok(args)
}

/// Son du montage tel que l'export le mélange, avant sa mise au volume. Absent s'il est
/// muet.
pub async fn measure_loudness(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
) -> Result<Option<analysis::Loudness>> {
    let Some(plan) = graph::sound(project)? else {
        return Ok(None);
    };

    let work = WorkDir::prepare(project_dir, &plan)?;
    let mut args = input_args(project, project_dir, &plan)?;
    args.push("-/filter_complex".into());
    args.push(work.0.join("graph.txt").into());
    args.extend(["-map", "[aout]", "-f", "null", "-"].map(OsString::from));

    let log = ffmpeg.run(args).await?;
    Ok(analysis::parse_loudness(&log))
}

/// Gain, en dB, qui amène le montage au volume visé. Absent s'il est silencieux.
async fn measure_gain(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
) -> Result<Option<f64>> {
    let measured = measure_loudness(ffmpeg, project, project_dir)
        .await?
        .map(|l| l.integrated_lufs)
        .filter(|lufs| *lufs > SILENCE_LUFS);

    Ok(measured.map(|lufs| (TARGET_LUFS - lufs).clamp(-MAX_GAIN, MAX_GAIN)))
}

/// Rend la timeline dans `target` (MP4 H.264/AAC).
pub async fn render(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    quality: Quality,
    target: &Path,
    cancel: &CancellationToken,
    mut on_progress: impl FnMut(f64),
) -> Result<()> {
    let gain = match quality {
        Quality::Export(options) if options.normalize => {
            measure_gain(ffmpeg, project, project_dir).await?
        }
        _ => None,
    };

    let plan = graph::timeline_with_gain(project, quality.size(project), gain)?;
    let work = WorkDir::prepare(project_dir, &plan)?;

    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    // Rendu dans le dossier de travail : la cible n'apparaît qu'une fois complète.
    let partial = work.0.join("out.mp4");

    let mut result = Ok(());

    for encoder in quality.encoders(ffmpeg).await {
        let mut args = video_args(project, project_dir, &plan)?;
        args.extend(["-map", "[aout]", "-c:v", encoder.name].map(OsString::from));
        match quality {
            Quality::Export(options) if options.bitrate().is_some() => {
                let mbps = options.bitrate().unwrap_or_default();
                args.extend(bitrate_args(encoder, mbps).into_iter().map(OsString::from));
            }
            _ => args.extend(encoder.options.iter().map(OsString::from)),
        }
        args.extend(["-c:a", "aac", "-b:a", quality.audio_bitrate()].map(OsString::from));
        args.extend(["-r", &project.fps.to_string()].map(OsString::from));
        args.extend(["-movflags", "+faststart"].map(OsString::from));

        let mut duration = plan.duration;
        if let Quality::Excerpt { start, end } = quality {
            let from = start as f64 / 1000.0;
            duration = end as f64 / 1000.0 - from;
            let (from, length) = (format!("{from:.3}"), format!("{duration:.3}"));
            args.extend(["-ss", &from, "-t", &length].map(OsString::from));
        }

        args.push(partial.clone().into());

        result = ffmpeg
            .run_with_progress(args, &work.0, duration, cancel, &mut on_progress)
            .await;

        // Une carte graphique peut refuser le travail : le processeur prend le relais.
        match &result {
            Err(Error::Ffmpeg(error)) => {
                tracing::warn!(%error, encoder = encoder.name, "encodage impossible");
            }
            _ => break,
        }
    }

    result?;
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
    let mut args = video_args(project, project_dir, &plan)?;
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
    let mut args = video_args(project, project_dir, &plan)?;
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
