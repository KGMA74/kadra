//! Outils, ressources et prompts exposés à Claude.
//!
//! Les descriptions, lues par Claude, sont en anglais ; les lignes du journal, lues par
//! l'utilisateur, en français.

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use base64::{prelude::BASE64_STANDARD, Engine as _};
use kadra_core::{
    command::Origin,
    engine::ShortSpec,
    intent::{EditIntent, TextPatch},
    jobs::{Job, JobKind, JobStatus},
    model::{MediaItem, Track, TrackKind},
    render::{ExportOptions, Preset, Quality},
    speech::{silences_in, CaptionLimits},
    Engine, Error, Result,
};

use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{
        CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
        ListResourcesResult, PaginatedRequestParams, PromptMessage, ReadResourceRequestParams,
        ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
        Role, ServerCapabilities, ServerConfig,
    },
    prompt, prompt_handler, prompt_router,
    service::RequestContext,
    tool, tool_handler, tool_router, ErrorData, RoleServer, ServerHandler,
};

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    args::*,
    compact::{self, scene_made, View},
    prompts,
    skills::{self, proposals},
};

mod projects;
mod speech;

const MAX_FRAMES: usize = 8;

#[derive(Clone)]
pub struct KadraServer {
    engine: Arc<Engine>,
}

#[derive(Serialize)]
struct Done {
    label: String,
}

impl KadraServer {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self { engine }
    }

    /// Tous les outils, rangés par domaine dans `tools/`.
    fn tools() -> ToolRouter<Self> {
        Self::main_tools() + Self::project_tools() + Self::speech_tools()
    }

    /// Exécute un outil et l'inscrit au journal.
    async fn run<T: Serialize>(
        &self,
        tool: &str,
        summary: impl Into<String>,
        edit: bool,
        work: impl Future<Output = Result<T>>,
    ) -> CallToolResult {
        let mut clips = Vec::new();
        let outcome = work.await.and_then(|value| {
            let value = serde_json::to_value(&value)?;
            if edit {
                clips = touched_clips(&value);
            }
            Ok(value.to_string())
        });

        let content = outcome.map(|text| vec![ContentBlock::text(text)]);
        self.report_touching(tool, summary.into(), edit, content, clips)
    }

    fn report(
        &self,
        tool: &str,
        summary: String,
        edit: bool,
        outcome: Result<Vec<ContentBlock>>,
    ) -> CallToolResult {
        self.report_touching(tool, summary, edit, outcome, Vec::new())
    }

    /// `clips` : ce que l'appel a créé ou modifié, mis en évidence dans l'interface.
    fn report_touching(
        &self,
        tool: &str,
        summary: String,
        edit: bool,
        outcome: Result<Vec<ContentBlock>>,
        clips: Vec<Uuid>,
    ) -> CallToolResult {
        match outcome {
            Ok(content) => {
                self.engine.log(tool, summary, true, edit, clips);
                CallToolResult::success(content)
            }

            Err(error) => {
                let message = error.to_string();
                let line = if summary.is_empty() {
                    message.clone()
                } else {
                    format!("{summary} : {message}")
                };

                self.engine.log(tool, line, false, false, Vec::new());
                CallToolResult::error(vec![ContentBlock::text(message)])
            }
        }
    }

    /// Les arguments d'un outil d'édition sont ceux de l'intention du même nom.
    async fn edit(&self, tool: &str, summary: String, args: impl Serialize) -> CallToolResult {
        let work = async {
            let mut value = serde_json::to_value(args)?;
            if let Some(object) = value.as_object_mut() {
                object.insert("type".into(), tool.into());
            }

            self.engine.edit(EditIntent::from_json(value)?, Origin::Mcp)
        };

        self.run(tool, summary, true, work).await
    }

    fn project(&self, view: &View) -> Result<Value> {
        let state = self.engine.state();
        for id in &view.tracks {
            state.project.track(*id)?;
        }

        let mut value = json!({
            "review_settings": prompts::settings(&state.project, self.engine.review_limits()),
            "revision": state.revision,
            "duration": state.duration,
            "folder": state.dir,
            "project": compact::project(&state.project, view),
        });

        let overridden = skills::overridden(self.engine.data_dir().as_deref());
        if !overridden.is_empty() {
            value["skills_overridden"] = json!(overridden);
        }

        let warnings = self.warnings();
        if !warnings.is_empty() {
            value["warnings"] = json!(warnings);
        }

        Ok(value)
    }

    /// Ce que l'export laisserait de côté sans rien dire.
    fn warnings(&self) -> Vec<String> {
        self.engine
            .state()
            .project
            .muted_tracks()
            .into_iter()
            .map(left_out)
            .collect()
    }

    /// Une tâche de rendu, avec ce qui manquera à la vidéo.
    fn render_job(&self, job: &Job) -> Value {
        let mut value = json!(job);
        let warnings = self.warnings();
        if !warnings.is_empty() {
            value["warnings"] = json!(warnings);
        }

        value
    }

    /// Nom lisible d'un clip, pour le journal.
    fn clip_name(&self, id: Uuid) -> String {
        let project = self.engine.state().project;
        let Ok((_, clip)) = project.clip(id) else {
            return "clip inconnu".into();
        };

        match (&clip.text, clip.media_id.map(|id| project.media(id))) {
            (Some(text), _) => format!("« {} »", text.content.replace('\n', " ")),
            (None, Some(Ok(media))) => media.file_name(),
            _ => "clip".into(),
        }
    }

    fn media_name(&self, id: Uuid) -> String {
        let project = self.engine.state().project;
        project
            .media(id)
            .map_or_else(|_| "média inconnu".into(), MediaItem::file_name)
    }

    fn track_name(&self, id: Uuid) -> String {
        let project = self.engine.state().project;
        project
            .track(id)
            .map_or_else(|_| "piste inconnue".into(), |t| t.name.clone())
    }

    async fn silences(&self, args: SilenceArgs) -> Result<Value> {
        let threshold = args.threshold_db.unwrap_or(-35.0);
        let min_duration = args.min_duration.unwrap_or(0.4);

        match (args.media_id, args.clip_id) {
            (Some(media_id), None) => {
                let silences = self
                    .engine
                    .detect_silences(media_id, threshold, min_duration)
                    .await?;

                Ok(json!({ "time": "media", "silences": silences }))
            }

            (None, Some(clip_id)) => {
                let project = self.engine.state().project;
                let clip = project.clip(clip_id)?.1.clone();
                let media_id = clip
                    .media_id
                    .ok_or_else(|| Error::invalid("un clip de texte n'a pas de son"))?;

                let silences = self
                    .engine
                    .detect_silences(media_id, threshold, min_duration)
                    .await?;

                let silences = silences_in(&clip, &silences);
                Ok(json!({ "time": "timeline", "silences": silences }))
            }

            _ => Err(Error::invalid("précise media_id ou clip_id, l'un des deux")),
        }
    }

    async fn frames(&self, times: &[f64]) -> Result<Vec<ContentBlock>> {
        if times.is_empty() || times.len() > MAX_FRAMES {
            return Err(Error::invalid(format!(
                "demande de 1 à {MAX_FRAMES} images à la fois"
            )));
        }

        let mut content = Vec::new();
        for time in times {
            let png = self.engine.frame_png(*time).await?;
            if times.len() > 1 {
                content.push(ContentBlock::text(format!("{time:.2} s")));
            }

            content.push(ContentBlock::image(
                BASE64_STANDARD.encode(png),
                "image/png",
            ));
        }

        Ok(content)
    }
}

