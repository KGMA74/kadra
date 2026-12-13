//! Vraies images et dessins d'une scène, pris dans les fichiers du projet.

use std::{collections::HashMap, sync::Arc};

use tiny_skia::{
    FillRule, FilterQuality, Paint, Pattern, Pixmap, PixmapPaint, SpreadMode, Transform,
};

use super::{
    pen::{plate, Pen},
    solid::gpu::halved,
};
use crate::{Error, Result};

/// Contenu des fichiers que nomme une scène, par ce nom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Files {
    pub pictures: HashMap<String, Arc<Photo>>,

    /// Dessins SVG.
    pub drawings: HashMap<String, Arc<str>>,
}

impl Files {
    pub fn picture(&self, name: &str) -> Option<&Photo> {
        self.pictures.get(name).map(Arc::as_ref)
    }
}

/// Image et ses réductions : réduite d'un coup, elle serait crénelée.
#[derive(Debug, Clone, PartialEq)]
pub struct Photo {
    levels: Vec<Pixmap>,
}

impl Photo {
    /// Image PNG, transparente ou non.
    pub fn read(png: &[u8]) -> Result<Self> {
        Pixmap::decode_png(png)
            .map(Self::new)
            .map_err(|error| Error::invalid(format!("image illisible : {error}")))
    }

    pub fn new(pixmap: Pixmap) -> Self {
        let mut levels = vec![pixmap];
        while let Some(last) = levels.last() {
            let (width, height) = (last.width(), last.height());
            if width.min(height) < 16 {
                break;
            }
            let smaller = tiny_skia::IntSize::from_wh(width / 2, height / 2)
                .and_then(|size| Pixmap::from_vec(halved(last.data(), (width, height)), size));
            match smaller {
                Some(smaller) => levels.push(smaller),
                None => break,
            }
        }
        Self { levels }
    }

    pub fn size(&self) -> (f32, f32) {
        (
            self.levels[0].width() as f32,
            self.levels[0].height() as f32,
        )
    }

    /// Réduction la plus proche de cette taille, sans être plus petite. `zoom` : pixels de
    /// l'image finale pour un pixel d'origine.
    fn level(&self, zoom: f32) -> &Pixmap {
        let halvings = (1.0 / zoom.max(1e-4)).log2().floor().max(0.0) as usize;
        &self.levels[halvings.min(self.levels.len() - 1)]
    }
}

impl Pen<'_> {
    /// Image centrée dans une boîte. `fill` : elle la remplit et déborde, coupée ; sinon elle
    /// y tient entière.
    pub fn photo(&mut self, photo: &Photo, size: (f32, f32), radius: f32, fill: bool) {
        let (w, h) = photo.size();
        let (across, down) = (size.0 / w, size.1 / h);
        let scale = if fill {
            across.max(down)
        } else {
            across.min(down)
        };
        let shown = (size.0.min(w * scale), size.1.min(h * scale));

        let level = photo.level(scale * self.place.sx.hypot(self.place.ky));
        let (wide, tall) = (level.width() as f32, level.height() as f32);
        let place = Transform::from_scale(w * scale / wide, h * scale / tall)
            .pre_translate(-wide / 2.0, -tall / 2.0);

        // Sans coin à couper, la copie directe lisse aussi ses bords.
        let whole = w * scale <= shown.0 + 0.5 && h * scale <= shown.1 + 0.5;
        if whole && radius <= 0.0 {
            let paint = PixmapPaint {
                opacity: self.alpha.clamp(0.0, 1.0),
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            let place = self.place.pre_concat(place);
            self.pixmap
                .draw_pixmap(0, 0, level.as_ref(), &paint, place, None);
            return;
        }

        let paint = Paint {
            shader: Pattern::new(
                level.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bilinear,
                self.alpha.clamp(0.0, 1.0),
                place,
            ),
            anti_alias: true,
            ..Paint::default()
        };
        if let Some(path) = plate(shown.0, shown.1, radius) {
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, self.place, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_copy_is_smooth() {
        // Un damier d'un pixel devient un gris uni, et non un motif au hasard.
        let mut board = Pixmap::new(64, 64).unwrap();
        for (i, pixel) in board.data_mut().chunks_exact_mut(4).enumerate() {
            let value = if (i / 64 + i % 64) % 2 == 0 { 255 } else { 0 };
            pixel.copy_from_slice(&[value, value, value, 255]);
        }
        let photo = Photo::new(board);
        assert_eq!(photo.size(), (64.0, 64.0));
        assert_eq!(photo.level(1.0).width(), 64);
        assert_eq!(photo.level(0.25).width(), 16);
        assert!((127..=128).contains(&photo.level(0.25).data()[0]));
        assert_eq!(photo.level(0.0001).width(), 8);
        assert!(Photo::read(b"rien").is_err());
    }
}
