//! Exécution de ffmpeg / ffprobe.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    sync::OnceCell,
};

use tokio_util::sync::CancellationToken;

use crate::{denoise, model::MediaItem, Error, Result};

const EXE: &str = std::env::consts::EXE_SUFFIX;
pub const IMAGE_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// Durée proposée pour une image fixe.
const STILL_DURATION: f64 = 4.0;
/// Seules entrées acceptées : un fichier local, jamais une URL cachée dans une playlist.
const LOCAL_ONLY: [&str; 2] = ["-protocol_whitelist", "file,pipe"];

#[derive(Debug, Clone)]
pub struct Ffmpeg {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,

    /// Encodeur de la carte graphique, cherché une seule fois.
    hardware: Arc<OnceCell<Option<Encoder>>>,
}

/// Encodeur H.264 et ses réglages, à qualité comparable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Encoder {
    pub name: &'static str,
    pub options: &'static [&'static str],
}

impl Encoder {
    /// Par le processeur : toujours disponible.
    pub const SOFTWARE: Self = Self {
        name: "libx264",
        options: &["-preset", "medium", "-crf", "18"],
    };

    const HARDWARE: [Self; 4] = [
        Self {
            name: "h264_nvenc",
            options: &["-preset", "p5", "-rc", "vbr", "-cq", "19", "-b:v", "0"],
        },
        Self {
            name: "h264_qsv",
            options: &["-preset", "slow", "-global_quality", "19"],
        },
        Self {
            name: "h264_amf",
            options: &[
                "-quality", "quality", "-rc", "cqp", "-qp_i", "18", "-qp_p", "20",
            ],
        },
        Self {
            name: "h264_videotoolbox",
            options: &["-q:v", "65"],
        },
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub has_audio: bool,
    pub still: bool,
    /// Vidéo en partie transparente.
    pub transparent: bool,
}

mod edges;
mod motion;

impl Ffmpeg {
    /// Cherche les sidecars (avec ou sans suffixe de plateforme) dans `dirs`, puis
    /// dans le PATH.
    pub fn discover(dirs: &[PathBuf]) -> Result<Self> {
        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();

        let find = |tool: &str| {
            dirs.iter()
                .chain(&path_dirs)
                .find_map(|dir| find_tool(dir, tool))
                .ok_or_else(|| {
                    Error::Ffmpeg(format!(
                        "{tool} est introuvable (lancez scripts/fetch-ffmpeg.ps1)"
                    ))
                })
        };

        Ok(Self {
            ffmpeg: find("ffmpeg")?,
            ffprobe: find("ffprobe")?,
            hardware: Arc::default(),
        })
    }

    /// Encodeur de la carte graphique, s'il y en a un qui marche sur cette machine.
    pub async fn hardware_encoder(&self) -> Option<Encoder> {
        let find = || async {
            for encoder in Encoder::HARDWARE {
                let source = "color=black:s=640x360:r=30";
                let args = ["-f", "lavfi", "-i", source, "-frames:v", "5", "-c:v"];
                let output = ["-f", "null", "-"];
                let args = args.iter().chain([&encoder.name]).chain(encoder.options);

                if self.run(args.chain(&output)).await.is_ok() {
                    return Some(encoder);
                }
            }

            None
        };

        *self.hardware.get_or_init(find).await
    }

    fn command(program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        command
    }

    /// Lance ffmpeg jusqu'à la fin et retourne sa sortie d'erreur (analyses).
    pub async fn run<S: AsRef<OsStr>>(&self, args: impl IntoIterator<Item = S>) -> Result<String> {
        let output = Self::command(&self.ffmpeg)
            .args(["-hide_banner", "-nostats", "-y"])
            .args(args)
            .output()
            .await?;

        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        if output.status.success() {
            Ok(stderr)
        } else {
            Err(Error::Ffmpeg(tail(&stderr)))
        }
    }