#[tool_router(router = main_tools)]
impl KadraServer {
    // --- Lecture ----------------------------------------------------------

    #[tool(
        description = "The project: tracks, clips, media, markers, duration, and warnings such \
                       as a muted track that the export would leave out. On a long edit, start \
                       with fields \"summary\" (no clips), then ask for the tracks or the part \
                       you need; \"captions_text\" gives only the texts and their times. To stay short, a clip leaves out every field that has its \
                       default value: media_id null, volume_db 0, fade_in 0, fade_out 0, speed \
                       1, framing cover (zoom 1, centered), transform neutral (x 0, y 0, scale \
                       1, rotation 0, opacity 1), no keyframes, neutral effects, no transition, \
                       text null. A text leaves out what its track's text_style already says, \
                       then the defaults of add_text. Times are rounded to the millisecond. \
                       The fps of the project is its own: 30 unless create_project, set_project \
                       or the user chose another. Importing a media never changes it; the fps \
                       of each media is that of its file.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_project(&self, Parameters(args): Parameters<ProjectArgs>) -> CallToolResult {
        let view = View {
            summary: matches!(args.fields, Some(FieldsArg::Summary)),
            captions_text: matches!(args.fields, Some(FieldsArg::CaptionsText)),
            tracks: args.tracks,
            from: args.from.unwrap_or(0.0),
            to: args.to.unwrap_or(f64::INFINITY),
        };

