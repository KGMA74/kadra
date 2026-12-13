//! Ce que la timeline dessine dans les clips : formes d'onde et pellicules.

use super::*;

const PEAK_RATE: u32 = 8000;

/// Échantillons résumés par une crête : 50 crêtes par seconde.
const PEAK_SAMPLES: usize = 160;

const TILE_HEIGHT: u32 = 72;
const COLUMNS: u32 = 10;
const MAX_TILES: u32 = 120;

/// Images d'une vidéo, rangées en grille dans un seul fichier.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Filmstrip {
    /// Relatif au dossier du projet.
    pub path: PathBuf,

    /// Écart entre deux images, en secondes.
    pub step: f64,

    pub count: u32,
    pub columns: u32,

    /// Taille d'une image.
    pub width: u32,
    pub height: u32,
}

impl Engine {
    /// Crêtes du son d'un média, de 0 à 255, à raison de 50 par seconde.
    pub async fn waveform(&self, media_id: Uuid) -> Result<Vec<u8>> {
        let (source, _) = self.audio_source(media_id)?;
        let cache = self.dir().join(CACHE_DIR);
        let file = cache.join("waves").join(format!("{media_id}.bin"));

        if let Ok(peaks) = tokio::fs::read(&file).await {
            return Ok(peaks);
        }

        let _permit = self.transcodes.acquire().await;
        let work = cache.join("tmp").join(Uuid::new_v4().to_string());
        tokio::fs::create_dir_all(&work).await?;

        let raw = work.join("wave.raw");
        let made = match self.ffmpeg.wave_audio(&source, &raw, PEAK_RATE).await {
            Ok(()) => tokio::fs::read(&raw).await.map_err(Error::from),
            Err(error) => Err(error),
        };

        let _ = tokio::fs::remove_dir_all(&work).await;
        let peaks = peaks(&made?);

        tokio::fs::create_dir_all(cache.join("waves")).await?;
        tokio::fs::write(&file, &peaks).await?;

        Ok(peaks)
    }

    /// Images d'une vidéo, tirées de son proxy.
    pub async fn filmstrip(&self, media_id: Uuid) -> Result<Filmstrip> {
        let (dir, project) = self.snapshot();
        let media = project.media(media_id)?;
        let strip = Filmstrip::of(media);

        let proxy = match &media.proxy_path {
            Some(proxy) if media.has_video() && !media.still => dir.join(proxy),
            _ => return Err(Error::invalid("pas encore d'images pour ce média")),
        };

        let target = dir.join(&strip.path);
        if target.is_file() {
            return Ok(strip);
        }

        let _permit = self.transcodes.acquire().await;
        let partial = target.with_extension(format!("{}.jpg", Uuid::new_v4()));
        tokio::fs::create_dir_all(dir.join(CACHE_DIR).join("strips")).await?;

        if let Err(error) = self
            .ffmpeg
            .still_frame(&proxy, &partial, &[], &strip.filter())
            .await
        {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(error);
        }

        tokio::fs::rename(&partial, &target).await?;

        Ok(strip)
    }
}

impl Filmstrip {
    fn of(media: &MediaItem) -> Self {
        let step = (media.duration / f64::from(MAX_TILES)).max(0.5);
        let ratio = f64::from(media.width.max(1)) / f64::from(media.height.max(1));
        let half_width = (f64::from(TILE_HEIGHT) * ratio / 2.0).round() as u32;

        Self {
            path: Path::new(CACHE_DIR)
                .join("strips")
                .join(format!("{}.jpg", media.id)),
            step,
            count: ((media.duration / step).ceil() as u32).clamp(1, MAX_TILES),
            columns: COLUMNS,
            width: half_width.clamp(8, 128) * 2,
            height: TILE_HEIGHT,
        }
    }

    fn filter(&self) -> String {
        format!(
            "fps={:.6}:start_time=0,scale={}:{},tile={}x{}",
            1.0 / self.step,
            self.width,
            self.height,
            self.columns,
            self.count.div_ceil(self.columns)
        )
    }
}

/// Crêtes d'un son mono en 16 bits.
fn peaks(raw: &[u8]) -> Vec<u8> {
    raw.chunks(PEAK_SAMPLES * 2)
        .map(|chunk| {
            let loudest = chunk
                .chunks_exact(2)
                .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]).unsigned_abs())
                .max()
                .unwrap_or(0);

            (loudest / 128).min(255) as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(duration: f64, width: u32, height: u32) -> MediaItem {
        MediaItem {
            id: Uuid::nil(),
            path: "media/a.mp4".into(),
            duration,
            width,
            height,
            fps: 30.0,
            has_audio: false,
            still: false,
            transparent: false,
            cleaned_from: None,
            scene: None,
            proxy_path: None,
            thumbnail_path: None,
        }
    }

    #[test]
    fn peaks_keep_the_loudest_sample() {
        let mut samples = vec![0i16; PEAK_SAMPLES * 2];
        samples[10] = -12_800;
        samples[PEAK_SAMPLES + 3] = i16::MIN;

        let raw: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();

        assert_eq!(peaks(&raw), [100, 255]);
    }

    #[test]
    fn filmstrip_never_grows_too_large() {
        let short = Filmstrip::of(&video(10.0, 1080, 1920));
        assert_eq!((short.step, short.count), (0.5, 20));
        assert_eq!((short.width, short.height), (40, 72));
        assert!(short.filter().ends_with("scale=40:72,tile=10x2"));

        let long = Filmstrip::of(&video(1200.0, 1920, 1080));
        assert_eq!((long.step, long.count), (10.0, MAX_TILES));
        assert_eq!(long.width, 128);
    }
}