    /// Lance ffmpeg en remontant la progression (0..1) ; `cancel` tue le processus.
    pub async fn run_with_progress<S: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = S>,
        cwd: &Path,
        duration: f64,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(f64),
    ) -> Result<()> {
        let mut child = Self::command(&self.ffmpeg)
            .current_dir(cwd)
            .args(["-hide_banner", "-nostats", "-loglevel", "error", "-y"])
            .args(["-progress", "pipe:1"])
            .args(args)
            .spawn()?;

        let (Some(stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
            return Err(Error::Ffmpeg("sorties du processus indisponibles".into()));
        };

        // stderr est vidé en parallèle pour ne pas bloquer ffmpeg.
        let errors = tokio::spawn(async move {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes).await;
            String::from_utf8_lossy(&bytes).into_owned()
        });

        let mut lines = BufReader::new(stdout).lines();
        loop {
            tokio::select! {
                () = cancel.cancelled() => {
                    child.kill().await?;
                    return Err(Error::Cancelled);
                }

                line = lines.next_line() => match line? {
                    Some(line) => {
                        if let Some(seconds) = parse_progress(&line) {
                            on_progress((seconds / duration).clamp(0.0, 1.0));
                        }
                    }

                    None => break,
                },
            }
        }

        let status = child.wait().await?;
        let stderr = errors.await.unwrap_or_default();

        if status.success() {
            Ok(())
        } else {
            Err(Error::Ffmpeg(tail(&stderr)))
        }
    }

    pub async fn probe(&self, path: &Path) -> Result<MediaInfo> {
        let output = Self::command(&self.ffprobe)
            .args(["-v", "error"])
            .args(LOCAL_ONLY)
            .args(["-print_format", "json", "-show_format", "-show_streams"])
            .arg(path)
            .output()
            .await?;

        if !output.status.success() {
            return Err(Error::Ffmpeg(tail(&String::from_utf8_lossy(
                &output.stderr,
            ))));
        }

        parse_probe(&output.stdout, is_image(path))
    }

    /// Proxy 540p (petit côté) avec images clés rapprochées, pour une recherche rapide.
    pub async fn proxy(
        &self,
        source: &Path,
        target: &Path,
        media: &MediaItem,
        cancel: &CancellationToken,
        on_progress: impl FnMut(f64),
    ) -> Result<()> {
        let options = if media.transparent {
            "-map 0:v:0 -map 0:a:0? \
             -vf scale='if(gt(iw,ih),-2,540)':'if(gt(iw,ih),540,-2)',setsar=1,format=yuva420p \
             -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -row-mt 1 -b:v 0 -crf 36 -g 15 \
             -auto-alt-ref 0 -c:a libopus -b:a 128k -ac 2"
        } else if media.has_video() {
            "-map 0:v:0 -map 0:a:0? \
             -vf scale='if(gt(iw,ih),-2,540)':'if(gt(iw,ih),540,-2)',setsar=1,format=yuv420p \
             -c:v libx264 -preset veryfast -crf 27 -g 15 \
             -c:a aac -b:a 128k -ac 2 -movflags +faststart"
        } else {
            "-map 0:a:0 -vn -c:a aac -b:a 160k -ac 2 -movflags +faststart"
        };

        let args = input(&[], source)
            .into_iter()
            .chain(options.split_whitespace().map(OsStr::new))
            .chain([target.as_os_str()]);

        let cwd = target.parent().unwrap_or(Path::new("."));
        self.run_with_progress(args, cwd, media.duration, cancel, on_progress)
            .await
    }

    /// Aperçu d'une image fixe.
    pub async fn still_proxy(&self, source: &Path, target: &Path) -> Result<()> {
        self.still_frame(source, target, &[], "scale='min(1080,iw)':-2")
            .await
    }

    /// `time` nul pour une image fixe, dans laquelle on ne peut pas chercher.
    pub async fn thumbnail(&self, source: &Path, target: &Path, time: f64) -> Result<()> {
        let at = format!("{time:.3}");
        let seek: &[&str] = if time > 0.0 { &["-ss", &at] } else { &[] };
        self.still_frame(source, target, seek, "scale=240:-2").await
    }

    pub async fn still_frame(
        &self,
        source: &Path,
        target: &Path,
        seek: &[&str],
        filter: &str,
    ) -> Result<()> {
        let options = "-map 0:v:0 -frames:v 1 -update 1 -q:v 4 -vf";
        let args = input(seek, source)
            .into_iter()
            .chain(options.split_whitespace().map(OsStr::new))
            .chain([OsStr::new(filter), target.as_os_str()]);

        self.run(args).await.map(|_| ())
    }

