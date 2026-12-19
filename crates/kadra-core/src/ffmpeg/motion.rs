//! Profil du proxy, une mesure par quart de seconde dans le temps du média.
use super::*;
use crate::{model::Project, review::Motion};
use std::collections::HashMap;
use uuid::Uuid;

const PIXELS: usize = 64 * 36;

fn compare(a: &[u8], b: &[u8]) -> Motion {
    let mut changed = 0;
    let mut total = 0;
    for (&x, &y) in a.iter().zip(b) {
        let d = usize::from(x.abs_diff(y));
        changed += usize::from(d >= 8);
        total += d;
    }
    if changed >= 14 || total >= 600 {
        Motion::Moving
    } else if total <= 400 && changed <= 8 {
        Motion::Still
    } else {
        Motion::Unknown
    }
}

#[derive(Serialize, Deserialize)]
struct Cached {
    stamp: String,
    samples: Vec<Motion>,
}

fn stamp(source: &Path, proxy: &Path) -> Option<String> {
    let info = |p: &Path| {
        let m = p.metadata().ok()?;
        Some((p.to_path_buf(), m.len(), m.modified().ok()?))
    };
    Some(format!("v2:{:?}:{:?}", info(source)?, info(proxy)?))
}

impl Ffmpeg {
    pub(crate) async fn motion_profiles(
        &self,
        dir: &Path,
        p: &Project,
    ) -> HashMap<Uuid, Vec<Motion>> {
        let mut profiles = HashMap::new();
        for track in &p.tracks {
            if track.hidden || track.kind != crate::model::TrackKind::Video {
                continue;
            }
            for clip in &track.clips {
                let Some(id) = clip.media_id else { continue };
                if profiles.contains_key(&id) {
                    continue;
                }
                let Ok(media) = p.media(id) else { continue };
                if media.still || media.scene.is_some() {
                    continue;
                }
                let Some(proxy) = &media.proxy_path else {
                    continue;
                };
                let cache = dir.join(".kadra/motion").join(format!("{id}.json"));
                if let Some(samples) = self
                    .profile(&dir.join(&media.path), &dir.join(proxy), &cache)
                    .await
                {
                    profiles.insert(id, samples);
                }
            }
        }
        profiles
    }

    async fn profile(&self, source: &Path, proxy: &Path, cache: &Path) -> Option<Vec<Motion>> {
        if !self.ffmpeg.is_file() {
            return None;
        }
        let key = stamp(source, proxy)?;
        if let Ok(bytes) = tokio::fs::read(cache).await {
            if let Ok(saved) = serde_json::from_slice::<Cached>(&bytes) {
                if saved.stamp == key {
                    return Some(saved.samples);
                }
            }
        }
        let mut child = Self::command(&self.ffmpeg)
            .args(["-v", "error", "-xerror", "-i"])
            .arg(proxy)
            .args([
                "-an",
                "-vf",
                "fps=4,scale=64:36:flags=area,format=gray",
                "-f",
                "rawvideo",
                "-",
            ])
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut out = BufReader::new(child.stdout.take()?);
        let mut previous = [0; PIXELS];
        let mut current = [0; PIXELS];
        out.read_exact(&mut previous).await.ok()?;
        let mut samples = Vec::new();
        while !out.fill_buf().await.ok()?.is_empty() {
            out.read_exact(&mut current).await.ok()?;
            samples.push(compare(&previous, &current));
            std::mem::swap(&mut previous, &mut current);
        }
        if !child.wait().await.ok()?.success() || samples.is_empty() || stamp(source, proxy)? != key
        {
            return None;
        }
        // La dernière image tient jusqu’à la fin de son intervalle.
        samples.push(*samples.last()?);
        let saved = Cached {
            stamp: key,
            samples,
        };
        if let (Some(parent), Ok(data)) = (cache.parent(), serde_json::to_vec(&saved)) {
            let _ = tokio::fs::create_dir_all(parent).await;
            let _ = tokio::fs::write(cache, data).await;
        }
        Some(saved.samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_changes_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let proxy = tmp.path().join("proxy");
        std::fs::write(&proxy, "proxy").unwrap();
        std::fs::write(&source, "a").unwrap();
        let before = stamp(&source, &proxy).unwrap();
        std::fs::write(&source, "replacement").unwrap();
        assert_ne!(stamp(&source, &proxy).unwrap(), before);
    }

    #[test]
    fn compressed_still_and_pan() {
        let a = [100; PIXELS];
        let mut b = a;
        for x in b.iter_mut().step_by(10) {
            *x += 1;
        }
        b[..4].fill(109);
        assert_eq!(compare(&a, &b), Motion::Still);
        b[..64].fill(120);
        assert_eq!(compare(&a, &b), Motion::Moving);
    }

    #[test]
    fn ambiguous_motion() {
        let a = [0; PIXELS];
        let mut b = a;
        b[..10].fill(10);
        assert_eq!(compare(&a, &b), Motion::Unknown);
    }

    #[tokio::test]
    #[ignore = "mesure de cinq proxies synthétiques avec ffmpeg"]
    async fn benchmark_motion() {
        use std::time::Instant;
        let ff = Ffmpeg::discover(&[PathBuf::from("../../src-tauri/binaries")]).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let proxy = tmp.path().join("proxy.mp4");
        let cache = tmp.path().join(".kadra/motion/test.json");
        let source = tmp.path().join("source");
        for (name, signal) in [
            (
                "noir",
                "color=black:s=960x540:r=24,zoompan=z='1+on/10000':d=1:s=960x540:fps=24",
            ),
            ("bruit", "color=gray:s=960x540:r=24,noise=alls=35:allf=t"),
            ("travelling", "smptebars=s=1280x540:r=24,crop=960:540:5*t:0"),
            ("mire", "smptebars=s=960x540:r=24"),
            (
                "retour",
                "smptebars=s=1280x540:r=24,crop=960:540:160+160*sin(t*PI/3):0",
            ),
        ] {
            std::fs::write(&source, name).unwrap();
            ff.run([
                "-f",
                "lavfi",
                "-i",
                signal,
                "-t",
                "60",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-threads",
                "2",
                proxy.to_str().unwrap(),
            ])
            .await
            .unwrap();
            let now = Instant::now();
            let samples = ff.profile(&source, &proxy, &cache).await.unwrap();
            let cold = now.elapsed();
            let now = Instant::now();
            assert_eq!(ff.profile(&source, &proxy, &cache).await.unwrap(), samples);
            let hot = now.elapsed();
            let count = |state| samples.iter().filter(|s| **s == state).count();
            println!(
                "{name}: {cold:?} {hot:?} still={} moving={} unknown={}",
                count(Motion::Still),
                count(Motion::Moving),
                count(Motion::Unknown)
            );
            assert_eq!(samples.len(), 240);
        }
    }
}
