//! Lueur autour des objets qui éclairent.

use tiny_skia::{BlendMode, FilterQuality, PixmapPaint, Transform};

use super::{
    super::{
        draw::Canvas,
        pen::{smear, Pen},
    },
    build::Solid,
    pixmap,
    project::{joined, projection, window, Moment},
    Look, SHADOW_SCALE,
};
use crate::Result;

/// Étendue et éclat de chaque couche, l'étendue en part de la taille de l'objet.
const LAYERS: [(f32, f32); 2] = [(0.35, 0.8), (1.3, 0.45)];

/// Étendue au plus, en pixels de l'image réduite.
const MAX_SPREAD: f32 = 40.0;

impl Canvas<'_> {
    pub(super) fn glow(&self, pen: &mut Pen, solids: &[Solid], moment: &Moment) -> Result<()> {
        let small = |side: u32| ((side as f32 * SHADOW_SCALE).ceil() as u32).max(1);
        let size = (small(pen.pixmap.width()), small(pen.pixmap.height()));
        let place = pen.place.post_scale(SHADOW_SCALE, SHADOW_SCALE);
        let pixels = projection(&moment.view, place);

        let spots = (0..solids.len()).filter(|i| solids[*i].shines).map(|i| {
            let alone = i..=i;
            window(&pixels, &solids[alone.clone()], &moment.placed[alone], size)
        });
        let spots: Vec<_> = spots.flatten().collect();
        let Some(area) = spots.iter().copied().reduce(joined) else {
            return Ok(());
        };

        let widest = spots.iter().map(|spot| spot.width.min(spot.height)).max();
        let widest = widest.unwrap_or(0) as f32;
        let spread = |part: f32| (widest * part).clamp(0.5, MAX_SPREAD);
        let area = area.widened((spread(LAYERS[1].0) * 3.0).ceil() as u32 + 1, size);

        // Les autres objets sont dessinés en noir : ils cachent la lumière sans en donner.
        let eye = moment.view.eye();
        let mut drawn = self.render(solids, &moment.placed, &pixels, eye, area, Look::Glow)?;
        for pixel in drawn.chunks_exact_mut(4) {
            pixel[3] = pixel[0].max(pixel[1]).max(pixel[2]);
        }

        let light = pixmap(drawn, (area.width, area.height))?;
        let grow = Transform::from_scale(1.0 / SHADOW_SCALE, 1.0 / SHADOW_SCALE)
            .pre_translate(area.left as f32, area.top as f32);
        for (part, bright) in LAYERS {
            // Étalée, la lumière d'un petit point ne se verrait plus.
            let ratio = widest / spread(part);
            let gain = bright / (1.0 - (-ratio * ratio / 8.0).exp()).max(0.02);

            let mut halo = light.clone();
            (0..4).for_each(|channel| smear(&mut halo, spread(part), channel, gain));

            let paint = PixmapPaint {
                opacity: pen.alpha.clamp(0.0, 1.0),
                quality: FilterQuality::Bilinear,
                blend_mode: BlendMode::Screen,
            };
            pen.pixmap
                .draw_pixmap(0, 0, halo.as_ref(), &paint, grow, None);
        }
        Ok(())
    }
}