    /// Extrait de `start` à `end`, réencodé pour couper à l'image près.
    pub async fn excerpt(&self, source: &Path, target: &Path, start: f64, end: f64) -> Result<()> {
        let (from, length) = (format!("{start:.3}"), format!("{:.3}", end - start));
        let output = "-map 0:v:0 -map 0:a:0? -c:v libx264 -preset veryfast -crf 17 \
                      -pix_fmt yuv420p -c:a aac -b:a 192k -movflags +faststart";

        let args = input(&["-ss", &from], source)
            .into_iter()
            .chain(["-t", length.as_str()].map(OsStr::new))
            .chain(output.split_whitespace().map(OsStr::new))
            .chain([target.as_os_str()]);

        self.run(args).await.map(|_| ())
    }

    /// Encode des images RGBA reçues une à une (scènes dessinées par Kadra) : en H.264, ou
    /// en PNG si elles sont transparentes.
    pub async fn encode_frames(
        &self,
        target: &Path,
        (width, height, fps): (u32, u32, u32),
        transparent: bool,
        mut frames: tokio::sync::mpsc::Receiver<Vec<u8>>,
    ) -> Result<()> {
        let size = format!("{width}x{height}");
        let rate = fps.to_string();
        let input = [
            "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &rate, "-i", "-",
        ];
        let output = if transparent {
            // Sans perte, chaque image à part, et plus rapide à écrire que le ProRes.
            "-c:v png -pred none -compression_level 1 -pix_fmt rgba"
        } else {
            "-c:v libx264 -preset medium -crf 14 -pix_fmt yuv420p -movflags +faststart"
        };

        let mut child = Self::command(&self.ffmpeg)
            .stdin(Stdio::piped())
            .args(["-hide_banner", "-nostats", "-loglevel", "error", "-y"])
            .args(input)
            .args(output.split_whitespace())
            .arg(target)
            .spawn()?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Ffmpeg("ffmpeg n'accepte pas les images".into()))?;

        let mut written = Ok(());
        while let Some(frame) = frames.recv().await {
            written = stdin.write_all(&frame).await;
            if written.is_err() {
                break;
            }
        }
        drop(stdin);

        let output = child.wait_with_output().await?;
        if output.status.success() && written.is_ok() {
            Ok(())
        } else {
            Err(Error::Ffmpeg(tail(&String::from_utf8_lossy(
                &output.stderr,
            ))))
        }
    }

    /// Son mono 48 kHz, sans perte : un enregistrement du micro gardé dans le projet.
    pub async fn voice_wav(&self, source: &Path, target: &Path) -> Result<()> {
        let options = "-map 0:a:0 -vn -ac 1 -ar 48000 -c:a pcm_s16le";
        let args = input(&[], source)
            .into_iter()
            .chain(options.split_whitespace().map(OsStr::new))
            .chain([target.as_os_str()]);

        self.run(args).await.map(|_| ())
    }

    /// Son mono 16 kHz, le format qu'attend whisper.
    pub async fn speech_wav(&self, source: &Path, target: &Path) -> Result<()> {
        let options = "-map 0:a:0 -vn -ac 1 -ar 16000 -c:a pcm_s16le";
        let args = input(&[], source)
            .into_iter()
            .chain(options.split_whitespace().map(OsStr::new))
            .chain([target.as_os_str()]);

        self.run(args).await.map(|_| ())
    }

    /// Son brut d'une forme d'onde : mono, 16 bits, calé sur le début de l'image.
    pub async fn wave_audio(&self, source: &Path, target: &Path, rate: u32) -> Result<()> {
        let filter = format!("aresample={rate}:async=1:first_pts=0");
        let options = [
            "-map", "0:a:0", "-vn", "-ac", "1", "-af", &filter, "-f", "s16le",
        ];

        let args = input(&[], source)
            .into_iter()
            .chain(options.iter().map(OsStr::new))
            .chain([target.as_os_str()]);

        self.run(args).await.map(|_| ())
    }

    /// Son brut pour le nettoyage : mono, f32, calé sur le début de l'image.
    pub async fn raw_audio(
        &self,
        source: &Path,
        target: &Path,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let filter = format!(
            "aresample={}:async=1:first_pts=0,highpass=f=85",
            denoise::SAMPLE_RATE
        );

        let options = ["-map", "0:a:0", "-vn", "-ac", "1", "-af", &filter];
        let args = input(&[], source)
            .into_iter()
            .chain(options.iter().map(OsStr::new))
            .chain(["-f", "f32le"].map(OsStr::new))
            .chain([target.as_os_str()]);

        let cwd = target.parent().unwrap_or(Path::new("."));
        self.run_with_progress(args, cwd, 1.0, cancel, |_| {}).await
    }

    /// Met la voix nettoyée en valeur et la joint à l'image de `video`, si besoin.
    pub async fn clean_audio(
        &self,
        raw: &Path,
        video: Option<&Path>,
        target: &Path,
        duration: f64,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let rate = denoise::SAMPLE_RATE.to_string();
        // Même durée que l'original : les clips gardent leurs bornes.
        let filter = format!("{},aresample={rate},apad", denoise::POLISH);
        let duration_arg = format!("{duration:.6}");
        let mut args = input(&["-f", "f32le", "-ar", &rate, "-ac", "1"], raw);

        if let Some(video) = video {
            args.extend(input(&[], video));
        }

        let streams = match video {
            Some(_) => "-map 1:v:0 -map 0:a:0 -c:v copy -c:a aac -b:a 192k",
            None => "-map 0:a:0 -c:a pcm_s16le",
        };

        args.extend(streams.split_whitespace().map(OsStr::new));
        args.extend(["-af", &filter, "-t", &duration_arg].map(OsStr::new));
        args.push(target.as_os_str());
        let cwd = target.parent().unwrap_or(Path::new("."));
        self.run_with_progress(args, cwd, duration, cancel, |_| {})
            .await
    }

    /// Applique un filtre audio d'analyse et retourne le journal de ffmpeg.
    pub async fn analyze_audio(&self, source: &Path, filter: &str) -> Result<String> {
        let options = ["-map", "0:a:0", "-af", filter, "-f", "null", "-"];
        let args = input(&[], source)
            .into_iter()
            .chain(options.iter().map(OsStr::new));

        self.run(args).await
    }
}

