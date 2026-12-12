//! Pattern Command : toute modification du projet passe par un [`EditCommand`]
//! exécuté par l'[`History`].

use serde::Serialize;
use uuid::Uuid;

mod project;
mod range;
mod tracks;

pub use project::{ImportMedia, ProjectSettings, RemoveMedia, SetProject, SetPublish, SetScript};
pub use range::{ReplaceRange, SetMarkers};
pub use tracks::{AddTrack, MoveTrack, RemoveTrack, SetTrack, TrackSettings};

use crate::{
    model::{
        Clip, Framing, Marker, MediaItem, Project, TextStyle, Track, TrackKind, TrackRole,
        Transition, EPSILON, MAX_TRACKS, MIN_CLIP_DURATION, SPEED_RANGE,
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

mod motion;

pub use motion::{SetEffects, SetKeyframes, SetTransform};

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
            clip.shift_keys(this.start - clip.start);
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
        let tracks = project.tracks_using(this.from);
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
    /// Change la source d'un seul clip, qui garde sa place et ses réglages.
    SwapMedia { clip_id: Uuid, media_id: Uuid, in_point: f64, out_point: f64 },
    "Remplacer un média",
    |this, saved, project| {
        let track_id = project.clip(this.clip_id)?.0.id;
        saved.edit(project, &[track_id], |p| {
            let clip = clip_in(p, track_id, this.clip_id)?;
            clip.media_id = Some(this.media_id);
            clip.in_point = this.in_point;
            clip.out_point = this.out_point;
            clip.fit_fades();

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
            clip.stretch_keys(clip.speed / this.speed);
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

/// Retire des passages de la timeline, sur toutes les pistes, et resserre la suite.
/// La musique n'est pas hachée : elle est seulement écourtée si elle s'arrêtait
/// avec le montage.
pub struct CutRanges {
    ranges: Vec<(f64, f64)>,

    /// Pistes après la coupe, gardées pour que `redo` retrouve les mêmes identifiants.
    result: Option<Vec<(Uuid, Vec<Clip>)>>,
    saved: Saved,

    /// Repères d'avant la coupe.
    markers: Vec<Marker>,
}

impl CutRanges {
    pub fn new(ranges: Vec<(f64, f64)>) -> Self {
        Self {
            ranges,
            result: None,
            saved: Saved::default(),
            markers: Vec::new(),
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
        self.markers = project.markers.clone();

        // Les repères suivent la coupe.
        for (start, end) in merge_ranges(&self.ranges)?.into_iter().rev() {
            for marker in &mut project.markers {
                if marker.time > start {
                    marker.time = (marker.time - (end - start)).max(start);
                }
            }
        }

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        project.markers = std::mem::take(&mut self.markers);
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

    if clip.text.is_some() {
        return cut_text(clip, start, end).into_iter().collect();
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

/// Un texte n'est pas haché : il dure moins longtemps, et un sous-titre perd les mots qui
/// étaient dits dans le passage.
fn cut_text(mut clip: Clip, start: f64, end: f64) -> Option<Clip> {
    let from = (start - clip.start).max(0.0);
    let to = (end - clip.start).min(clip.duration());
    let duration = clip.duration() - (to - from);

    if duration < MIN_CLIP_DURATION {
        return None;
    }

    if let Some(text) = &mut clip.text {
        if text.word_times.len() == text.words().len() {
            let times = text.word_times.clone();
            let said = |i: usize| times[i] < from - 0.02 || times[i] >= to - 0.02;
            if !text.keep_words(said) {
                return None;
            }

            for time in &mut text.word_times {
                if *time >= to - 0.02 {
                    *time = (*time - (to - from)).max(0.0);
                }
            }
        }
    }

    clip.cut_keys(from, to);
    clip.start = clip.start.min(start);
    clip.out_point = clip.in_point + duration;
    clip.fit_fades();

    Some(clip)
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
mod tests;
