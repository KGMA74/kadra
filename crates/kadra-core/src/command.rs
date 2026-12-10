//! Pattern Command : toute modification du projet passe par un [`EditCommand`]
//! exécuté par l'[`History`].

use serde::Serialize;
use uuid::Uuid;

use crate::{
    model::{Clip, MediaItem, Project, TextStyle, EPSILON, MIN_CLIP_DURATION},
    Error, Result,
};

pub trait EditCommand: Send {
    /// Ne doit rien modifier en cas d'erreur.
    fn apply(&mut self, project: &mut Project) -> Result<()>;
    fn undo(&mut self, project: &mut Project) -> Result<()>;
    fn label(&self) -> String;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Ui,
    Mcp,
}

struct Entry {
    command: Box<dyn EditCommand>,
    origin: Origin,
}

const MAX_HISTORY: usize = 500;

#[derive(Default)]
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
}

impl History {
    /// Applique la commande, vérifie les invariants et l'ajoute à l'historique.
    pub fn execute(
        &mut self,
        project: &mut Project,
        mut command: Box<dyn EditCommand>,
        origin: Origin,
    ) -> Result<String> {
        command.apply(project)?;
        if let Err(error) = project.validate() {
            command.undo(project)?;
            return Err(error);
        }
        let label = command.label();
        self.undone.clear();
        self.done.push(Entry { command, origin });
        if self.done.len() > MAX_HISTORY {
            self.done.remove(0);
        }
        Ok(label)
    }

    pub fn undo(&mut self, project: &mut Project) -> Result<String> {
        let mut entry = self.done.pop().ok_or(Error::NothingToUndo)?;
        let result = entry.command.undo(project);
        let label = entry.command.label();
        match result {
            Ok(()) => {
                self.undone.push(entry);
                Ok(label)
            }
            Err(error) => {
                self.done.push(entry);
                Err(error)
            }
        }
    }

    pub fn redo(&mut self, project: &mut Project) -> Result<String> {
        let mut entry = self.undone.pop().ok_or(Error::NothingToRedo)?;
        match entry.command.apply(project) {
            Ok(()) => {
                let label = entry.command.label();
                self.done.push(entry);
                Ok(label)
            }
            Err(error) => {
                self.undone.push(entry);
                Err(error)
            }
        }
    }

    /// Annule les commandes MCP au sommet de l'historique, en s'arrêtant à la
    /// première modification de l'utilisateur pour ne pas la perdre.
    pub fn undo_mcp(&mut self, project: &mut Project) -> Result<usize> {
        let mut count = 0;
        while self.done.last().is_some_and(|e| e.origin == Origin::Mcp) {
            self.undo(project)?;
            count += 1;
        }
        Ok(count)
    }

    /// Nombre de commandes MCP encore annulables.
    pub fn mcp_count(&self) -> usize {
        self.done.iter().filter(|e| e.origin == Origin::Mcp).count()
    }

    pub fn undo_label(&self) -> Option<String> {
        self.done.last().map(|e| e.command.label())
    }

    pub fn redo_label(&self) -> Option<String> {
        self.undone.last().map(|e| e.command.label())
    }
}

/// Copie des clips des pistes touchées, pour restaurer l'état exact.
#[derive(Default)]
struct Saved(Vec<(Uuid, Vec<Clip>)>);

impl Saved {
    /// Applique `edit` après avoir sauvegardé les pistes ; restaure en cas d'erreur.
    fn edit(
        &mut self,
        project: &mut Project,
        track_ids: &[Uuid],
        edit: impl FnOnce(&mut Project) -> Result<()>,
    ) -> Result<()> {
        self.0.clear();
        for id in track_ids {
            if self.0.iter().all(|(saved, _)| saved != id) {
                self.0
                    .push((*id, project.editable_track(*id)?.clips.clone()));
            }
        }
        if let Err(error) = edit(project) {
            self.restore(project)?;
            return Err(error);
        }
        for id in track_ids {
            project.track_mut(*id)?.sort();
        }
        Ok(())
    }

    fn restore(&mut self, project: &mut Project) -> Result<()> {
        for (id, clips) in self.0.drain(..) {
            project.track_mut(id)?.clips = clips;
        }
        Ok(())
    }
}