/// Une image de ce format peut-elle être transparente ?
pub fn keeps_alpha(path: &Path) -> bool {
    has_extension(path, &["png", "webp"])
}

pub fn is_image(path: &Path) -> bool {
    has_extension(path, &IMAGE_EXTENSIONS)
}

pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.contains(&e.to_ascii_lowercase().as_str()))
}

fn input<'a>(options: &[&'a str], source: &'a Path) -> Vec<&'a OsStr> {
    LOCAL_ONLY
        .iter()
        .chain(options)
        .chain(&["-i"])
        .map(|s| OsStr::new(*s))
        .chain([source.as_os_str()])
        .collect()
}

pub(crate) fn find_tool(dir: &Path, tool: &str) -> Option<PathBuf> {
    let plain = dir.join(format!("{tool}{EXE}"));
    if plain.is_file() {
        return Some(plain);
    }

    let prefix = format!("{tool}-{}", std::env::consts::ARCH);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|name| name.starts_with(&prefix))
        })
}

/// Dernières lignes utiles d'un message d'erreur.
fn tail(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return "échec sans message".into();
    }

    lines[lines.len().saturating_sub(6)..].join("\n")
}

fn parse_progress(line: &str) -> Option<f64> {
    let micros: f64 = line.strip_prefix("out_time_us=")?.trim().parse().ok()?;
    Some(micros / 1_000_000.0)
}

#[derive(Deserialize)]
struct ProbeOutput {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    format: Option<ProbeFormat>,
}

#[derive(Deserialize)]
struct ProbeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    pix_fmt: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    disposition: ProbeDisposition,
    #[serde(default)]
    side_data_list: Vec<ProbeSideData>,
}

#[derive(Deserialize, Default)]
struct ProbeDisposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize)]
struct ProbeSideData {
    rotation: Option<f64>,
}