        self.run("get_project", "", false, async { self.project(&view) })
            .await
    }

    #[tool(
        description = "The markers of the timeline, which name its scenes. Each one gives the \
                       start and end of its scene (explicit end or next marker), ready for \
                       replace_range, get_frames or add_captions. revision is that of the \
                       project: edits sent at the same time as this call may not be in it yet, \
                       so wait for the answer of add_marker before reading the list.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_markers(&self) -> CallToolResult {
        let work = async {
            let state = self.engine.state();
            let markers = &state.project.markers;
            let scenes: Vec<Value> = markers
                .iter()
                .enumerate()
                .map(|(i, marker)| {
                    let next = markers.get(i + 1).map_or(state.duration, |m| m.time);
                    let mut value = json!({
                                            "marker_id": marker.id,
                                            "name": marker.name,
                                            "start": marker.time,
                                            "end": marker.end.unwrap_or(next.max(marker.time)),
                    });
                    if let Some(reason) = &marker.reason {
                        value["reason"] = json!(reason);
                    }
                    if !marker.accepts.is_empty() {
                        value["accepts"] = json!(marker.accepts);
                    }
                    value
                })
                .collect();

            Ok(json!({ "revision": state.revision, "markers": scenes }))
        };

        self.run("list_markers", "", false, work).await
    }

    #[tool(
        description = "Videos, sounds and images found in the project folder, imported or not.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_files(&self) -> CallToolResult {
        self.run("list_files", "", false, self.engine.list_files())
            .await
    }

    #[tool(
        description = "Imported media, with duration, dimensions and whether they have sound.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_media(&self) -> CallToolResult {
        let work = async {
            let mut media = json!(self.engine.state().project.media);
            for item in media.as_array_mut().into_iter().flatten() {
                compact::lighten(item);
            }

            Ok(media)
        };
        self.run("list_media", "", false, work).await
    }

    #[tool(
        description = "Inspect a file of the project folder without importing it.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn probe_media(&self, Parameters(args): Parameters<PathArgs>) -> CallToolResult {
        let work = self.engine.probe(Path::new(&args.path));
        self.run("probe_media", &args.path, false, work).await
    }

    #[tool(
        description = "Contact sheet of an imported video: images spread over an interval, each \
                       stamped with its time in the source file. Use it to choose in and out \
                       points.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn preview_media(
        &self,
        Parameters(args): Parameters<PreviewMediaArgs>,
    ) -> CallToolResult {
        let count = args.count.unwrap_or(12);
        let sheet = self
            .engine
            .media_sheet(args.media_id, args.start, args.end, count)
            .await
            .map(|jpg| {
                let data = BASE64_STANDARD.encode(jpg);
                vec![ContentBlock::image(data, "image/jpeg")]
            });
        let name = self.media_name(args.media_id);
        self.report("preview_media", name, false, sheet)
    }

    #[tool(
        description = "PNG image of the timeline at a given time, text included.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_frame(&self, Parameters(args): Parameters<FrameArgs>) -> CallToolResult {
        let image = self.frames(&[args.time]).await;
        self.report("get_frame", format!("à {:.2} s", args.time), false, image)
    }

    #[tool(
        description = "Several PNG images of the timeline (1 to 8), text included. Use it to \
                       check an edit.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_frames(&self, Parameters(args): Parameters<FramesArgs>) -> CallToolResult {
        let images = self.frames(&args.times).await;
        let summary = format!("{} images", args.times.len());
        self.report("get_frames", summary, false, images)
    }

    // --- Analyse ----------------------------------------------------------

    #[tool(
        description = "Detect the silences of a media (file time) or of a clip (timeline time).",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn detect_silences(&self, Parameters(args): Parameters<SilenceArgs>) -> CallToolResult {
        let name = match (args.media_id, args.clip_id) {
            (Some(id), _) => self.media_name(id),
            (None, Some(id)) => self.clip_name(id),
            _ => String::new(),
        };

        self.run("detect_silences", name, false, self.silences(args))
            .await
    }

    #[tool(
        description = "Measure the perceived loudness of a media: integrated LUFS, range and \
                       peak. A short aims for about -14 LUFS.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn loudness(&self, Parameters(args): Parameters<MediaArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = self.engine.loudness(args.media_id);
        self.run("loudness", name, false, work).await
    }

    #[tool(
        description = "Levels of the voice, the music and the sound effects over time, as the \
                       export mixes them (the music already lowered under the voice), so you \
                       can judge the balance without hearing it: one value every `step` seconds, \
                       -60 for silence, no list when there is no such sound. while_speaking.margin_db is \
                       how far the voice is above the music: 12 dB or more is comfortable. \
                       masked lists the passages below voice_margin_db: lower \
                       the music there with set_audio, or use set_track duck_db.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn analyze_mix(&self, Parameters(args): Parameters<AnalyzeMixArgs>) -> CallToolResult {
        let work = async {
            let report = self.engine.analyze_mix().await?;

            Ok(if args.summary_only {
                report.without_levels()
            } else {
                report.coarser(args.step.unwrap_or(2.0))
            })
        };

        self.run("analyze_mix", "", false, work).await
    }

    #[tool(
        description = "Check the edit before offering to export: scene animations, fonts, \
                       colors, text size, safe zones, contrast, overlapping texts, pace (static \
                       shots, slow hook, dead air), loudness, music over the voice and clicks. \
                       Returns checked and unverified controls. Missing checks never \
                       imply success. \
                       Score starts at 100, minus 12 per error and 4 per warning, up to three \
                       occurrences per code, floor 0. Verify suspected clipping or occlusion \
                       in frames. Lists errors and warnings, one line each with the \
                       time range, the clip or scene, and the fix. Fix every error; fix each \
                       warning or say why it is intentional. Never offer to export while there \
                       are errors. Takes a few seconds: it renders some frames and measures the \
                       sound.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn review_edit(&self) -> CallToolResult {
        let work = async { Ok(compact::review(&self.engine.review_edit().await?)) };

        self.run("review_edit", "", false, work).await
    }

    #[tool(
        description = "Propose a change to a Kadra skill after the user rejected or corrected \
                       something a rule allowed. Writes nothing in the skills: the proposal \
                       waits in the app, where the user measures it on their reference projects \
                       and accepts or refuses it. Standard rules cannot be changed; a change the \
                       user already refused is rejected with their reason.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn propose_skill_change(
        &self,
        Parameters(args): Parameters<ProposeSkillChangeArgs>,
    ) -> CallToolResult {
        let summary = format!("skill {}", args.skill);
        let work = async {
            let dir = self
                .engine
                .data_dir()
                .ok_or_else(|| Error::invalid("Kadra n'a pas de dossier de données"))?;
            let draft = proposals::Draft {
                skill: args.skill,
                rule: args.rule,
                change: args.change,
                reason: args.reason,
                evidence: args.evidence,
                limit: args.limit,
            };

            let proposal = proposals::propose(&dir, draft).map_err(Error::invalid)?;
            Ok(json!({
                "proposal": proposal.id,
                "status": "waiting for the user in Kadra (Skills)",
            }))
        };

        self.run("propose_skill_change", summary, false, work).await
    }

    // --- Édition ----------------------------------------------------------

    #[tool(
        description = "Import a video, sound or image: a path relative to the project folder, or \
                       the absolute path of any file on the user's computer, which is copied \
                       into the project. The user may have to accept in the app, and always has \
                       to for a file outside the project folder; do not ask again if they \
                       refuse. To import several files, give them all in paths: the user is \
                       asked only once, and each one gets its media or its error.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn import_media(&self, Parameters(args): Parameters<ImportArgs>) -> CallToolResult {
        let summary = match &args.path {
            Some(path) => path.clone(),
            None => format!("{} fichiers", args.paths.len()),
        };

        let work = async {
            if args.path.is_some() != args.paths.is_empty() {
                return Err(Error::invalid("donne path ou paths, pas les deux"));
            }

            if let Some(path) = args.path {
                return Ok(json!(self.engine.request_import(Path::new(&path)).await?));
            }

            let files: Vec<PathBuf> = args.paths.iter().map(PathBuf::from).collect();
            let done = self.engine.request_imports(&files).await?;
            let done: Vec<Value> = done
                .into_iter()
                .map(|(path, result)| match result {
                    Ok(media) => json!({ "path": path, "media": media }),
                    Err(error) => json!({ "path": path, "error": error.to_string() }),
                })
                .collect();

            Ok(json!(done))
        };

        self.run("import_media", summary, true, work).await
    }

    #[tool(
        description = "Apply several edits at once: all or nothing, a single undo step. Only \
                       the final state has to be valid, so clips may overlap in between. \
                       clip_ids has one entry per action, in the same order: the clip it created \
                       or changed, or null. Two actions on the same clip therefore give the same \
                       identifier twice. track_ids lists the tracks created. If something is \
                       wrong, the error starts with the index of the action and nothing is \
                       changed.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn edit_batch(&self, Parameters(args): Parameters<BatchArgs>) -> CallToolResult {
        let summary = args
            .label
            .clone()
            .unwrap_or_else(|| format!("{} modifications", args.actions.len()));

        let work = async {
            let actions = args.actions.into_iter().map(Value::Object).collect();
            self.engine.edit_batch(actions, args.label, Origin::Mcp)
        };

        self.run("edit_batch", summary, true, work).await
    }

    #[tool(
        description = "Remove passages from the whole timeline and close the gaps: every track \
                       stays in sync. Music is not cut inside, it only fades out earlier if it \
                       ended with the edit. The best way to cut silences, \
                       hesitations or bad takes.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn cut_ranges(&self, Parameters(args): Parameters<CutRangesArgs>) -> CallToolResult {
        let removed: f64 = args.ranges.iter().map(|r| r.end - r.start).sum();
        let summary = format!("{} passage(s), {removed:.1} s", args.ranges.len());
        self.edit("cut_ranges", summary, args).await
    }

    #[tool(
        description = "Place a media on the timeline. Returns the clip identifier.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_clip(&self, Parameters(args): Parameters<AddClipArgs>) -> CallToolResult {
        let summary = self.media_name(args.media_id);
        self.edit("add_clip", summary, args).await
    }

    #[tool(
        description = "Change the source of one clip. It keeps its place, framing, volume, \
                       effects and, when the new media is long enough, its duration.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn replace_media(
        &self,
        Parameters(args): Parameters<ReplaceMediaArgs>,
    ) -> CallToolResult {
        let summary = format!(
            "{} → {}",
            self.clip_name(args.clip_id),
            self.media_name(args.media_id)
        );
        self.edit("replace_media", summary, args).await
    }

    #[tool(
        description = "Replace what the video track shows between two times, for example one \
                       scene, without rebuilding the edit. The clips there are cut at the \
                       bounds. Returns the new clip, and in touched what changed around it: \
                       clips removed, cut (added is the second half of a split clip), the \
                       number of clips only moved, and the sound effects kept under the new \
                       picture: check that they still match it. When the duration changes \
                       (ripple), call add_captions with start and end to redo the captions of \
                       that part only.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn replace_range(
        &self,
        Parameters(args): Parameters<ReplaceRangeArgs>,
    ) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let summary = format!("{:.2} à {:.2} s → {name}", args.start, args.end);
        self.edit("replace_range", summary, args).await
    }

    #[tool(
        description = "Name a moment of the timeline, usually the start of a scene. Markers are \
                       shown to the user and follow cut_ranges and replace_range. Returns \
                       marker_id.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_marker(&self, Parameters(args): Parameters<AddMarkerArgs>) -> CallToolResult {
        let summary = format!(
            "{} à {:.2} s",
            args.name.as_deref().unwrap_or("repère"),
            args.time
        );
        self.edit("add_marker", summary, args).await
    }

    #[tool(
        description = "Move or rename a marker. Missing values do not change.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn update_marker(
        &self,
        Parameters(args): Parameters<UpdateMarkerArgs>,
    ) -> CallToolResult {
        let summary = args.name.clone().unwrap_or_default();
        self.edit("update_marker", summary, args).await
    }

    #[tool(
        description = "Remove a marker. Clips do not change.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn remove_marker(&self, Parameters(args): Parameters<MarkerArgs>) -> CallToolResult {
        self.edit("remove_marker", String::new(), args).await
    }

    #[tool(
        description = "Remove a clip from the timeline.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn remove_clip(&self, Parameters(args): Parameters<RemoveClipArgs>) -> CallToolResult {
        let suffix = if args.ripple { " en resserrant" } else { "" };
        let summary = format!("{}{suffix}", self.clip_name(args.clip_id));
        self.edit("remove_clip", summary, args).await
    }

    #[tool(
        description = "Move a clip in time, or to another track of the same kind.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn move_clip(&self, Parameters(args): Parameters<MoveClipArgs>) -> CallToolResult {
        let summary = format!("{} à {:.2} s", self.clip_name(args.clip_id), args.start);
        self.edit("move_clip", summary, args).await
    }

    #[tool(
        description = "Change the bounds of a clip.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn trim_clip(&self, Parameters(args): Parameters<TrimClipArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("trim_clip", summary, args).await
    }

    #[tool(
        description = "Split a clip in two. The left part keeps its identifier; the one of the \
                       right part is returned.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn split_clip(&self, Parameters(args): Parameters<SplitClipArgs>) -> CallToolResult {
        let summary = format!("{} à {:.2} s", self.clip_name(args.clip_id), args.at);
        self.edit("split_clip", summary, args).await
    }

    #[tool(
        description = "Add a text (title, subtitle). Returns the clip identifier.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_text(&self, Parameters(args): Parameters<AddTextArgs>) -> CallToolResult {
        let content = args.content.replace('\n', " ");
        let summary = format!("« {content} » à {:.2} s", args.start);
        self.edit("add_text", summary, args).await
    }

    #[tool(
        description = "Change a text. Missing values do not change. A caption whose words change \
                       stays in time with the voice; to correct what was misheard in many \
                       captions, prefer fix_transcript. For timing, use move_clip and trim_clip.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn update_text(&self, Parameters(args): Parameters<UpdateTextArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("update_text", summary, args).await
    }

    #[tool(
        description = "Set the volume and fades of a clip.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_audio(&self, Parameters(args): Parameters<SetAudioArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_audio", summary, args).await
    }

    #[tool(
        description = "Frame a video or an image in the vertical canvas: fit, zoom (fixed or \
                       moving) and aim. Missing values do not change. Check with get_frame.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_framing(&self, Parameters(args): Parameters<SetFramingArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_framing", summary, args).await
    }

    #[tool(
        description = "Place a video, image or text clip in the picture: position, size, \
                       rotation, opacity. Missing values do not change. For a movement, use \
                       set_keyframes.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_transform(
        &self,
        Parameters(args): Parameters<SetTransformArgs>,
    ) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_transform", summary, args).await
    }

    #[tool(
        description = "Animate one property of a clip over time with keyframes: x, y, scale, \
                       rotation, opacity or volume. Keep movements short (0.3 to 0.8 s).",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_keyframes(
        &self,
        Parameters(args): Parameters<SetKeyframesArgs>,
    ) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_keyframes", summary, args).await
    }

    #[tool(
        description = "Grade a video or image clip: brightness, contrast, colours, warmth, \
                       blur. Missing values do not change. Keep it subtle.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_effects(&self, Parameters(args): Parameters<SetEffectsArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_effects", summary, args).await
    }

    #[tool(
        description = "Set how a video or image clip comes in over the previous one, which \
                       stays visible underneath during the transition. Use sparingly: most \
                       cuts need none.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_transition(
        &self,
        Parameters(args): Parameters<SetTransitionArgs>,
    ) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_transition", summary, args).await
    }

    #[tool(
        description = "Set the speed of a clip. Its duration on the timeline becomes \
                       (out_point - in_point) / speed.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_speed(&self, Parameters(args): Parameters<SetSpeedArgs>) -> CallToolResult {
        let summary = format!("{} ×{}", self.clip_name(args.clip_id), args.speed);
        self.edit("set_speed", summary, args).await
    }

    #[tool(
        description = "Copy a clip with all its settings. Returns the identifier of the copy.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn duplicate_clip(
        &self,
        Parameters(args): Parameters<DuplicateClipArgs>,
    ) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("duplicate_clip", summary, args).await
    }

    #[tool(
        description = "Take a media out of the project. Its file stays in the project folder, \
                       unless delete_file is true: it then goes to the trash of the computer, \
                       if the user accepts. Undoing brings the media back, not its file. Not \
                       available in edit_batch.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn remove_media(&self, Parameters(args): Parameters<RemoveMediaArgs>) -> CallToolResult {
        let summary = self.media_name(args.media_id);
        if args.delete_file {
            let work = self.engine.request_delete(args.media_id, args.remove_clips);
            return self.run("remove_media", summary, true, work).await;
        }

        self.edit("remove_media", summary, args).await
    }

    #[tool(
        description = "Mute, hide, lock or rename a track, change its role, or set how much a \
                       music track gets quieter while someone speaks (duck_db).",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_track(&self, Parameters(args): Parameters<SetTrackArgs>) -> CallToolResult {
        let summary = self.track_name(args.track_id);
        self.edit("set_track", summary, args).await
    }

    #[tool(
        description = "Add a track, for example one for sound effects or a second video track for \
                       pictures shown over the main one. Returns its identifier in `track_id`.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_track(&self, Parameters(args): Parameters<AddTrackArgs>) -> CallToolResult {
        let summary = args.name.clone().unwrap_or_default();
        self.edit("add_track", summary, args).await
    }

    #[tool(
        description = "Remove a track and its clips.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn remove_track(&self, Parameters(args): Parameters<TrackArgs>) -> CallToolResult {
        let summary = self.track_name(args.track_id);
        self.edit("remove_track", summary, args).await
    }

    #[tool(
        description = "Change the order of the tracks.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn move_track(&self, Parameters(args): Parameters<MoveTrackArgs>) -> CallToolResult {
        let summary = self.track_name(args.track_id);
        self.edit("move_track", summary, args).await
    }

    #[tool(
        description = "Create an original, royalty-free sound on this computer and add it to the \
                       project's media: a sound effect, or a background music in a style. \
                       Returns the media item; place it with add_clip (effects on their own \
                       audio track, music on the music track, usually around -18 dB under a \
                       voice). Nothing is downloaded.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn generate_sound(
        &self,
        Parameters(args): Parameters<GenerateSoundArgs>,
    ) -> CallToolResult {
        let summary = match (&args.effect, &args.music) {
            (Some(effect), _) => format!("bruitage {}", serde_json::json!(effect)),
            (_, Some(music)) => format!("musique {}", serde_json::json!(music)),
            _ => "son".into(),
        };

        let work = async {
            let sound = match (args.effect, args.music) {
                (Some(effect), None) => json!({ "type": "effect", "effect": effect }),
                (None, Some(style)) => {
                    let length = self.engine.state().duration;
                    let duration = args.duration.unwrap_or(length).clamp(5.0, 300.0);
                    let seed = args.seed.unwrap_or_else(|| Uuid::new_v4().as_u64_pair().0);
                    json!({ "type": "music", "style": style, "duration": duration, "seed": seed })
                }
                _ => return Err(Error::invalid("give either effect or music")),
            };

            self.engine.add_sound(serde_json::from_value(sound)?).await
        };

        self.run("generate_sound", summary, true, work).await
    }

    #[tool(
        description = "What create_scene can draw: elements (text, card, phone, chip, button, \
                       counter, chart bars, pictures…), 3D shapes to assemble or compute \
                       yourself (box, sphere, sweep along a path, extruded SVG, raw mesh…), \
                       their settings, animations, themes, saved themes, and presets: \
                       ready-made title_reveal, lower_third, stat_counter, list_build, \
                       quote_card, compare and cta_end, sized and timed by the skills. \
                       Read it once before composing a scene.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_primitives(&self) -> CallToolResult {
        let work = async {
            let mut catalogue = kadra_core::scene::catalogue();
            let themes = self.engine.scene_themes()?;
            let names: Vec<String> = themes.into_iter().map(|theme| theme.name).collect();
            catalogue["saved_themes"] = json!(names);
            Ok(catalogue)
        };

        self.run("list_primitives", "", false, work).await
    }

    #[tool(
        description = "Draw an animated scene as a video clip at the project's size and frame \
                       rate: titles, bank cards, phone screens, lists, buttons, rolling numbers, \
                       charts, pictures of the project, and any 3D object with light and shadows: \
                       ready-made shapes, a logo from its SVG, or a mesh you compute. Never \
                       give up on a shape: describe it. Read list_primitives first and check \
                       the look with preview_scene. Example: {\"layout\": \"stack\", \"y\": 0.2, \"children\": \
                       [{\"type\": \"text\", \"text\": \"Why?\", \"anim\": \"pop\"}, {\"type\": \
                       \"chip\", \"text\": \"No fees\", \"ok\": true, \"at\": {\"word\": \"fees\", \
                       \"offset\": -0.1}}]}. Transparent by default: it lies over the edit. With \
                       start, it is placed there on a « Scènes » track and can follow the words \
                       of the voice; without, place the returned media with add_clip. Keep text \
                       large, and above the captions: the video is seen on a phone. To change a \
                       scene already there, use update_scene.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_scene(&self, Parameters(args): Parameters<CreateSceneArgs>) -> CallToolResult {
        let summary = match args.scene.start {
            Some(start) => format!("{} (à {start:.2} s)", args.name),
            None => args.name.clone(),
        };
        let work = async {
            let order = args.scene.into();
            let made = self.engine.create_scene(&args.name, order, Origin::Mcp);
            Ok(scene_made(&made.await?))
        };

        self.run("create_scene", summary, true, work).await
    }

    #[tool(
        description = "The description of a scene made with create_scene, from its clip: name, \
                       scene and theme. Read it before update_scene.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_scene(&self, Parameters(args): Parameters<GetSceneArgs>) -> CallToolResult {
        let work = async {
            let mut recipe = json!(self.engine.scene_recipe(args.clip_id)?);
            if let Some(fields) = recipe.as_object_mut() {
                fields.remove("form");
            }

            Ok(recipe)
        };

        self.run("get_scene", self.clip_name(args.clip_id), false, work)
            .await
    }

    #[tool(
        description = "Redraw a scene already on the timeline, for example to fix a word or a \
                       colour. Give the whole scene, changed from get_scene. Its clip keeps its \
                       place, size, effects and transition; the old video leaves the project and \
                       undo brings it back.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn update_scene(&self, Parameters(args): Parameters<UpdateSceneArgs>) -> CallToolResult {
        let (clip_id, name) = (args.clip_id, self.clip_name(args.clip_id));
        let work = async {
            let made = self.engine.update_scene(clip_id, args.into(), Origin::Mcp);
            Ok(scene_made(&made.await?))
        };

        self.run("update_scene", name, true, work).await
    }

    #[tool(
        description = "Pictures of a scene side by side, without adding anything to the project: \
                       same scene, theme and start as create_scene. Cheap: use it to adjust the \
                       layout before create_scene.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn preview_scene(
        &self,
        Parameters(args): Parameters<PreviewSceneArgs>,
    ) -> CallToolResult {
        let order = args.scene.into();
        let sheet = self.engine.preview_scene(&order, args.times).await;
        let content = sheet.map(|(png, times)| {
            let times: Vec<String> = times.iter().map(|t| format!("{t:.2} s")).collect();
            vec![
                ContentBlock::text(times.join(", ")),
                ContentBlock::image(BASE64_STANDARD.encode(png), "image/png"),
            ]
        });

        self.report("preview_scene", String::new(), false, content)
    }
    #[tool(
        description = "Cut moments out of a long video and make each one a new vertical short: \
                       a project of its own, in the shorts folder of this project, holding only \
                       its excerpt, framed 9:16 on the video track. The open project is not \
                       changed. Pick the moments from get_transcript (see the long_to_shorts \
                       prompt); the user opens them from Kadra's « Shorts » button.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn make_shorts(&self, Parameters(args): Parameters<MakeShortsArgs>) -> CallToolResult {
        let names: Vec<&str> = args.shorts.iter().map(|s| s.name.as_str()).collect();
        let summary = names.join(", ");

        let work = async {
            let specs: Vec<ShortSpec> =
                serde_json::from_value(serde_json::to_value(&args.shorts)?)?;
            self.engine.make_shorts(args.media_id, &specs).await
        };

        self.run("make_shorts", summary, false, work).await
    }

    #[tool(
        description = "Write the script the user reads on Kadra's teleprompter while recording \
                       their voice (Record button). Replaces the previous script; the project \
                       shows it in get_project.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_script(&self, Parameters(args): Parameters<SetScriptArgs>) -> CallToolResult {
        let words = args.script.split_whitespace().count();
        self.edit("set_script", format!("{words} mots"), args).await
    }

    #[tool(
        description = "Set destination, title, description and hashtags for publication on \
                       the web or social platforms. Kadra shows them next to the exported video, \
                       with copy buttons and checks; the user uploads it themselves. Fields left \
                       out keep their value. Write them in the language of the video.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_publish(&self, Parameters(args): Parameters<SetPublishArgs>) -> CallToolResult {
        let summary = args.title.clone().unwrap_or_default();
        self.edit("set_publish", summary, args).await
    }

    #[tool(
        description = "Change the name, frame rate (fps), canvas size or finish of the project. \
                       Missing values do not change. The finish (off for new projects) gives the \
                       render a pro look: slow push-in on long shots, punch-in on chosen words, \
                       grain, vignette, and whooshes on an SFX track. Only reclaim known legacy \
                       whoosh IDs with reclaim_whooshes. Returns reclaimed_whooshes.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_project(&self, Parameters(args): Parameters<SetProjectArgs>) -> CallToolResult {
        if args.finish.is_none() && args.reclaim_whooshes.is_empty() {
            return self.edit("set_project", String::new(), args).await;
        }

        // La finition se règle, puis ses whooshs suivent les coupes du montage.
        let work = async {
            if args.finish.is_none() {
                return Err(Error::invalid("finish required for reclaim_whooshes"));
            }
            let intent = serde_json::from_value(serde_json::json!({
                "type": "set_project",
                "name": args.name, "fps": args.fps, "width": args.width,
                "height": args.height, "finish": args.finish,
            }))
            .map_err(|e| Error::invalid(e.to_string()))?;

            let whooshes = self
                .engine
                .sync_with_legacy(Origin::Mcp, &args.reclaim_whooshes, Some(intent))
                .await?;
            Ok(json!({
                "finish": self.engine.state().project.finish,
                "whooshes": whooshes,
                "reclaimed_whooshes": args.reclaim_whooshes,
            }))
        };

        self.run("set_project", "finition", false, work).await
    }

    #[tool(
        description = "Undo your last edit. Fails if the last edit was made by the user: only \
                       they can undo it.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn undo(&self) -> CallToolResult {
        let work = async { self.engine.undo_own().map(|label| Done { label }) };
        self.run("undo", "", true, work).await
    }

    #[tool(
        description = "Redo the last undone edit.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn redo(&self) -> CallToolResult {
        let work = async { self.engine.redo().map(|label| Done { label }) };
        self.run("redo", "", true, work).await
    }

    // --- Rendu ------------------------------------------------------------

    #[tool(
        description = "Render a quick 540p video, whole or between two times, to judge the pace \
                       and not only still images. Returns a job: once get_job says done, its \
                       output is the absolute path of the MP4 file. Replaced by the next one.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn render_preview(
        &self,
        Parameters(args): Parameters<RenderPreviewArgs>,
    ) -> CallToolResult {
        let quality = match (args.from, args.to) {
            (None, None) => Quality::Preview,
            (from, to) => {
                let end = to.unwrap_or_else(|| self.engine.state().duration);
                let millis = |time: f64| (time.max(0.0) * 1000.0).round() as u64;
                Quality::Excerpt {
                    start: millis(from.unwrap_or(0.0)),
                    end: millis(end),
                }
            }
        };

        let work = async {
            let job = self.engine.start_render(quality, None)?;
            Ok(self.render_job(&job))
        };
        self.run("render_preview", "", false, work).await
    }

    #[tool(
        description = "Export the final video to the project's exports folder. The user may \
                       have to accept in the app. Returns a job to follow with get_job. Read \
                       its warnings: they say when a track is muted and will be missing from \
                       the video.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn export(&self, Parameters(args): Parameters<ExportArgs>) -> CallToolResult {
        let (preset, label) = match args.preset {
            PresetArg::Shorts => (Preset::Shorts, "Shorts 1080×1920"),
            PresetArg::Youtube => (Preset::Youtube, "YouTube 1920×1080"),
            PresetArg::Project => (Preset::Project, "taille du projet"),
            PresetArg::Tiktok => (Preset::Tiktok, "TikTok 1080×1920"),
            PresetArg::Reels => (Preset::Reels, "Reels 1080×1920"),
        };

        let options = ExportOptions {
            normalize: args.normalize.unwrap_or(true),
            bitrate_mbps: args.bitrate_mbps,
            ..ExportOptions::new(preset)
        };

        let work = async {
            options.validate()?;
            self.engine
                .confirm("Exporter la vidéo ?".into(), label.into())
                .await?;

            let job = self
                .engine
                .start_render(Quality::Export(options), args.file_name.as_deref())?;
            Ok(self.render_job(&job))
        };

        self.run("export", label, false, work).await
    }

    #[tool(
        description = "Progress of a job: status, progress (0 to 1) and output file. Set \
                       wait_seconds instead of polling.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_job(&self, Parameters(args): Parameters<GetJobArgs>) -> CallToolResult {
        // Interrogé en boucle : seuls les échecs méritent le journal.
        match self.wait_job(args.job_id, args.wait_seconds).await {
            Ok(job) => CallToolResult::success(vec![ContentBlock::text(job.to_string())]),
            Err(error) => self.report("get_job", String::new(), false, Err(error)),
        }
    }

    #[tool(
        description = "Every job of this session: imports, proxies, previews and exports.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_jobs(&self) -> CallToolResult {
        let work = async { Ok(self.engine.jobs().list()) };
        self.run("list_jobs", "", false, work).await
    }

    #[tool(
        description = "Cancel a running preview, export or transcription.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn cancel_job(&self, Parameters(args): Parameters<JobArgs>) -> CallToolResult {
        let work = async {
            let job = self.engine.jobs().get(args.job_id)?;
            if matches!(job.kind, JobKind::Import | JobKind::Proxy) {
                return Err(Error::invalid("cette tâche ne s'annule pas"));
            }

            self.engine.jobs().cancel(job.id)
        };

        self.run("cancel_job", "", false, work).await
    }
}

