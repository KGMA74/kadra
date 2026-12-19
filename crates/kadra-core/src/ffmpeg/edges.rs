//! Fenêtres stéréo de 20 ms de part et d’autre du bord source.
use super::*;
use crate::{
    model::Project,
    review::sound::{candidates, Level},
};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
struct Cached {
    stamp: String,
    levels: [Level; 2],
}

fn level(bytes: &[u8]) -> Option<Level> {
    if bytes.is_empty() {
        return None;
    }
    let mut sum = 0.;
    let mut peak = 0_f64;
    for chunk in bytes.chunks_exact(4) {
        let x = f32::from_le_bytes(chunk.try_into().ok()?) as f64;
        if !x.is_finite() {
            return None;
        }
        sum += x * x;
        peak = peak.max(x.abs());
    }
    Some(Level {
        rms: (sum / (bytes.len() / 4) as f64).sqrt(),
        peak,
    })
}

impl Ffmpeg {
    pub(crate) async fn edge_levels(
        &self,
        dir: &Path,
        p: &Project,
    ) -> HashMap<(Uuid, u64), [Level; 2]> {
        let mut map = HashMap::new();
        if !self.ffmpeg.is_file() {
            return map;
        }
        for (clip, m, flags) in candidates(p) {
            for (time, needed) in [clip.in_point, clip.out_point].into_iter().zip(flags) {
                let key = (m.id, time.to_bits());
                if !needed || map.contains_key(&key) {
                    continue;
                }
                let cache = dir
                    .join(".kadra/audio-edges")
                    .join(format!("{}-{}.json", m.id, key.1));
                if let Some(pair) = self.edge_pair(&dir.join(&m.path), time, &cache).await {
                    map.insert(key, pair);
                }
            }
        }
        map
    }

    async fn edge_pair(&self, path: &Path, time: f64, cache: &Path) -> Option<[Level; 2]> {
        let stamp = || {
            let m = path.metadata().ok()?;
            Some(format!("v1:{path:?}:{}:{:?}", m.len(), m.modified().ok()?))
        };
        let key = stamp()?;
        if let Ok(bytes) = tokio::fs::read(cache).await {
            if let Ok(saved) = serde_json::from_slice::<Cached>(&bytes) {
                if saved.stamp == key {
                    return Some(saved.levels);
                }
            }
        }
        let frame = (time * 48000.).round() as usize;
        let start = frame.saturating_sub(960);
        let output = Self::command(&self.ffmpeg)
            .args([
                "-v",
                "error",
                "-xerror",
                "-ss",
                &format!("{:.9}", start as f64 / 48000.),
                "-i",
            ])
            .arg(path)
            .args([
                "-map", "0:a:0", "-t", "0.04", "-ar", "48000", "-ac", "2", "-f", "f32le", "-",
            ])
            .output()
            .await
            .ok()?;
        if !output.status.success() || stamp()? != key {
            return None;
        }
        let split = (frame - start) * 8;
        let bytes = &output.stdout;
        let levels = [
            level(bytes.get(..split)?)?,
            level(bytes.get(split..bytes.len().min(split + 960 * 8))?)?,
        ];
        if let Ok(data) = serde_json::to_vec(&Cached { stamp: key, levels }) {
            let _ = tokio::fs::create_dir_all(cache.parent()?).await;
            let _ = tokio::fs::write(cache, data).await;
        }
        Some(levels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn silence_then_cosine() {
        let Ok(ff) = Ffmpeg::discover(&[PathBuf::from("../../src-tauri/binaries")]) else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("tone.wav");
        let cache = tmp.path().join("edge.json");
        assert!(Ffmpeg::command(&ff.ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=0.5*cos(880*PI*t)*gte(t\\,1):s=48000:d=2"
            ])
            .arg(&source)
            .output()
            .await
            .unwrap()
            .status
            .success());
        let [before, after] = ff.edge_pair(&source, 1., &cache).await.unwrap();
        assert!(before.peak < 0.001 && after.rms > 0.2 && after.peak > 0.3);
        assert!(cache.is_file());
        assert!(
            (ff.edge_pair(&source, 1., &cache).await.unwrap()[1].peak - after.peak).abs() < 1e-6
        );
    }
}