fn parse_probe(json: &[u8], still: bool) -> Result<MediaInfo> {
    let probe: ProbeOutput = serde_json::from_slice(json)
        .map_err(|e| Error::Ffmpeg(format!("réponse de ffprobe illisible : {e}")))?;

    let of_kind = |kind: &str| {
        let kind = kind.to_owned();
        // La pochette d'un MP3 est un flux vidéo qui n'en est pas un.
        probe.streams.iter().find(move |s| {
            s.codec_type.as_deref() == Some(&kind) && s.disposition.attached_pic == 0
        })
    };

    let (video, audio) = (of_kind("video"), of_kind("audio"));
    let main = video
        .or(audio)
        .ok_or_else(|| Error::invalid("ce fichier ne contient ni vidéo ni audio"))?;

    let parse = |d: Option<&String>| d.and_then(|d| d.parse::<f64>().ok()).filter(|d| *d > 0.0);
    let duration = if still {
        STILL_DURATION
    } else {
        parse(main.duration.as_ref())
            .or_else(|| parse(probe.format.as_ref().and_then(|f| f.duration.as_ref())))
            .ok_or_else(|| Error::invalid("ce fichier n'a pas de durée : ni vidéo, ni audio"))?
    };

    let (mut width, mut height) = video
        .map(|v| (v.width.unwrap_or(0), v.height.unwrap_or(0)))
        .unwrap_or_default();

    if still && (width == 0 || height == 0) {
        return Err(Error::invalid("cette image est illisible"));
    }

    // ffmpeg applique la rotation au décodage (vidéos de téléphone).
    let rotated = video.is_some_and(|v| {
        v.side_data_list
            .iter()
            .filter_map(|s| s.rotation)
            .any(|r| (r.abs() % 180.0 - 90.0).abs() < 1.0)
    });

    if rotated {
        std::mem::swap(&mut width, &mut height);
    }

    Ok(MediaInfo {
        duration,
        width,
        height,
        fps: video
            .and_then(|v| v.avg_frame_rate.as_deref())
            .and_then(parse_rate)
            .unwrap_or(0.0),
        has_audio: audio.is_some() && !still,
        still,
        transparent: !still
            && video
                .and_then(|v| v.pix_fmt.as_deref())
                .is_some_and(has_alpha),
    })
}

/// Formats de pixels de ffmpeg qui portent la transparence.
fn has_alpha(pix_fmt: &str) -> bool {
    ["yuva", "gbrap", "rgba", "bgra", "argb", "abgr"]
        .iter()
        .any(|name| pix_fmt.starts_with(name))
}

fn parse_rate(rate: &str) -> Option<f64> {
    let (num, den) = rate.split_once('/')?;
    let (num, den): (f64, f64) = (num.parse().ok()?, den.parse().ok()?);

    (den > 0.0).then(|| num / den)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_rotated_phone_video() {
        let json = br#"{"streams":[
            {"codec_type":"video","width":1920,"height":1080,"avg_frame_rate":"30000/1001",
             "duration":"12.5","side_data_list":[{"rotation":-90}]},
            {"codec_type":"audio","duration":"12.4"}],
            "format":{"duration":"12.51"}}"#;
        let info = parse_probe(json, false).unwrap();
        assert_eq!(
            (info.width, info.height, info.has_audio),
            (1080, 1920, true)
        );

        assert_eq!(info.duration, 12.5);
        assert!((info.fps - 29.97).abs() < 0.01);
    }

    #[test]
    fn probe_mp3_with_cover() {
        let json = br#"{"streams":[
            {"codec_type":"audio","duration":"61.2"},
            {"codec_type":"video","width":600,"height":600,"disposition":{"attached_pic":1}}],
            "format":{"duration":"61.2"}}"#;
        let info = parse_probe(json, false).unwrap();
        assert_eq!((info.width, info.duration, info.has_audio), (0, 61.2, true));
    }

    #[test]
    fn probe_transparent_video() {
        let probe = |pix_fmt: &str, still: bool| {
            let json = format!(
                r#"{{"streams":[{{"codec_type":"video","width":600,"height":600,"duration":"2",
                "pix_fmt":"{pix_fmt}"}}]}}"#
            );
            parse_probe(json.as_bytes(), still).unwrap().transparent
        };
        assert!(probe("yuva444p12le", false) && probe("argb", false));
        assert!(!probe("yuv420p", false) && !probe("rgba", true));
    }

    #[test]
    fn probe_still_image() {
        let json = br#"{"streams":[{"codec_type":"video","width":600,"height":600}],"format":{}}"#;
        let info = parse_probe(json, true).unwrap();
        assert_eq!((info.width, info.duration, info.still), (600, 4.0, true));
        // Une image qui se fait passer pour une vidéo.
        assert!(parse_probe(json, false).is_err());
        assert!(is_image(Path::new("a/B.JPG")) && !is_image(Path::new("a.mp4")));
    }

    #[test]
    fn progress_lines() {
        assert_eq!(parse_progress("out_time_us=1500000"), Some(1.5));
        assert_eq!(parse_progress("out_time_us=N/A"), None);
        assert_eq!(parse_progress("frame=12"), None);
    }
}
