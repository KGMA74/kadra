//! Whooshs de la finition : une piste « SFX » refaite d'après les coupes du montage.

use super::*;
use crate::{
    command::{AddClip, AddTrack, Batch, EditCommand, ProjectSettings, RemoveClip},
    intent::EditIntent,
    model::{
        finish::{whoosh_times, SFX_TRACK, WHOOSH_DB, WHOOSH_FADE, WHOOSH_LEAD},
        Clip, Generator, MediaItem, Track, TrackKind,
    },
    synth::{Effect, Sound},
};

impl Engine {
    fn validate_legacy(project: &Project, legacy: &[Uuid]) -> Result<()> {
        let track = sfx_track(project);
        for (index, id) in legacy.iter().enumerate() {
            if legacy[..index].contains(id) {
                return Err(Error::invalid("identifiant de whoosh répété"));
            }
            let (owner, clip) = project.clip(*id)?;
            if Some(owner.id) != track.map(|t| t.id)
                || clip.generated_by.is_some()
                || !clip
                    .media_id
                    .is_some_and(|id| project.media.iter().any(|m| m.id == id && is_whoosh(m)))
            {
                return Err(Error::invalid("ancien whoosh SFX attendu"));
            }
        }

        Ok(())
    }

    /// Refait la piste « SFX » : un whoosh à chaque transition et à chaque entrée de scène,
    /// ou plus rien si la finition n'en veut pas. Retourne le nombre de whooshs posés.
    pub async fn sync_whooshes(self: &Arc<Self>, origin: Origin) -> Result<usize> {
        self.sync_with_legacy(origin, &[], None).await
    }

    /// Seuls les identifiants explicitement choisis autorisent la reprise.
    pub async fn sync_with_legacy(
        self: &Arc<Self>,
        origin: Origin,
        legacy: &[Uuid],
        settings: Option<EditIntent>,
    ) -> Result<usize> {
        let (dir, mut project) = self.snapshot();
        let previous = ProjectSettings::of(&project);
        let mut actions: Vec<Box<dyn EditCommand>> = Vec::new();
        if let Some(intent @ EditIntent::SetProject { .. }) = settings {
            // Simuler sur la copie puis grouper réglage et synchronisation pour l’annulation.
            let (mut command, _) = intent.into_command(&project)?;
            command.apply(&mut project)?;
            project.validate()?;
            actions.push(command);
        } else if settings.is_some() {
            return Err(Error::invalid("réglage du projet attendu"));
        }
        Self::validate_legacy(&project, legacy)?;
        let wanted = project.finish.as_ref().is_some_and(|f| f.whoosh);
        let times = if wanted {
            whoosh_times(&project)
        } else {
            Vec::new()
        };

        let track = sfx_track(&project);
        // Seuls les whooshs de la finition sont refaits : un bruitage posé à la main sur la
        // même piste reste.
        let generated = |clip: &Clip| {
            clip.generated_by == Some(Generator::FinishWhoosh) || legacy.contains(&clip.id)
        };
        let old: Vec<Uuid> = track
            .map(|t| {
                let clips = t.clips.iter().filter(|c| generated(c));
                clips.map(|c| c.id).collect()
            })
            .unwrap_or_default();
        for id in old {
            actions.push(Box::new(RemoveClip::new(id, false)));
        }
        let mut placed = 0;

        if !times.is_empty() {
            let media = match project.media.iter().find(|m| is_whoosh(m)) {
                Some(media) => media.clone(),
                None => {
                    self.add_sound(Sound::Effect {
                        effect: Effect::Whoosh,
                    })
                    .await?
                }
            };

            let track_id = match track {
                Some(track) => track.id,
                None => {
                    let track = Track::new(TrackKind::Audio, Default::default(), SFX_TRACK);
                    let id = track.id;
                    actions.push(Box::new(AddTrack::new(track, project.tracks.len())));
                    id
                }
            };

            // Les bruitages gardés occupent leur place : pas de whoosh par-dessus.
            let kept: Vec<(f64, f64)> = track
                .map(|t| {
                    let clips = t.clips.iter().filter(|c| !generated(c));
                    clips.map(|c| (c.start, c.end())).collect()
                })
                .unwrap_or_default();

            for time in &times {
                // Le whoosh culmine sur la coupe ; au tout début, il est rogné.
                let start = (time - WHOOSH_LEAD).max(0.0);
                let skipped = start - (time - WHOOSH_LEAD);
                let end = start + media.duration - skipped;
                if kept.iter().any(|(a, b)| *a < end && *b > start) {
                    continue;
                }

                let mut clip = Clip::of_media(media.id, start, skipped, media.duration);
                clip.volume_db = WHOOSH_DB;
                // Rogné, il démarre au milieu du son : un fondu évite le clic.
                if skipped > 0.0 {
                    clip.fade_in = WHOOSH_FADE;
                }

                clip.generated_by = Some(Generator::FinishWhoosh);
                placed += 1;
                actions.push(Box::new(AddClip::new(track_id, clip)));
            }
        }

        if actions.is_empty() {
            return Ok(0);
        }
        self.change(|editor| {
            // Une retouche pendant la synthèse rend le calcul caduc.
            if editor.dir != dir
                || sfx_track(&editor.project) != track
                || ProjectSettings::of(&editor.project) != previous
                || whoosh_times(&editor.project) != whoosh_times(&project)
            {
                return Err(Error::invalid("montage modifié pendant la synchronisation"));
            }
            let batch = Batch::new("Whooshs de la finition".into(), actions);
            editor
                .history
                .execute(&mut editor.project, Box::new(batch), origin)
        })?;
        Ok(placed)
    }
}

