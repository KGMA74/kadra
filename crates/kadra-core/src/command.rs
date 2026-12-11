//! Pattern Command : toute modification du projet passe par un [`EditCommand`]
//! exécuté par l'[`History`].

use serde::Serialize;
use uuid::Uuid;

use crate::{
    model::{
        Clip, Framing, MediaItem, Project, TextStyle, Track, TrackKind, TrackRole, Transition,
        EPSILON, MIN_CLIP_DURATION, SPEED_RANGE,
    },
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

    /// Auteur de la dernière modification.
    pub fn last_origin(&self) -> Option<Origin> {
        self.done.last().map(|e| e.origin)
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
        let (track, clip) = project.clip(this.clip_id)?;
        let track_id = track.id;
        let media = clip.media_id.map(|id| project.media(id)).transpose()?;
        let sourceless = media.is_none_or(|m| m.still);
        saved.edit(project, &[track_id], |p| {
            let clip = clip_in(p, track_id, this.clip_id)?;
            clip.start = this.start;
            clip.in_point = this.in_point;
            clip.out_point = this.out_point;
            if sourceless {
                // Un texte ou une image n'a pas de source : seule sa durée compte.
                clip.rebase_text();
                clip.out_point -= clip.in_point;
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
            let clip = clip_in(p, track_id, this.clip_id)?;
            let mut right = clip.after(this.at);
            right.id = this.right_id;
            *clip = clip.before(this.at);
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

clip_command!(
    /// Remplace un média par un autre de même durée, dans tous les clips.
    ReplaceMedia { from: Uuid, to: Uuid },
    "Remplacer un média",
    |this, saved, project| {
        let uses = |c: &Clip| c.media_id == Some(this.from);
        let tracks: Vec<Uuid> = project
            .tracks
            .iter()
            .filter(|t| t.clips.iter().any(uses))
            .map(|t| t.id)
            .collect();
        saved.edit(project, &tracks, |p| {
            for clip in p.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                if clip.media_id == Some(this.from) {
                    clip.media_id = Some(this.to);
                }
            }
            Ok(())
        })
    }
);

clip_command!(
    SetFraming {
        clip_id: Uuid,
        framing: Framing
    },
    "Cadrer un clip",
    |this, saved, project| {
        let track = project.clip(this.clip_id)?.0;
        if track.kind != TrackKind::Video {
            return Err(Error::invalid("ce clip n'a pas d'image à cadrer"));
        }
        let track_id = track.id;
        saved.edit(project, &[track_id], |p| {
            clip_in(p, track_id, this.clip_id)?.framing = this.framing;
            Ok(())
        })
    }
);

clip_command!(
    SetTransition {
        clip_id: Uuid,
        transition: Option<Transition>
    },
    "Régler une transition",
    |this, saved, project| {
        let track_id = project.clip(this.clip_id)?.0.id;
        saved.edit(project, &[track_id], |p| {
            clip_in(p, track_id, this.clip_id)?.transition = this.transition;
            Ok(())
        })
    }
);

clip_command!(
    /// Avec `ripple`, les clips suivants de la piste suivent le changement de durée.
    SetSpeed { clip_id: Uuid, speed: f64, ripple: bool },
    "Changer la vitesse",
    |this, saved, project| {
        let track_id = project.clip(this.clip_id)?.0.id;
        // Une vitesse nulle donnerait des positions infinies.
        if !SPEED_RANGE.contains(&this.speed) {
            return Err(Error::invalid("la vitesse doit être entre 0,25 et 4"));
        }
        saved.edit(project, &[track_id], |p| {
            let clip = clip_in(p, track_id, this.clip_id)?;
            let old_end = clip.end();
            clip.speed = this.speed;
            clip.fit_fades();
            let shift = clip.end() - old_end;
            if this.ripple {
                let clips = &mut p.track_mut(track_id)?.clips;
                let after = clips
                    .iter_mut()
                    .filter(|c| c.id != this.clip_id && c.start > old_end - EPSILON);
                for clip in after {
                    clip.start += shift;
                }
            }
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
    before: (bool, bool),
}

impl SetTrack {
    pub fn new(track_id: Uuid, muted: bool, locked: bool) -> Self {
        Self {
            track_id,
            muted,
            locked,
            before: (muted, locked),
        }
    }
}

impl EditCommand for SetTrack {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        let track = project.track_mut(self.track_id)?;
        self.before = (track.muted, track.locked);
        (track.muted, track.locked) = (self.muted, self.locked);
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        let track = project.track_mut(self.track_id)?;
        (track.muted, track.locked) = self.before;
        Ok(())
    }

    fn label(&self) -> String {
        "Régler une piste".into()
    }
}

/// Retire des passages de la timeline, sur toutes les pistes, et resserre la suite.
/// La musique n'est pas hachée : elle est seulement écourtée si elle s'arrêtait
/// avec le montage.
pub struct CutRanges {
    ranges: Vec<(f64, f64)>,
    /// Pistes après la coupe, gardées pour que `redo` retrouve les mêmes identifiants.
    result: Option<Vec<(Uuid, Vec<Clip>)>>,
    saved: Saved,
}

impl CutRanges {
    pub fn new(ranges: Vec<(f64, f64)>) -> Self {
        Self {
            ranges,
            result: None,
            saved: Saved::default(),
        }
    }

    fn compute(&self, project: &Project) -> Result<Vec<(Uuid, Vec<Clip>)>> {
        let ranges = merge_ranges(&self.ranges)?;
        let first = ranges[0].0;
        let (music, others): (Vec<_>, Vec<_>) = project
            .tracks
            .iter()
            .filter(|t| t.end() > first + EPSILON)
            .partition(|t| t.role == TrackRole::Music);

        let mut result: Vec<(Uuid, Vec<Clip>)> = others
            .iter()
            .map(|t| (t.id, cut_clips(&t.clips, &ranges)))
            .collect();

        let end = |clips: &[Clip]| clips.iter().map(Clip::end).fold(0.0, f64::max);
        let old_end = others.iter().map(|t| t.end()).fold(0.0, f64::max);
        let new_end = project
            .tracks
            .iter()
            .filter(|t| t.role != TrackRole::Music)
            .map(|t| {
                let cut = result.iter().find(|(id, _)| *id == t.id);
                cut.map_or_else(|| t.end(), |(_, clips)| end(clips))
            })
            .fold(0.0, f64::max);
        for track in music {
            let ended_with_the_edit = track.end() <= old_end + 0.05;
            if ended_with_the_edit && track.end() > new_end + EPSILON && !track.locked {
                let tail = (new_end, track.end());
                result.push((track.id, cut_clips(&track.clips, &[tail])));
            }
        }
        if result.is_empty() {
            return Err(Error::invalid("il n'y a rien à couper à cet endroit"));
        }
        Ok(result)
    }
}

impl EditCommand for CutRanges {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        let result = match self.result.take() {
            Some(result) => result,
            None => self.compute(project)?,
        };
        let ids: Vec<Uuid> = result.iter().map(|(id, _)| *id).collect();
        self.saved.edit(project, &ids, |p| {
            for (id, clips) in &result {
                p.track_mut(*id)?.clips.clone_from(clips);
            }
            Ok(())
        })?;
        self.result = Some(result);
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        self.saved.restore(project)
    }

    fn label(&self) -> String {
        match self.ranges.len() {
            1 => "Couper un passage".into(),
            n => format!("Couper {n} passages"),
        }
    }
}

/// Trie et fusionne les passages.
fn merge_ranges(ranges: &[(f64, f64)]) -> Result<Vec<(f64, f64)>> {
    if ranges.is_empty() {
        return Err(Error::invalid("aucun passage à couper"));
    }
    for (start, end) in ranges {
        if !start.is_finite() || !end.is_finite() || *start < 0.0 || *end - *start < 0.01 {
            return Err(Error::invalid(format!(
                "passage invalide : de {start:.2} à {end:.2} s"
            )));
        }
    }
    let mut sorted = ranges.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (start, end) in sorted {
        match merged.last_mut() {
            Some(last) if start <= last.1 + EPSILON => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    Ok(merged)
}

/// `ranges` triés et disjoints ; traités du dernier au premier pour que les instants
/// restent justes.
fn cut_clips(clips: &[Clip], ranges: &[(f64, f64)]) -> Vec<Clip> {
    let mut clips = clips.to_vec();
    for &(start, end) in ranges.iter().rev() {
        clips = clips
            .into_iter()
            .flat_map(|clip| cut_clip(clip, start, end))
            .collect();
    }
    clips
}

fn cut_clip(mut clip: Clip, start: f64, end: f64) -> Vec<Clip> {
    if clip.end() <= start + EPSILON {
        return vec![clip];
    }
    if clip.start >= end - EPSILON {
        clip.start = (clip.start - (end - start)).max(0.0);
        return vec![clip];
    }
    let mut parts = Vec::new();
    if start - clip.start >= MIN_CLIP_DURATION {
        parts.push(clip.before(start));
    }
    if clip.end() - end >= MIN_CLIP_DURATION {
        let mut right = clip.after(end);
        right.start = start;
        if !parts.is_empty() {
            right.id = Uuid::new_v4();
        }
        parts.push(right);
    }
    parts
}

/// Remplace tous les sous-titres, sur leur piste, créée au besoin.
pub struct SetCaptions {
    clips: Vec<Clip>,
    /// Identifiant de la piste si elle n'existe pas encore.
    new_track: Uuid,
    before: Option<Vec<Clip>>,
}

impl SetCaptions {
    pub fn new(clips: Vec<Clip>) -> Self {
        Self {
            clips,
            new_track: Uuid::new_v4(),
            before: None,
        }
    }
}

impl EditCommand for SetCaptions {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        let existing = project
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Text && t.role == TrackRole::Captions)
            .map(|t| t.id);
        if let Some(id) = existing {
            let track = project.editable_track(id)?;
            self.before = Some(std::mem::replace(&mut track.clips, self.clips.clone()));
            return Ok(());
        }
        // Juste sous les autres textes.
        let index = project
            .tracks
            .iter()
            .rposition(|t| t.kind == TrackKind::Text)
            .map_or(0, |i| i + 1);
        let mut track = Track::new(TrackKind::Text, TrackRole::Captions, "Sous-titres");
        track.id = self.new_track;
        track.clips.clone_from(&self.clips);
        project.tracks.insert(index, track);
        self.before = None;
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        match self.before.take() {
            Some(clips) => {
                let track = project
                    .tracks
                    .iter_mut()
                    .find(|t| t.kind == TrackKind::Text && t.role == TrackRole::Captions)
                    .ok_or(Error::TrackNotFound(self.new_track))?;
                track.clips = clips;
            }
            None => project.tracks.retain(|t| t.id != self.new_track),
        }
        Ok(())
    }

    fn label(&self) -> String {
        "Sous-titrer".into()
    }
}

/// Plusieurs commandes annulées ensemble.
pub struct Batch {
    label: String,
    commands: Vec<Box<dyn EditCommand>>,
}

impl Batch {
    pub fn new(label: String, commands: Vec<Box<dyn EditCommand>>) -> Self {
        Self { label, commands }
    }
}

impl EditCommand for Batch {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        for index in 0..self.commands.len() {
            if let Err(error) = self.commands[index].apply(project) {
                for command in self.commands[..index].iter_mut().rev() {
                    command.undo(project)?;
                }
                return Err(error);
            }
        }
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        for command in self.commands.iter_mut().rev() {
            command.undo(project)?;
        }
        Ok(())
    }

    fn label(&self) -> String {
        self.label.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        tests::{clip, media, sample, still, text_clip},
        Fit, TransitionKind,
    };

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
    fn replace_media() {
        let mut p = sample();
        let from = p.media[0].id;
        let copy = media("propre.mp4", 20.0, true);
        let to = copy.id;
        p.media.push(copy);
        let after = check(p, ReplaceMedia::new(from, to));
        assert!(after.tracks[1].clips.iter().all(|c| c.media_id == Some(to)));
        assert_ne!(after.tracks[2].clips[0].media_id, Some(to));
    }

    #[test]
    fn replace_media_in_a_locked_track() {
        let mut p = sample();
        let from = p.media[0].id;
        p.tracks[1].locked = true;
        let error = check_refused(p, ReplaceMedia::new(from, Uuid::new_v4()));
        assert!(matches!(error, Error::TrackLocked(_)));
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
    fn set_framing() {
        let p = sample();
        let framing = Framing {
            fit: Fit::Blur,
            zoom_end: 1.5,
            ..Framing::default()
        };
        check(p.clone(), SetFraming::new(p.tracks[1].clips[0].id, framing));
        check_refused(p.clone(), SetFraming::new(p.tracks[2].clips[0].id, framing));
        let too_far = Framing {
            zoom: 50.0,
            ..framing
        };
        check_refused(p.clone(), SetFraming::new(p.tracks[1].clips[0].id, too_far));
    }

    #[test]
    fn set_transition_shrinks_with_its_clip() {
        let p = sample();
        let id = p.tracks[1].clips[1].id;
        let transition = Some(Transition {
            kind: TransitionKind::SlideLeft,
            duration: 1.0,
        });
        let after = check(p.clone(), SetTransition::new(id, transition));
        let after = check(after, TrimClip::new(id, 4.0, 10.0, 10.5));
        let kept = after.tracks[1].clips[1].transition.unwrap();
        assert_eq!(kept.duration, 0.5);
        let after = check(after, SetTransition::new(id, None));
        assert!(after.tracks[1].clips[1].transition.is_none());
        check_refused(
            p.clone(),
            SetTransition::new(p.tracks[0].clips[0].id, transition),
        );
    }

    #[test]
    fn set_speed() {
        let p = sample();
        let id = p.tracks[1].clips[0].id;
        let spans = |p: &Project| -> Vec<(f64, f64)> {
            let clips = &p.tracks[1].clips;
            clips.iter().map(|c| (c.start, c.end())).collect()
        };
        let after = check(p.clone(), SetSpeed::new(id, 2.0, true));
        assert_eq!(spans(&after), [(0.0, 2.0), (2.0, 6.0)]);
        let after = check(p.clone(), SetSpeed::new(id, 2.0, false));
        assert_eq!(spans(&after), [(0.0, 2.0), (4.0, 8.0)]);
        let after = check(p.clone(), SetSpeed::new(id, 0.5, true));
        assert_eq!(spans(&after), [(0.0, 8.0), (8.0, 12.0)]);
        // Sans décaler la suite, le ralenti la recouvrirait.
        check_refused(p.clone(), SetSpeed::new(id, 0.5, false));
        for speed in [0.0, 10.0, f64::NAN] {
            check_refused(p.clone(), SetSpeed::new(id, speed, true));
        }
        check_refused(p.clone(), SetSpeed::new(p.tracks[0].clips[0].id, 2.0, true));
    }

    #[test]
    fn still_stretches_on_both_sides() {
        let mut p = sample();
        let image = still(&mut p);
        p.tracks[1].clips = vec![clip(image, 5.0, 0.0, 4.0)];
        let id = p.tracks[1].clips[0].id;
        let after = check(p, TrimClip::new(id, 1.0, -4.0, 20.0));
        let c = &after.tracks[1].clips[0];
        assert_eq!((c.start, c.in_point, c.end()), (1.0, 0.0, 25.0));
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
    fn cut_ranges_closes_gaps_on_every_track_but_music() {
        let p = sample();
        let after = check(p, CutRanges::new(vec![(5.0, 5.5), (1.5, 2.5)]));
        let spans = |i: usize| -> Vec<(f64, f64)> {
            let clips = &after.tracks[i].clips;
            clips.iter().map(|c| (c.start, c.end())).collect()
        };
        assert_eq!(spans(0), [(1.0, 1.5), (1.5, 2.0)]);
        assert_eq!(spans(1), [(0.0, 1.5), (1.5, 3.0), (3.0, 4.0), (4.0, 6.5)]);
        assert_eq!(spans(2), [(0.5, 1.5), (1.5, 4.0), (4.0, 5.0)]);
        // La musique finissait avec le montage : écourtée, pas hachée.
        assert_eq!(spans(3), [(0.0, 6.5)]);
        // Le morceau de droite reprend la source après le passage coupé.
        assert_eq!(after.tracks[1].clips[1].in_point, 4.5);
        assert_eq!(after.tracks[0].clips[1].in_point, 0.0);
    }

    #[test]
    fn cut_ranges_drops_whole_clips_and_keeps_long_music() {
        let mut p = sample();
        p.tracks[3].clips[0].out_point = 30.0;
        let after = check(p, CutRanges::new(vec![(0.0, 4.0)]));
        assert_eq!(after.tracks[1].clips.len(), 1);
        assert_eq!(after.tracks[1].clips[0].start, 0.0);
        assert!(after.tracks[0].clips.is_empty());
        assert_eq!(after.tracks[3].clips[0].end(), 30.0);
    }

    #[test]
    fn cut_ranges_refuses_bad_input_and_locked_tracks() {
        for bad in [
            vec![],
            vec![(2.0, 1.0)],
            vec![(f64::NAN, 1.0)],
            vec![(-1.0, 1.0)],
            vec![(20.0, 21.0)],
        ] {
            check_refused(sample(), CutRanges::new(bad));
        }
        let mut p = sample();
        p.tracks[2].locked = true;
        check_refused(p, CutRanges::new(vec![(1.0, 2.0)]));
    }

    #[test]
    fn set_captions_creates_then_replaces_its_track() {
        let p = sample();
        let first = vec![text_clip("Un", 0.0, 1.0), text_clip("Deux", 1.0, 1.0)];
        let after = check(p, SetCaptions::new(first));
        assert_eq!(after.tracks.len(), 5);
        assert_eq!(after.tracks[1].role, TrackRole::Captions);
        let after = check(after, SetCaptions::new(vec![text_clip("Trois", 0.0, 1.0)]));
        assert_eq!((after.tracks.len(), after.tracks[1].clips.len()), (5, 1));
        let mut locked = after;
        locked.tracks[1].locked = true;
        check_refused(locked, SetCaptions::new(vec![]));
    }

    #[test]
    fn batch_is_one_step_and_all_or_nothing() {
        let p = sample();
        let (video, music) = (p.tracks[1].clips[0].id, p.tracks[3].clips[0].id);
        let commands = |db: f64| -> Vec<Box<dyn EditCommand>> {
            vec![
                Box::new(RemoveClip::new(video, true)),
                Box::new(SetAudio::new(music, db, 0.0, 0.0)),
            ]
        };
        check(p.clone(), Batch::new("Groupe".into(), commands(-6.0)));
        check_refused(p.clone(), Batch::new("Groupe".into(), commands(99.0)));
        let mut broken = commands(-6.0);
        broken.push(Box::new(RemoveClip::new(video, false)));
        check_refused(p, Batch::new("Groupe".into(), broken));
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