impl KadraServer {
    async fn wait_job(&self, id: Uuid, seconds: Option<f64>) -> Result<Value> {
        // `clamp` laisse passer NaN, que `from_secs_f64` refuse.
        let seconds = seconds.filter(|s| s.is_finite()).unwrap_or(0.0);
        let deadline =
            tokio::time::Instant::now() + Duration::from_secs_f64(seconds.clamp(0.0, 25.0));
        loop {
            let job = self.engine.jobs().get(id)?;
            if job.status != JobStatus::Running || tokio::time::Instant::now() >= deadline {
                return Ok(json!(job));
            }

            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

fn user_prompt(text: &str) -> Vec<PromptMessage> {
    vec![PromptMessage::new_text(Role::User, text)]
}

#[prompt_router]
impl KadraServer {
    #[prompt(
        name = "make_short",
        description = "Turn raw footage into a finished vertical short."
    )]
    async fn make_short(&self) -> Vec<PromptMessage> {
        user_prompt(prompts::MAKE_SHORT)
    }

    #[prompt(
        name = "align_voice",
        description = "Align the voice with the scenes: each sentence starts with the scene it \
                       describes."
    )]
    async fn align_voice(&self) -> Vec<PromptMessage> {
        user_prompt(prompts::ALIGN_VOICE)
    }

    #[prompt(
        name = "long_to_shorts",
        description = "Find the best moments of a long video and make a short of each."
    )]
    async fn long_to_shorts(&self) -> Vec<PromptMessage> {
        user_prompt(prompts::LONG_TO_SHORTS)
    }

    #[prompt(
        name = "cut_silences",
        description = "Cut the silences and close the gaps."
    )]
    async fn cut_silences(&self) -> Vec<PromptMessage> {
        user_prompt(prompts::CUT_SILENCES)
    }
}

