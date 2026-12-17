//! Flou de mouvement des éléments à plat : pendant un mouvement vif, une image est la moyenne
//! de quelques instants pris pendant que l'obturateur est ouvert.

use tiny_skia::Pixmap;

use super::{draw::Canvas, Element, Shape};
use crate::{Error, Result};

/// Mouvement en dessous duquel l'image reste nette, en pixels pendant la pose.
const STILL: f32 = 3.0;

/// Taille prêtée à un élément pour estimer ce que bouge son bord quand il grandit ou tourne,
/// en unités de dessin.
const REACH: f32 = 300.0;

impl Canvas<'_> {
    /// L'image à l'instant `t`, filée si quelque chose bouge vite.
    pub(super) fn exposed(&self, t: f32) -> Result<Pixmap> {
        let count = self.exposures(t);
        if count <= 1 {
            return self.draw(t);
        }

        let end = self.scene.length();
        let mut sum: Vec<u32> = Vec::new();
        for k in 0..count {
            let part = (k as f32 + 0.5) / count as f32 - 0.5;
            let pixmap = self.draw((t + self.shutter * part).clamp(0.0, end))?;

            if sum.is_empty() {
                sum = pixmap.data().iter().map(|&v| u32::from(v)).collect();
            } else {
                sum.iter_mut()
                    .zip(pixmap.data())
                    .for_each(|(s, &v)| *s += u32::from(v));
            }
        }

        // Moyenne de couleurs prémultipliées : elle reste prémultipliée.
        let (width, height) = (self.width, self.height);
        let mut out = Pixmap::new(width, height)
            .ok_or_else(|| Error::invalid("taille d'image impossible"))?;
        let count = count as u32;
        out.data_mut()
            .iter_mut()
            .zip(sum)
            .for_each(|(v, s)| *v = ((s + count / 2) / count) as u8);

        Ok(out)
    }

    /// Instants à mélanger : un seul si rien ne bouge assez pour se voir, 4 à 6 sinon.
    fn exposures(&self, t: f32) -> usize {
        if self.shutter <= 0.0 {
            return 1;
        }

        let half = self.shutter / 2.0;
        let moved = self.travel(&self.scene.root, t - half, t + half);
        match moved {
            m if m < STILL => 1,
            m if m < 24.0 => 4,
            m if m < 48.0 => 5,
            _ => 6,
        }
    }

    /// Chemin parcouru par l'élément qui bouge le plus, en pixels, entre `from` et `to`.
    fn travel(&self, element: &Element, from: f32, to: f32) -> f32 {
        // Les objets en volume se floutent eux-mêmes, selon leur rotation.
        if element.is_solid() || matches!(element.shape, Shape::Scene3d { .. }) {
            return 0.0;
        }

        let (width, height) = (self.width, self.height);
        let unit = self.unit;

        let own = match (element.pose(from), element.pose(to)) {
            (Some(a), Some(b)) => {
                let x = (b.x - a.x) * width as f32 + (b.dx - a.dx) * unit;
                let y = (b.y - a.y) * height as f32 + (b.dy - a.dy) * unit;
                let grown = (b.scale - a.scale).abs() * REACH * unit;
                let turned = (b.rotation - a.rotation).abs().to_radians() * REACH * unit;
                x.hypot(y) + grown + turned
            }
            _ => 0.0,
        };

        element
            .children()
            .map(|child| self.travel(child, from, to))
            .fold(own, f32::max)
    }
}
