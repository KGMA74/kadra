//! Où poser les sous-titres sans couvrir ce qui est déjà à l'écran.
//!
//! Un texte ou une interface filmée laisse beaucoup de contours nets sur une même bande :
//! on cherche, sur quelques images, la hauteur qui en a le moins.

use super::*;

/// Hauteurs possibles du centre : ni sous l'encoche, ni sous les boutons des Shorts.
const RANGE: (f64, f64) = (0.15, 0.65);
const STEP: f64 = 0.01;

/// Écart entre deux pixels voisins qui compte comme un contour.
const EDGE: u8 = 40;

/// Ce que coûte de s'éloigner de la hauteur voulue, comparé à la part de contours.
const DISTANCE: f64 = 0.04;

/// Hauteur la plus libre pour un texte haut de `height` (en fraction de l'image), au plus
/// près de `wanted`. L'image est celle du montage à chacun des `times`.
pub async fn free_height(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    times: &[f64],
    height: f64,
    wanted: f64,
) -> Result<f64> {
    let size = fit_short_side(project, 270);
    let mut frames = Vec::new();

    for &time in times {
        let pixels = frame_gray(ffmpeg, project, project_dir, time, size).await?;
        frames.push(edges(&pixels, size.0 as usize));
    }

    Ok(quietest(&frames, height, wanted))
}

async fn frame_gray(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    time: f64,
    size: (u32, u32),
) -> Result<Vec<u8>> {
    let plan = graph::frame(project, time, size)?;
    let work = WorkDir::prepare(project_dir, &plan)?;

    let mut args = video_args(project, project_dir, &plan)?;
    args.extend(["-frames:v", "1", "-pix_fmt", "gray"].map(OsString::from));
    args.extend(["-f", "rawvideo", "frame.raw"].map(OsString::from));

    ffmpeg
        .run_with_progress(args, &work.0, 1.0, &CancellationToken::new(), |_| {})
        .await?;

    Ok(tokio::fs::read(work.0.join("frame.raw")).await?)
}

/// Part de contours de chaque ligne de l'image.
fn edges(pixels: &[u8], width: usize) -> Vec<f64> {
    let rows: Vec<&[u8]> = pixels.chunks_exact(width.max(1)).collect();

    rows.iter()
        .enumerate()
        .map(|(y, row)| {
            let below = rows.get(y + 1).unwrap_or(row);
            let sharp = (0..width.saturating_sub(1))
                .filter(|&x| row[x].abs_diff(row[x + 1]) > EDGE || row[x].abs_diff(below[x]) > EDGE)
                .count();

            sharp as f64 / width as f64
        })
        .collect()
}

fn quietest(frames: &[Vec<f64>], height: f64, wanted: f64) -> f64 {
    let cost = |y: f64| {
        let busy: Vec<f64> = frames.iter().map(|rows| band(rows, y, height)).collect();
        let mean = busy.iter().sum::<f64>() / busy.len().max(1) as f64;

        // Couvrir un texte sur une seule image reste une gêne.
        let worst = busy.iter().copied().fold(0.0, f64::max);
        mean + worst / 2.0 + DISTANCE * (y - wanted).abs()
    };

    let steps = ((RANGE.1 - RANGE.0) / STEP).round() as usize;
    let best = (0..=steps)
        .map(|i| RANGE.0 + i as f64 * STEP)
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
        .unwrap_or(wanted);

    (best * 100.0).round() / 100.0
}

/// Part moyenne de contours dans la bande centrée sur `y`.
fn band(rows: &[f64], y: f64, height: f64) -> f64 {
    let count = rows.len() as f64;
    let from = ((y - height / 2.0) * count).max(0.0) as usize;
    let to = (((y + height / 2.0) * count).ceil() as usize).min(rows.len());

    match rows.get(from..to) {
        Some(part) if !part.is_empty() => part.iter().sum::<f64>() / part.len() as f64,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Image grise de 100×200 avec des rayures (un texte) entre deux lignes.
    fn image(busy: std::ops::Range<usize>) -> Vec<f64> {
        let pixels: Vec<u8> = (0..200)
            .flat_map(|y| {
                let busy = busy.contains(&y);
                (0..100).map(move |x| if busy && x % 4 < 2 { 255 } else { 90 })
            })
            .collect();

        edges(&pixels, 100)
    }

    #[test]
    fn stays_in_place_when_nothing_is_in_the_way() {
        assert_eq!(quietest(&[image(0..0)], 0.1, 0.6), 0.6);
        assert_eq!(quietest(&[image(10..30)], 0.1, 0.6), 0.6);
    }

    #[test]
    fn moves_away_from_text_seen_on_any_frame() {
        // Texte de 0,5 à 0,7 sur une seule des images.
        let frames = [image(0..0), image(100..140), image(0..0)];
        let y = quietest(&frames, 0.1, 0.6);
        assert!((0.43..=0.46).contains(&y), "{y}");
    }
}
