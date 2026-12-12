//! Remplacer un passage de la timeline, et les repères qui nomment ses scènes.

use super::*;
use crate::model::Marker;

/// Fondu d'une musique arrêtée avant sa fin, en secondes.
const MUSIC_FADE: f64 = 1.5;

/// Pistes et repères après une modification.
type Outcome = (Vec<(Uuid, Vec<Clip>)>, Vec<Marker>);

/// Remplace ce que montre une piste entre deux instants. Si le nouveau clip n'a pas la durée
/// du passage, la suite de toutes les pistes se décale d'autant. La musique ne se décale pas,
/// mais peut être raccourcie pour finir avec le montage : voir [`shorten_music`].
pub struct ReplaceRange {
    track_id: Uuid,
    start: f64,
    end: f64,
    clip: Clip,
    trim_music: Option<bool>,

    /// Gardé pour que `redo` retrouve les mêmes identifiants.
    result: Option<Outcome>,
    saved: Saved,
    markers: Vec<Marker>,
}

impl ReplaceRange {
    pub fn new(
        track_id: Uuid,
        (start, end): (f64, f64),
        clip: Clip,
        trim_music: Option<bool>,
    ) -> Self {
        Self {
            track_id,
            start,
            end,
            clip,
            trim_music,
            result: None,
            saved: Saved::default(),
            markers: Vec::new(),
        }
    }

    fn compute(&self, project: &Project) -> Outcome {
        let shift = self.clip.duration() - (self.end - self.start);
        let moves = shift.abs() > EPSILON;

        let mut tracks: Vec<(Uuid, Vec<Clip>)> = project
            .tracks
            .iter()
            .filter(|t| {
                let follows = moves && t.role != TrackRole::Music;
                t.id == self.track_id || (follows && t.end() > self.start + EPSILON)
            })
            .map(|t| {
                let clips = if t.id == self.track_id {
                    self.fill(&t.clips, shift)
                } else if shift > 0.0 {
                    open_gap(&t.clips, self.end, shift)
                } else {
                    cut_clips(&t.clips, &[(self.end + shift, self.end)])
                };

                (t.id, clips)
            })
            .collect();

        tracks.extend(shorten_music(project, &tracks, self.trim_music));

        let mut markers = project.markers.clone();
        for marker in &mut markers {
            marker.time = if marker.time >= self.end - EPSILON {
                (marker.time + shift).max(0.0)
            } else {
                // Un repère de la partie perdue recule avec elle.
                marker.time.min((self.end + shift).max(self.start))
            };
        }

        (tracks, markers)
    }

    /// Vide le passage sur la piste, y pose le clip et décale la suite.
    fn fill(&self, clips: &[Clip], shift: f64) -> Vec<Clip> {
        let mut result = Vec::new();

        for clip in clips {
            if clip.end() <= self.start + EPSILON {
                result.push(clip.clone());
                continue;
            }

            if clip.start >= self.end - EPSILON {
                let mut later = clip.clone();
                later.start += shift;
                result.push(later);
                continue;
            }

            let before = self.start - clip.start >= MIN_CLIP_DURATION;
            if before {
                result.push(clip.before(self.start));
            }

            if clip.end() - self.end >= MIN_CLIP_DURATION {
                let mut right = clip.after(self.end);
                right.start += shift;
                if before {
                    right.id = Uuid::new_v4();
                }

                result.push(right);
            }
        }

        result.push(self.clip.clone());
        result
    }
}

impl EditCommand for ReplaceRange {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        let result = match self.result.take() {
            Some(result) => result,
            None => self.compute(project),
        };

        let ids: Vec<Uuid> = result.0.iter().map(|(id, _)| *id).collect();
        self.saved.edit(project, &ids, |p| {
            for (id, clips) in &result.0 {
                p.track_mut(*id)?.clips.clone_from(clips);
            }

            Ok(())
        })?;

        self.markers = std::mem::replace(&mut project.markers, result.1.clone());
        self.result = Some(result);

        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        project.markers = std::mem::take(&mut self.markers);
        self.saved.restore(project)
    }

    fn label(&self) -> String {
        "Remplacer un passage".into()
    }
}

/// Musiques à raccourcir pour finir avec le montage, dont les pistes `edited` ont changé.
///
/// Sans consigne (`wanted`), seulement si le montage raccourcit et que la musique finissait
/// avec lui : une musique qui dépassait déjà était voulue ainsi.
pub(super) fn shorten_music(
    project: &Project,
    edited: &[(Uuid, Vec<Clip>)],
    wanted: Option<bool>,
) -> Vec<(Uuid, Vec<Clip>)> {
    let last = |clips: &[Clip]| clips.iter().map(Clip::end).fold(0.0, f64::max);
    let picture = || project.tracks.iter().filter(|t| t.role != TrackRole::Music);

    let old_end = picture().map(Track::end).fold(0.0, f64::max);
    let new_end = picture()
        .map(|t| {
            let clips = edited.iter().find(|(id, _)| *id == t.id);
            clips.map_or_else(|| t.end(), |(_, clips)| last(clips))
        })
        .fold(0.0, f64::max);

    let chosen = |track: &&Track| match wanted {
        Some(wanted) => wanted,
        None => !track.locked && new_end < old_end - EPSILON && track.end() <= old_end + 0.05,
    };

    project
        .tracks
        .iter()
        .filter(|t| t.role == TrackRole::Music && t.end() > new_end + EPSILON)
        .filter(chosen)
        .map(|t| (t.id, end_at(&t.clips, new_end)))
        .collect()
}

/// Arrête des clips à `time`, le dernier en fondu.
fn end_at(clips: &[Clip], time: f64) -> Vec<Clip> {
    clips
        .iter()
        .filter(|clip| time - clip.start >= MIN_CLIP_DURATION)
        .map(|clip| {
            if clip.end() <= time + EPSILON {
                return clip.clone();
            }

            let mut clip = Clip {
                fade_out: clip.fade_out.max(MUSIC_FADE),
                ..clip.before(time)
            };
            clip.fit_fades();
            clip
        })
        .collect()
}

/// Écarte la suite d'une piste pour faire de la place à `at`. Un texte à cheval reste
/// entier, un son ou une vidéo se coupe là.
fn open_gap(clips: &[Clip], at: f64, length: f64) -> Vec<Clip> {
    let mut result = Vec::new();

    for clip in clips {
        let mut clip = clip.clone();

        if clip.start >= at - EPSILON {
            clip.start += length;
        } else if clip.text.is_none() && clip.end() - at >= MIN_CLIP_DURATION {
            let mut right = clip.after(at);
            right.start += length;

            if at - clip.start >= MIN_CLIP_DURATION {
                right.id = Uuid::new_v4();
                result.push(clip.before(at));
            }

            clip = right;
        }

        result.push(clip);
    }

    result
}

/// Change les repères : la nouvelle liste remplace l'ancienne.
pub struct SetMarkers {
    markers: Vec<Marker>,
    label: &'static str,
}

impl SetMarkers {
    pub fn new(mut markers: Vec<Marker>, label: &'static str) -> Self {
        markers.sort_by(|a, b| a.time.total_cmp(&b.time));
        Self { markers, label }
    }
}

impl EditCommand for SetMarkers {
    fn apply(&mut self, project: &mut Project) -> Result<()> {
        std::mem::swap(&mut project.markers, &mut self.markers);
        Ok(())
    }

    fn undo(&mut self, project: &mut Project) -> Result<()> {
        std::mem::swap(&mut project.markers, &mut self.markers);
        Ok(())
    }

    fn label(&self) -> String {
        self.label.into()
    }
}
