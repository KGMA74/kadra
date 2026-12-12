//! Où poser les sous-titres sans couvrir ce qui est déjà à l'écran.
//!
//! Un texte ou une interface filmée laisse beaucoup de contours nets sur une même bande :
//! on cherche, sur quelques images, la hauteur qui en a le moins.

use super::*;

/// Le plus haut que les sous-titres puissent aller.
const TOP: f64 = 0.15;

/// Le plus bas par défaut : l'interface des Shorts couvre ce qui est dessous.
pub const BOTTOM: f64 = 0.65;

/// Part de contours en dessous de laquelle une bande est vide.
const EMPTY: f64 = 0.015;
const STEP: f64 = 0.01;

/// Écart entre deux pixels voisins qui compte comme un contour.
const EDGE: u8 = 40;

/// Ce que coûte de s'éloigner de la hauteur voulue, comparé à la part de contours.
const DISTANCE: f64 = 0.04;

/// Place trouvée à l'écran.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Room {
    pub y: f64,

    /// Rien d'important n'y est couvert, sur aucune des images regardées.
    pub clear: bool,
}

/// Hauteur la plus libre pour un texte haut de `height` (en fraction de l'image), au plus
/// près de `wanted` et pas plus bas que `bottom`. L'image est celle du montage à chacun des
/// `times`.
pub async fn free_height(
    ffmpeg: &Ffmpeg,
    project: &Project,
    project_dir: &Path,
    times: &[f64],
    height: f64,
    wanted: f64,
    bottom: f64,
) -> Result<Room> {
    if !(TOP..=1.0).contains(&bottom) {
        return Err(Error::invalid("max_y va de 0,15 à 1"));
    }

    let size = fit_short_side(project, 270);
    let mut frames = Vec::new();

    for &time in times {
        let pixels = frame_gray(ffmpeg, project, project_dir, time, size).await?;
        frames.push(edges(&pixels, size.0 as usize));
    }

    Ok(quietest(&frames, height, wanted, bottom))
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

fn quietest(frames: &[Vec<f64>], height: f64, wanted: f64, bottom: f64) -> Room {
    let worst = |y: f64| {
        let busy = frames.iter().map(|rows| band(rows, y, height));
        busy.fold(0.0, f64::max)
    };

    let cost = |y: f64| {
        let busy: f64 = frames.iter().map(|rows| band(rows, y, height)).sum();
        let mean = busy / frames.len().max(1) as f64;

        // Couvrir un texte sur une seule image reste une gêne.
        mean + worst(y) / 2.0 + DISTANCE * (y - wanted).abs()
    };

    let steps = ((bottom - TOP) / STEP).round() as usize;
    let best = (0..=steps)
        .map(|i| TOP + i as f64 * STEP)
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
        .unwrap_or(wanted);

    Room {
        y: (best * 100.0).round() / 100.0,
        clear: worst(best) < EMPTY,
    }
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
        let there = Room {
            y: 0.6,
            clear: true,
        };
        assert_eq!(quietest(&[image(0..0)], 0.1, 0.6, BOTTOM), there);
        assert_eq!(quietest(&[image(10..30)], 0.1, 0.6, BOTTOM), there);
    }

    #[test]
    fn moves_away_from_text_seen_on_any_frame() {
        // Texte de 0,5 à 0,7 sur une seule des images.
        let frames = [image(0..0), image(100..140), image(0..0)];
        let room = quietest(&frames, 0.1, 0.6, BOTTOM);
        assert!((0.43..=0.46).contains(&room.y) && room.clear, "{room:?}");

        // Plus près en descendant, si on l'y autorise.
        let room = quietest(&[image(90..140)], 0.1, 0.65, 0.8);
        assert!((0.74..=0.76).contains(&room.y) && room.clear, "{room:?}");

        // Nulle part où aller.
        assert!(!quietest(&[image(0..200)], 0.1, 0.6, BOTTOM).clear);
    }
}