fn clip_in(project: &mut Project, track_id: Uuid, clip_id: Uuid) -> Result<&mut Clip> {
    project
        .track_mut(track_id)?
        .clips
        .iter_mut()
        .find(|c| c.id == clip_id)
        .ok_or(Error::ClipNotFound(clip_id))
}

/// Les trois quarts des commandes : une modification de clips, annulée en
/// restaurant les pistes sauvegardées.
macro_rules! clip_command {
    ($(#[$doc:meta])* $name:ident { $($field:ident : $ty:ty),* $(,)? }, $label:expr, $apply:expr) => {
        $(#[$doc])*
        pub struct $name {
            $($field: $ty,)*
            saved: Saved,
        }

        impl $name {
            pub fn new($($field: $ty),*) -> Self {
                Self { $($field,)* saved: Saved::default() }
            }
        }

        impl EditCommand for $name {
            fn apply(&mut self, project: &mut Project) -> Result<()> {
                let mut saved = std::mem::take(&mut self.saved);
                let run: fn(&Self, &mut Saved, &mut Project) -> Result<()> = $apply;
                let result = run(self, &mut saved, project);
                self.saved = saved;
                result
            }

            fn undo(&mut self, project: &mut Project) -> Result<()> {
                self.saved.restore(project)
            }

            fn label(&self) -> String {
                $label.into()
            }
        }
    };
}

clip_command!(
    AddClip {
        track_id: Uuid,
        clip: Clip
    },
    "Ajouter un clip",
    |this, saved, project| saved.edit(project, &[this.track_id], |p| {
        p.track_mut(this.track_id)?.clips.push(this.clip.clone());
        Ok(())
    })
);

clip_command!(
    AddText {
        track_id: Uuid,
        clip: Clip
    },
    "Ajouter un texte",
    |this, saved, project| saved.edit(project, &[this.track_id], |p| {
        p.track_mut(this.track_id)?.clips.push(this.clip.clone());
        Ok(())
    })
);

clip_command!(
    /// Avec `ripple`, les clips suivants de la piste avancent pour combler le trou.
    RemoveClip { clip_id: Uuid, ripple: bool },
    "Supprimer un clip",
    |this, saved, project| {
        let (track, clip) = project.clip(this.clip_id)?;
        let (track_id, start, duration) = (track.id, clip.start, clip.duration());
        saved.edit(project, &[track_id], |p| {
            let track = p.track_mut(track_id)?;
            track.clips.retain(|c| c.id != this.clip_id);
            if this.ripple {
                for clip in track.clips.iter_mut().filter(|c| c.start > start) {
                    clip.start = (clip.start - duration).max(0.0);
                }
            }
            Ok(())
        })
    }
);

clip_command!(
    MoveClip { clip_id: Uuid, track_id: Option<Uuid>, start: f64 },
    "Déplacer un clip",
    |this, saved, project| {
        let from = project.clip(this.clip_id)?.0.id;
        let to = this.track_id.unwrap_or(from);
        saved.edit(project, &[from, to], |p| {
            clip_in(p, from, this.clip_id)?.start = this.start;
            if from != to {
                let source = p.track_mut(from)?;
                let index = source
                    .clips
                    .iter()
                    .position(|c| c.id == this.clip_id)
                    .ok_or(Error::ClipNotFound(this.clip_id))?;
                let clip = source.clips.remove(index);
                p.track_mut(to)?.clips.push(clip);
            }
            Ok(())
        })
    }
);

clip_command!(
    TrimClip {
        clip_id: Uuid,
        start: f64,
        in_point: f64,
        out_point: f64
    },
    "Rogner un clip",
    |this, saved, project| {
        let track_id = project.clip(this.clip_id)?.0.id;
        saved.edit(project, &[track_id], |p| {
            let clip = clip_in(p, track_id, this.clip_id)?;
            clip.start = this.start;
            clip.in_point = this.in_point;
            clip.out_point = this.out_point;
            if clip.text.is_some() {
                // Un texte n'a pas de source : seule sa durée compte.
                clip.out_point = this.out_point - this.in_point;
                clip.in_point = 0.0;
            }
            clip.fit_fades();
            Ok(())
        })
    }
);

clip_command!(
    SplitClip {
        clip_id: Uuid,
        at: f64,
        right_id: Uuid
    },
    "Couper un clip",
    |this, saved, project| {
        let (track, clip) = project.clip(this.clip_id)?;
        let track_id = track.id;
        let offset = this.at - clip.start;
        if !offset.is_finite()
            || offset < MIN_CLIP_DURATION - EPSILON
            || offset > clip.duration() - MIN_CLIP_DURATION + EPSILON
        {
            return Err(Error::invalid(format!(
                "impossible de couper à {:.2} s : le clip va de {:.2} à {:.2} s",
                this.at,
                clip.start,
                clip.end()
            )));
        }
        saved.edit(project, &[track_id], |p| {
            let left = clip_in(p, track_id, this.clip_id)?;
            let mut right = left.clone();
            let cut = left.in_point + offset;

            left.out_point = cut;
            left.fade_out = 0.0;
            left.fit_fades();

            right.id = this.right_id;
            right.start = this.at;
            right.in_point = cut;
            right.fade_in = 0.0;
            if right.text.is_some() {
                right.out_point -= cut;
                right.in_point = 0.0;
            }
            right.fit_fades();
            p.track_mut(track_id)?.clips.push(right);
            Ok(())
        })
    }
);

clip_command!(
    UpdateText {
        clip_id: Uuid,
        style: TextStyle
    },
    "Modifier un texte",
    |this, saved, project| {
        let track_id = project.clip(this.clip_id)?.0.id;
        saved.edit(project, &[track_id], |p| {
            clip_in(p, track_id, this.clip_id)?.text = Some(this.style.clone());
            Ok(())
        })
    }
);

clip_command!(
    SetAudio {
        clip_id: Uuid,
        volume_db: f64,
        fade_in: f64,
        fade_out: f64
    },
    "Régler le son et les fondus",
    |this, saved, project| {
        let track_id = project.clip(this.clip_id)?.0.id;
        saved.edit(project, &[track_id], |p| {
            let clip = clip_in(p, track_id, this.clip_id)?;
            clip.volume_db = this.volume_db;
            clip.fade_in = this.fade_in;
            clip.fade_out = this.fade_out;
            Ok(())
        })
    }
);

pub struct ImportMedia {
    item: MediaItem,
}

impl ImportMedia {
    pub fn new(item: MediaItem) -> Self {
        Self { item }
    }
}

impl EditCommand for ImportMedia {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        if project.media.iter().any(|m| m.path == self.item.path) {
            return Err(Error::invalid(format!(
                "« {} » est déjà importé",
                self.item.file_name()
            )));
        }
        project.media.push(self.item.clone());
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        let index = project
            .media
            .iter()
            .position(|m| m.id == self.item.id)
            .ok_or(Error::MediaNotFound(self.item.id))?;
        // Garde le proxy calculé entre-temps pour un éventuel rétablissement.
        self.item = project.media.remove(index);
        Ok(())
    }

    fn label(&self) -> String {
        format!("Importer {}", self.item.file_name())
    }
}

/// Muet / verrou d'une piste.
pub struct SetTrack {
    track_id: Uuid,
    muted: bool,
    locked: bool,
}

impl SetTrack {
    pub fn new(track_id: Uuid, muted: bool, locked: bool) -> Self {
        Self {
            track_id,
            muted,
            locked,
        }
    }

    fn swap(&mut self, project: &mut Project) -> Result<()> {
        let track = project.track_mut(self.track_id)?;
        std::mem::swap(&mut track.muted, &mut self.muted);
        std::mem::swap(&mut track.locked, &mut self.locked);
        Ok(())
    }
}

impl EditCommand for SetTrack {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        self.swap(project)
    }

    fn label(&self) -> String {
        "Régler une piste".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{clip, media, sample, text_clip};

    /// apply change l'état, undo le restaure, redo le rétablit.
    fn check(mut project: Project, command: impl EditCommand + 'static) -> Project {
        let before = project.clone();
        let mut history = History::default();
        history
            .execute(&mut project, Box::new(command), Origin::Ui)
            .unwrap();
        let after = project.clone();
        assert_ne!(after, before, "la commande doit changer le projet");
        history.undo(&mut project).unwrap();
        assert_eq!(project, before, "undo doit restaurer l'état initial");
        history.redo(&mut project).unwrap();
        assert_eq!(project, after, "redo doit rétablir l'état");
        after
    }

    fn check_refused(mut project: Project, command: impl EditCommand + 'static) -> Error {
        let before = project.clone();
        let mut history = History::default();
        let error = history
            .execute(&mut project, Box::new(command), Origin::Ui)
            .unwrap_err();
        assert_eq!(project, before, "un refus ne doit rien modifier");
        assert!(history.undo_label().is_none());
        error
    }

    #[test]
    fn add_clip() {
        let p = sample();
        let (track, media) = (p.tracks[1].id, p.media[0].id);
        let after = check(p, AddClip::new(track, clip(media, 8.0, 0.0, 2.0)));
        assert_eq!(after.tracks[1].clips.len(), 3);
    }

    #[test]
    fn add_clip_keeps_order() {
        let mut p = sample();
        p.tracks[1].clips.remove(0);
        let (track, media) = (p.tracks[1].id, p.media[0].id);
        let after = check(p, AddClip::new(track, clip(media, 0.0, 0.0, 2.0)));
        assert_eq!(after.tracks[1].clips[0].start, 0.0);
    }

    #[test]
    fn add_clip_refuses_overlap() {
        let p = sample();
        let (track, media) = (p.tracks[1].id, p.media[0].id);
        check_refused(p, AddClip::new(track, clip(media, 1.0, 0.0, 2.0)));
    }

    #[test]
    fn add_text() {
        let p = sample();
        let track = p.tracks[0].id;
        check(p, AddText::new(track, text_clip("Salut", 5.0, 1.0)));
    }

    #[test]
    fn remove_clip() {
        let p = sample();
        let id = p.tracks[1].clips[0].id;
        let after = check(p, RemoveClip::new(id, false));
        assert_eq!(after.tracks[1].clips[0].start, 4.0);
    }

    #[test]
    fn remove_clip_ripple() {
        let p = sample();
        let id = p.tracks[1].clips[0].id;
        let after = check(p, RemoveClip::new(id, true));
        assert_eq!(after.tracks[1].clips[0].start, 0.0);
        assert_eq!(after.tracks[3].clips[0].start, 0.0);
    }

    #[test]
    fn move_clip_same_track() {
        let p = sample();
        let id = p.tracks[1].clips[0].id;
        let after = check(p, MoveClip::new(id, None, 9.0));
        assert_eq!(after.tracks[1].clips[1].id, id);
    }

    #[test]
    fn move_clip_other_track() {
        let p = sample();
        let (id, to) = (p.tracks[2].clips[0].id, p.tracks[3].id);
        let after = check(p, MoveClip::new(id, Some(to), 8.0));
        assert!(after.tracks[2].clips.is_empty());
        assert_eq!(after.tracks[3].clips.len(), 2);
    }

    #[test]
    fn move_clip_refuses_incompatible_track_and_negative_start() {
        let p = sample();
        let (id, to) = (p.tracks[2].clips[0].id, p.tracks[1].id);
        check_refused(p.clone(), MoveClip::new(id, Some(to), 20.0));
        check_refused(p.clone(), MoveClip::new(id, None, -1.0));
        check_refused(p, MoveClip::new(id, None, f64::NAN));
    }

    #[test]
    fn trim_clip_fits_fades() {
        let mut p = sample();
        p.tracks[1].clips[0].fade_in = 1.0;
        p.tracks[1].clips[0].fade_out = 1.0;
        let id = p.tracks[1].clips[0].id;
        let after = check(p, TrimClip::new(id, 1.0, 3.0, 4.0));
        let c = &after.tracks[1].clips[0];
        assert_eq!((c.start, c.duration()), (1.0, 1.0));
        assert_eq!((c.fade_in, c.fade_out), (0.5, 0.5));
    }

    #[test]
    fn trim_text_rebases_in_point() {
        let p = sample();
        let id = p.tracks[0].clips[0].id;
        let after = check(p, TrimClip::new(id, 0.5, -0.5, 2.0));
        let c = &after.tracks[0].clips[0];
        assert_eq!((c.start, c.in_point, c.out_point), (0.5, 0.0, 2.5));
    }

    #[test]
    fn trim_refuses_past_media_end() {
        let p = sample();
        let id = p.tracks[1].clips[1].id;
        check_refused(p, TrimClip::new(id, 4.0, 10.0, 21.0));
    }

    #[test]
    fn split_clip() {
        let mut p = sample();
        p.tracks[1].clips[0].fade_in = 0.5;
        p.tracks[1].clips[0].fade_out = 0.5;
        let id = p.tracks[1].clips[0].id;
        let right = Uuid::new_v4();
        let after = check(p, SplitClip::new(id, 1.5, right));
        let [l, r] = [&after.tracks[1].clips[0], &after.tracks[1].clips[1]];
        assert_eq!((l.in_point, l.out_point, l.end()), (2.0, 3.5, 1.5));
        assert_eq!(
            (r.id, r.start, r.in_point, r.out_point),
            (right, 1.5, 3.5, 6.0)
        );
        assert_eq!((l.fade_in, l.fade_out), (0.5, 0.0));
        assert_eq!((r.fade_in, r.fade_out), (0.0, 0.5));
    }

    #[test]
    fn split_text() {
        let p = sample();
        let id = p.tracks[0].clips[0].id;
        let after = check(p, SplitClip::new(id, 1.5, Uuid::new_v4()));
        let r = &after.tracks[0].clips[1];
        assert_eq!((r.start, r.in_point, r.out_point), (1.5, 0.0, 1.5));
    }

    #[test]
    fn split_refuses_outside_or_at_edge() {
        let p = sample();
        let id = p.tracks[1].clips[0].id;
        for at in [0.0, 4.0, 12.0, f64::NAN] {
            check_refused(p.clone(), SplitClip::new(id, at, Uuid::new_v4()));
        }
    }

    #[test]
    fn update_text() {
        let p = sample();
        let id = p.tracks[0].clips[0].id;
        let style = TextStyle {
            content: "Nouveau".into(),
            ..TextStyle::default()
        };
        check(p.clone(), UpdateText::new(id, style.clone()));
        // Un clip vidéo n'accepte pas de texte.
        let video = p.tracks[1].clips[0].id;
        check_refused(p, UpdateText::new(video, style));
    }

    #[test]
    fn set_audio() {
        let p = sample();
        let id = p.tracks[3].clips[0].id;
        check(p.clone(), SetAudio::new(id, -12.0, 0.5, 1.0));
        check_refused(p, SetAudio::new(id, 40.0, 0.0, 0.0));
    }

    #[test]
    fn import_media() {
        let p = sample();
        let duplicate = p.media[0].clone();
        check(p.clone(), ImportMedia::new(media("new.mp4", 3.0, true)));
        check_refused(p, ImportMedia::new(duplicate));
    }

    #[test]
    fn set_track() {
        let p = sample();
        let id = p.tracks[0].id;
        let after = check(p, SetTrack::new(id, true, true));
        assert!(after.tracks[0].muted && after.tracks[0].locked);
    }

    #[test]
    fn locked_track_refuses_edits_but_can_be_unlocked() {
        let mut p = sample();
        p.tracks[1].locked = true;
        let id = p.tracks[1].clips[0].id;
        let error = check_refused(p.clone(), RemoveClip::new(id, false));
        assert!(matches!(error, Error::TrackLocked(_)));
        let track = p.tracks[1].id;
        check(p, SetTrack::new(track, false, false));
    }

    #[test]
    fn new_command_clears_redo() {
        let mut p = sample();
        let mut h = History::default();
        let id = p.tracks[3].clips[0].id;
        let set = |h: &mut History, p: &mut Project, db| {
            h.execute(p, Box::new(SetAudio::new(id, db, 0.0, 0.0)), Origin::Ui)
                .unwrap()
        };
        set(&mut h, &mut p, -1.0);
        h.undo(&mut p).unwrap();
        set(&mut h, &mut p, -2.0);
        assert!(matches!(h.redo(&mut p), Err(Error::NothingToRedo)));
    }

    #[test]
    fn undo_mcp_stops_at_user_edit() {
        let mut p = sample();
        let mut h = History::default();
        let id = p.tracks[3].clips[0].id;
        let mut expected = p.clone();
        for (db, origin) in [
            (-1.0, Origin::Mcp),
            (-2.0, Origin::Ui),
            (-3.0, Origin::Mcp),
            (-4.0, Origin::Mcp),
        ] {
            h.execute(&mut p, Box::new(SetAudio::new(id, db, 0.0, 0.0)), origin)
                .unwrap();
            if db == -2.0 {
                expected = p.clone();
            }
        }
        assert_eq!(h.undo_mcp(&mut p).unwrap(), 2);
        assert_eq!(p, expected);
        assert_eq!(h.mcp_count(), 1);
    }
}