fn sfx_track(project: &Project) -> Option<&Track> {
    project
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Audio && t.name == SFX_TRACK)
}

/// Le whoosh déjà fabriqué pour ce projet, s'il y en a un.
fn is_whoosh(media: &MediaItem) -> bool {
    let name = Sound::Effect {
        effect: Effect::Whoosh,
    }
    .name();
    media
        .path
        .file_stem()
        .is_some_and(|stem| stem.to_string_lossy().starts_with(&name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        tests::{clip, media},
        Finish, SceneRecipe,
    };
    use serde_json::json;

    async fn whoosh_project() -> (tempfile::TempDir, Arc<Engine>, Project) {
        let dir = tempfile::tempdir().unwrap();
        // Découverte réussie, puis binaires absents lors de la revue.
        let tools = tempfile::tempdir().unwrap();
        for name in ["ffmpeg", "ffprobe"] {
            std::fs::write(
                tools
                    .path()
                    .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
                [],
            )
            .unwrap();
        }
        let ffmpeg = Ffmpeg::discover(&[tools.path().to_owned()]).unwrap();
        drop(tools);
        let mut p = Project::new("Test");
        assert!(serde_json::to_value(&p).unwrap()["finish"].is_null());
        p.finish = Some(Finish::default());
        let mut scene = media("titre.mp4", 2.0, true);
        scene.scene = Some(
            serde_json::from_value::<SceneRecipe>(json!({"name":"Titre","scene":{}})).unwrap(),
        );
        let name = Sound::Effect {
            effect: Effect::Whoosh,
        }
        .name();
        p.tracks[1].clips = vec![
            clip(scene.id, 0.0, 0.0, 2.0),
            clip(scene.id, 10.0, 0.0, 2.0),
        ];
        p.media = vec![scene, media(&format!("{name}.wav"), 1.0, false)];
        storage::save(dir.path(), &p).unwrap();
        let engine = Engine::new(ffmpeg, &[], dir.path()).unwrap();
        assert_eq!(engine.sync_whooshes(Origin::Mcp).await.unwrap(), 2);
        (dir, engine, p)
    }

    fn cut_three_silences(engine: &Engine) {
        let ranges = json!([{"start":2,"end":3}, {"start":4,"end":5}, {"start":6,"end":7}]);
        let cut = json!({"type": "cut_ranges", "ranges": ranges});
        engine.edit_batch(vec![cut], None, Origin::Mcp).unwrap();
    }

    #[tokio::test]
    async fn repeated_sync_trims_the_first_whoosh_at_zero() {
        let (_dir, engine, _) = whoosh_project().await;
        let clips = || sfx_track(&engine.state().project).unwrap().clips.clone();
        assert_eq!(clips().len(), 2);
        assert_eq!(engine.sync_whooshes(Origin::Mcp).await.unwrap(), 2);
        assert_eq!(clips().len(), 2);
        assert_eq!(clips()[0].in_point, WHOOSH_LEAD);
        assert_eq!(clips()[0].fade_in, WHOOSH_FADE);
    }

    #[tokio::test]
    async fn save_and_reopen_preserves_generated_whooshes() {
        let (dir, engine, p) = whoosh_project().await;
        let clips = || sfx_track(&engine.state().project).unwrap().clips.clone();
        engine.save().await.unwrap();
        let saved = storage::load(dir.path()).unwrap();
        assert_eq!(saved.finish, p.finish);
        assert_eq!(sfx_track(&saved).unwrap().clips, clips());
    }

    #[tokio::test]
    async fn bench_and_review_report_unverified_audio_checks() {
        let (dir, engine, _) = whoosh_project().await;
        engine.set_styles_file(dir.path().join("styles.json"));
        let bench = || engine.bench(&engine.review_limits()).unwrap();
        assert!(bench().is_empty());
        storage::save(&dir.path().join("bench/test"), &engine.state().project).unwrap();
        let scores = bench();
        assert_eq!(scores.len(), 1);
        assert!(scores[0].unverified.contains(&"mix"));
        let report = engine.review_edit().await.unwrap();
        assert!(report.unverified.contains(&"loudness"));
        assert!(report.unverified.contains(&"mix"));
    }

    #[tokio::test]
    async fn cuts_and_ripple_replacement_keep_whooshes_generated() {
        let (_dir, engine, p) = whoosh_project().await;
        cut_three_silences(&engine);
        let clips = || sfx_track(&engine.state().project).unwrap().clips.clone();
        assert_eq!(clips()[1].start, 6.5);
        assert!(clips().iter().all(|c| c.generated_by.is_some()));
        let replace = json!({
            "type": "replace_range",
            "fit": "ripple",
            "start": 0,
            "end": 1,
            "media_id": p.media[0].id,
        });
        engine.edit_batch(vec![replace], None, Origin::Mcp).unwrap();
        assert_eq!(clips()[1].start, 7.5);
        assert!(clips()[1].generated_by.is_some());
        engine.undo().unwrap();
    }

    #[tokio::test]
    async fn targeted_edits_detach_whooshes_and_undo_restores_them() {
        let (_dir, engine, _) = whoosh_project().await;
        cut_three_silences(&engine);
        let clips = || sfx_track(&engine.state().project).unwrap().clips.clone();
        let batch = |actions| engine.edit_batch(actions, None, Origin::Mcp).unwrap();
        let id = clips()[1].id;
        for action in [
            json!({"type":"move_clip","clip_id":id,"start":8}),
            json!({"type":"trim_clip","clip_id":id,"out_point":0.8}),
            json!({"type":"set_audio","clip_id":id,"volume_db":-16}),
            json!({"type":"set_keyframes","clip_id":id,"property":"volume","keyframes":[]}),
        ] {
            batch(vec![action]);
            assert!(clips()[1].generated_by.is_none());
            engine.undo().unwrap();
            assert!(clips()[1].generated_by.is_some());
        }
        batch(vec![json!({"type":"split_clip","clip_id":id,"at":7.0})]);
        assert!(clips()[1..].iter().all(|c| c.generated_by.is_none()));
        engine.undo().unwrap();
        assert!(clips()[1].generated_by.is_some());
    }

    #[tokio::test]
    async fn manual_copy_requires_explicit_reclaim_and_survives_disabling_finish() {
        let (_dir, engine, p) = whoosh_project().await;
        let origin = Origin::Mcp;
        cut_three_silences(&engine);
        let clips = || sfx_track(&engine.state().project).unwrap().clips.clone();
        let batch = |actions| engine.edit_batch(actions, None, Origin::Mcp).unwrap();
        let id = clips()[1].id;
        // Une copie à la place de l’original est acoustiquement identique.
        batch(vec![
            json!({"type":"duplicate_clip","clip_id":id,"start":13}),
            json!({"type":"remove_clip","clip_id":id}),
            json!({"type":"move_clip","clip_id":"$0","start":6.5}),
        ]);
        let manual = clips()[1].clone();
        assert!(manual.generated_by.is_none());
        assert_eq!(engine.sync_whooshes(origin).await.unwrap(), 1);
        assert_eq!(clips()[1], manual);
        assert_eq!(
            engine
                .sync_with_legacy(origin, &[manual.id], None)
                .await
                .unwrap(),
            2
        );
        engine.undo().unwrap();
        assert_eq!(clips()[1], manual);
        let off = serde_json::from_value(json!({"type":"set_project","finish":false})).unwrap();
        engine
            .sync_with_legacy(origin, &[], Some(off))
            .await
            .unwrap();
        assert_eq!(clips(), [manual]);
        engine.undo().unwrap();
        assert_eq!(engine.state().project.finish, p.finish);
        assert_eq!(clips().len(), 2);
    }
}