#[tool_handler(router = Self::tools())]
#[prompt_handler]
impl ServerHandler for KadraServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .build();

        ServerConfig::new(capabilities)
            .with_server_info(
                Implementation::new("kadra", env!("CARGO_PKG_VERSION")).with_title("Kadra"),
            )
            .with_instructions(prompts::instructions(
                &self.engine.state().project,
                self.engine.review_limits(),
            ))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourcesResult, ErrorData> {
        let project = Resource::new("kadra://project", "Project")
            .with_description("Timeline and media of the open project")
            .with_mime_type("application/json");

        let media = self.engine.state().project.media;
        let resources = std::iter::once(project)
            .chain(media.iter().map(|m| {
                Resource::new(format!("kadra://media/{}", m.id), m.file_name())
                    .with_mime_type("application/json")
            }))
            .chain(skills::entries().into_iter().map(|skill| {
                Resource::new(skill.uri, skill.name)
                    .with_description(skill.description)
                    .with_mime_type("text/markdown")
            }))
            .collect();

        Ok(ListResourcesResult::with_all_items(resources))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourceTemplatesResult, ErrorData> {
        let media = ResourceTemplate::new("kadra://media/{id}", "Media")
            .with_description("Details of an imported media")
            .with_mime_type("application/json");

        Ok(ListResourceTemplatesResult::with_all_items(vec![media]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ReadResourceResponse, ErrorData> {
        let unknown = || ErrorData::resource_not_found("unknown resource", None);
        if request.uri.starts_with(skills::SCHEME) {
            let text = skills::read(&request.uri, self.engine.data_dir().as_deref())
                .ok_or_else(unknown)?;
            let contents =
                ResourceContents::text(text, request.uri).with_mime_type("text/markdown");

            return Ok(ReadResourceResult::new(vec![contents]).into());
        }

        let value = match request.uri.strip_prefix("kadra://") {
            Some("project") => self
                .project(&View::default())
                .map_err(|error| ErrorData::internal_error(error.to_string(), None))?,
            Some(path) => {
                let id = path.strip_prefix("media/").ok_or_else(unknown)?;
                let id = Uuid::parse_str(id).map_err(|_| unknown())?;
                let project = self.engine.state().project;
                json!(project.media(id).map_err(|_| unknown())?)
            }

            None => return Err(unknown()),
        };

        let contents = ResourceContents::text(value.to_string(), request.uri)
            .with_mime_type("application/json");

        Ok(ReadResourceResult::new(vec![contents]).into())
    }
}

/// Clips nommés par la réponse d'une modification : `clip_id` et `clip_ids`.
fn touched_clips(value: &Value) -> Vec<Uuid> {
    let one = value.get("clip_id").into_iter();
    let many = value
        .get("clip_ids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();

    let mut clips: Vec<Uuid> = Vec::new();
    for id in one.chain(many).filter_map(|v| v.as_str()?.parse().ok()) {
        if !clips.contains(&id) {
            clips.push(id);
        }
    }
    clips
}

/// Ce qu'une piste muette ou masquée retire de l'export. Une piste vidéo muette garde
/// ses images ; une piste masquée garde son son.
fn left_out(track: &Track) -> String {
    let name = &track.name;
    match track.kind {
        TrackKind::Text => format!("la piste « {name} » est masquée : absente de l'export"),

        TrackKind::Video if track.hidden && track.muted => {
            format!("la piste « {name} » est masquée et muette : absente de l'export")
        }
        TrackKind::Video if track.hidden => format!(
            "les images de la piste « {name} » sont masquées : absentes de l'export, son son reste"
        ),
        TrackKind::Video => format!(
            "le son de la piste « {name} » est coupé : absent de l'export, ses images restent"
        ),

        _ => format!("la piste « {name} » est muette : absente de l'export"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kadra_core::model::TrackRole;

    fn track(kind: TrackKind, muted: bool, hidden: bool) -> Track {
        let mut track = Track::new(kind, TrackRole::Main, "Piste");
        track.muted = muted;
        track.hidden = hidden;
        track
    }

    #[test]
    fn left_out_says_what_the_export_loses() {
        let says = |kind, muted, hidden| left_out(&track(kind, muted, hidden));

        assert!(says(TrackKind::Video, true, false).contains("ses images restent"));
        assert!(says(TrackKind::Video, false, true).contains("son son reste"));
        assert!(says(TrackKind::Video, true, true).contains("masquée et muette"));
        assert!(says(TrackKind::Audio, true, false).contains("est muette"));
        assert!(says(TrackKind::Text, true, false).contains("est masquée"));
    }

    #[test]
    fn touched_clips_come_from_the_answer() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let batch = json!({ "clip_ids": [a, null, a, b], "revision": 3 });
        assert_eq!(touched_clips(&batch), [a, b]);
        assert_eq!(touched_clips(&json!({ "clip_id": b })), [b]);
        assert!(touched_clips(&json!({ "clip_id": null, "marker_id": a })).is_empty());
    }
}
