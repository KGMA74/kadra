//! Finition du projet au rendu : push-in des plans longs, coups de zoom sur les mots,
//! grain et vignettage des images filmées, sous les textes et les scènes.

use std::f64::consts::PI;

use super::Builder;
use crate::model::{
    finish::{PUNCH, PUNCH_DOWN, PUNCH_UP, PUSH_IN},
    Clip,
};

impl Builder<'_> {
    /// Grossissement dû à la finition, selon le temps du clip ; `at` : instant, pour une
    /// image seule. Rien pour un clip posé par-dessus, une scène ou une piste secondaire.
    pub(super) fn finishing(&self, clip: &Clip, at: Option<f64>) -> Option<String> {
        let finish = self.project.finish.as_ref()?;
        let media = self.project.media(clip.media_id?).ok()?;
        if !self.main || media.scene.is_some() || clip.is_floating() {
            return None;
        }

        let length = clip.end() - clip.start;
        let push = finish.pushes(self.project, self.main, clip);

        if let Some(local) = at {
            let push = if push { PUSH_IN * local / length } else { 0.0 };
            let zoom = 1.0 + push + finish.punch_at(clip.start + local);
            return (zoom > 1.0).then(|| format!("{zoom:.5}"));
        }

        let mut terms = Vec::new();
        if push {
            terms.push(format!("{PUSH_IN}*t/{length:.6}"));
        }

        let top = PUNCH_UP + PUNCH_DOWN;
        for at in finish.punches.iter().map(|at| at - clip.start) {
            if at < -top || at >= length {
                continue;
            }
            let (peak, end) = (at + PUNCH_UP, at + top);
            terms.push(format!(
                "{PUNCH}*(gte(t,{at:.6})*lt(t,{peak:.6})*(t-{at:.6})/{PUNCH_UP}\
                 +gte(t,{peak:.6})*lt(t,{end:.6})*({end:.6}-t)/{PUNCH_DOWN})"
            ));
        }

        (!terms.is_empty()).then(|| format!("(1+{})", terms.join("+")))
    }

    /// Pose le grain et le vignettage sur ce qui est déjà dessiné, une seule fois : les
    /// textes et les scènes posés ensuite restent nets et gardent leur contraste.
    pub(super) fn grade_footage(&mut self) {
        let grade = self.grade();
        if grade.is_empty() {
            return;
        }

        let next = self.label('v');
        self.chains.push(format!(
            "[{}]{}[{next}]",
            self.canvas,
            grade.trim_end_matches(',')
        ));
        self.canvas = next;
    }

    pub(super) fn is_scene(&self, clip: &Clip) -> bool {
        clip.media_id
            .and_then(|id| self.project.media(id).ok())
            .is_some_and(|m| m.scene.is_some())
    }

    /// Grain et vignettage, la première fois seulement ; rien ensuite.
    pub(super) fn grade(&mut self) -> String {
        let Some(finish) = &self.project.finish else {
            return String::new();
        };
        if std::mem::replace(&mut self.graded, true) {
            return String::new();
        }

        let mut filters = String::new();
        if finish.vignette > 0.0 {
            filters += &format!("vignette=angle={:.4},", finish.vignette * PI);
        }
        let grain = (finish.grain * 100.0).round();
        if grain > 0.0 {
            filters += &format!("noise=alls={grain}:allf=t,");
        }
        filters
    }
}
