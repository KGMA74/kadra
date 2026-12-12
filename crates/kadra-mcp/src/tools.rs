//! Outils, ressources et prompts exposés à Claude.
//!
//! Les descriptions, lues par Claude, sont en anglais ; les lignes du journal, lues par
//! l'utilisateur, en français.

use std::{future::Future, path::Path, sync::Arc, time::Duration};

use base64::{prelude::BASE64_STANDARD, Engine as _};
use kadra_core::{
    command::Origin,
    engine::ShortSpec,
    intent::{EditIntent, TextPatch},
    jobs::{JobKind, JobStatus},
    model::MediaItem,
    render::{ExportOptions, Preset, Quality},
    speech::{silences_in, CaptionLimits},
    Engine, Error, Result,
};

use rmcp::{
    handler::server::wrapper::Parameters,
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

use crate::{args::*, prompts};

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

    /// Exécute un outil et l'inscrit au journal.
    async fn run<T: Serialize>(
        &self,
        tool: &str,
        summary: impl Into<String>,
        edit: bool,
        work: impl Future<Output = Result<T>>,
    ) -> CallToolResult {
        let outcome = work
            .await
            .and_then(|value| Ok(serde_json::to_string(&value)?));

        let content = outcome.map(|text| vec![ContentBlock::text(text)]);
        self.report(tool, summary.into(), edit, content)
    }

    fn report(
        &self,
        tool: &str,
        summary: String,
        edit: bool,
        outcome: Result<Vec<ContentBlock>>,
    ) -> CallToolResult {
        match outcome {
            Ok(content) => {
                self.engine.log(tool, summary, true, edit);
                CallToolResult::success(content)
            }

            Err(error) => {
                let message = error.to_string();
                let line = if summary.is_empty() {
                    message.clone()
                } else {
                    format!("{summary} : {message}")
                };

                self.engine.log(tool, line, false, false);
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

    fn project(&self) -> Value {
        let state = self.engine.state();
        json!({
            "revision": state.revision,
            "duration": state.duration,
            "project": crate::compact::project(&state.project),
        })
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

#[tool_router]
impl KadraServer {
    // --- Lecture ----------------------------------------------------------

    #[tool(
        description = "Full project: tracks, clips, media and duration. To stay short, a clip \
                       leaves out every field that has its default value: media_id null, \
                       volume_db 0, fade_in 0, fade_out 0, speed 1, framing cover (zoom 1, \
                       centered), transform neutral (x 0, y 0, scale 1, rotation 0, opacity 1), \
                       no keyframes, neutral effects, no transition, text null. Times are \
                       rounded to the millisecond.",
        annotations(read_only_hint = true)
    )]
    async fn get_project(&self) -> CallToolResult {
        self.run("get_project", "", false, async { Ok(self.project()) })
            .await
    }

    #[tool(
        description = "Videos, sounds and images found in the project folder, imported or not.",
        annotations(read_only_hint = true)
    )]
    async fn list_files(&self) -> CallToolResult {
        self.run("list_files", "", false, self.engine.list_files())
            .await
    }

    #[tool(
        description = "Imported media, with duration, dimensions and whether they have sound.",
        annotations(read_only_hint = true)
    )]
    async fn list_media(&self) -> CallToolResult {
        let work = async { Ok(self.engine.state().project.media) };
        self.run("list_media", "", false, work).await
    }

    #[tool(
        description = "Inspect a file of the project folder without importing it.",
        annotations(read_only_hint = true)
    )]
    async fn probe_media(&self, Parameters(args): Parameters<PathArgs>) -> CallToolResult {
        let work = self.engine.probe(Path::new(&args.path));
        self.run("probe_media", &args.path, false, work).await
    }

    #[tool(
        description = "Contact sheet of an imported video: images spread over an interval, each \
                       stamped with its time in the source file. Use it to choose in and out \
                       points.",
        annotations(read_only_hint = true)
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
        annotations(read_only_hint = true)
    )]
    async fn get_frame(&self, Parameters(args): Parameters<FrameArgs>) -> CallToolResult {
        let image = self.frames(&[args.time]).await;
        self.report("get_frame", format!("à {:.2} s", args.time), false, image)
    }

    #[tool(
        description = "Several PNG images of the timeline (1 to 8), text included. Use it to \
                       check an edit.",
        annotations(read_only_hint = true)
    )]
    async fn get_frames(&self, Parameters(args): Parameters<FramesArgs>) -> CallToolResult {
        let images = self.frames(&args.times).await;
        let summary = format!("{} images", args.times.len());
        self.report("get_frames", summary, false, images)
    }

    // --- Analyse ----------------------------------------------------------

    #[tool(
        description = "Detect the silences of a media (file time) or of a clip (timeline time).",
        annotations(read_only_hint = true)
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
        annotations(read_only_hint = true)
    )]
    async fn loudness(&self, Parameters(args): Parameters<MediaArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = self.engine.loudness(args.media_id);
        self.run("loudness", name, false, work).await
    }

    // --- Paroles ----------------------------------------------------------

    #[tool(
        description = "Clean the voice of a media, on this computer: remove background noise, \
                       make speech clearer and even out its level. The cleaned copy replaces \
                       the original in every clip (one undo step). Returns a job: wait for it \
                       with get_job, then read the project again. Not for music."
    )]
    async fn clean_voice(&self, Parameters(args): Parameters<MediaArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = async { self.engine.start_cleaning(args.media_id, Origin::Mcp) };
        self.run("clean_voice", name, true, work).await
    }

    #[tool(
        description = "Transcribe the speech of a media, word by word, on this computer. \
                       Returns a job: wait for it with get_job, then read get_transcript."
    )]
    async fn transcribe(&self, Parameters(args): Parameters<TranscribeArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = async {
            self.engine
                .start_transcription(args.media_id, args.language.as_deref())
        };

        self.run("transcribe", name, false, work).await
    }

    #[tool(
        description = "What is said, word by word with times. Transcribe the media first.",
        annotations(read_only_hint = true)
    )]
    async fn get_transcript(&self, Parameters(args): Parameters<TranscriptArgs>) -> CallToolResult {
        let work = async {
            match args.media_id {
                Some(id) => {
                    let transcript = self.engine.transcript(id)?;
                    Ok(json!({
                        "time": "media",
                        "language": transcript.language,
                        "words": transcript.words,
                    }))
                }

                None => Ok(json!({
                    "time": "timeline",
                    "words": self.engine.timeline_words(),
                })),
            }
        };

        self.run("get_transcript", "", false, work).await
    }

    #[tool(
        description = "Fillers (um, euh), repeated words and long pauses in the transcribed \
                       edit, in timeline time, ready for cut_ranges. Some repetitions are \
                       intended: read the context before cutting.",
        annotations(read_only_hint = true)
    )]
    async fn find_hesitations(&self) -> CallToolResult {
        let work = async { Ok(self.engine.find_hesitations()) };
        self.run("find_hesitations", "", false, work).await
    }

    #[tool(
        description = "Generate captions for the whole edit from the transcripts, on their own \
                       track. Replaces existing captions: call it again after cutting."
    )]
    async fn add_captions(&self, Parameters(args): Parameters<CaptionsArgs>) -> CallToolResult {
        let limits = CaptionLimits::default();
        let limits = CaptionLimits {
            max_words: args.max_words.unwrap_or(limits.max_words),
            max_chars: args.max_chars.unwrap_or(limits.max_chars),
        };

        let style = TextPatch {
            preset: args.preset.and_then(|p| name_of(&p)),
            animation: args.animation.and_then(|a| {
                let name = serde_json::to_value(a).ok()?;
                serde_json::from_value(name).ok()
            }),
            highlight_color: args.highlight_color,
            font: args.font,
            shadow: args.shadow,
            size: args.size,
            color: args.color,
            background: args.background,
            outline: args.outline,
            outline_color: args.outline_color,
            y: args.y,
            ..TextPatch::default()
        };

        let work = async {
            let captions = self.engine.add_captions(limits, style, Origin::Mcp)?;
            Ok(json!({ "captions": captions }))
        };

        self.run("add_captions", "", true, work).await
    }

    // --- Édition ----------------------------------------------------------

    #[tool(
        description = "Import a file of the project folder. The user may have to accept in \
                       the app; do not ask again if they refuse."
    )]
    async fn import_media(&self, Parameters(args): Parameters<PathArgs>) -> CallToolResult {
        let work = async {
            let path = Path::new(&args.path);
            // Un chemin refusé l'est avant de déranger l'utilisateur.
            self.engine.probe(path).await?;
            self.engine
                .confirm("Importer ce fichier ?".into(), args.path.clone())
                .await?;

            self.engine.import_media(path, Origin::Mcp).await
        };

        self.run("import_media", &args.path, true, work).await
    }

    #[tool(
        description = "Apply several edits at once: all or nothing, a single undo step. Only \
                       the final state has to be valid, so clips may overlap in between. \
                       Returns the clip created or changed by each action."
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
                       stays in sync, music is left whole. The best way to cut silences, \
                       hesitations or bad takes."
    )]
    async fn cut_ranges(&self, Parameters(args): Parameters<CutRangesArgs>) -> CallToolResult {
        let removed: f64 = args.ranges.iter().map(|r| r.end - r.start).sum();
        let summary = format!("{} passage(s), {removed:.1} s", args.ranges.len());
        self.edit("cut_ranges", summary, args).await
    }

    #[tool(description = "Place a media on the timeline. Returns the clip identifier.")]
    async fn add_clip(&self, Parameters(args): Parameters<AddClipArgs>) -> CallToolResult {
        let summary = self.media_name(args.media_id);
        self.edit("add_clip", summary, args).await
    }

    #[tool(description = "Remove a clip from the timeline.")]
    async fn remove_clip(&self, Parameters(args): Parameters<RemoveClipArgs>) -> CallToolResult {
        let suffix = if args.ripple { " en resserrant" } else { "" };
        let summary = format!("{}{suffix}", self.clip_name(args.clip_id));
        self.edit("remove_clip", summary, args).await
    }

    #[tool(description = "Move a clip in time, or to another track of the same kind.")]
    async fn move_clip(&self, Parameters(args): Parameters<MoveClipArgs>) -> CallToolResult {
        let summary = format!("{} à {:.2} s", self.clip_name(args.clip_id), args.start);
        self.edit("move_clip", summary, args).await
    }

    #[tool(description = "Change the bounds of a clip.")]
    async fn trim_clip(&self, Parameters(args): Parameters<TrimClipArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("trim_clip", summary, args).await
    }

    #[tool(
        description = "Split a clip in two. The left part keeps its identifier; the one of the \
                       right part is returned."
    )]
    async fn split_clip(&self, Parameters(args): Parameters<SplitClipArgs>) -> CallToolResult {
        let summary = format!("{} à {:.2} s", self.clip_name(args.clip_id), args.at);
        self.edit("split_clip", summary, args).await
    }

    #[tool(description = "Add a text (title, subtitle). Returns the clip identifier.")]
    async fn add_text(&self, Parameters(args): Parameters<AddTextArgs>) -> CallToolResult {
        let content = args.content.replace('\n', " ");
        let summary = format!("« {content} » à {:.2} s", args.start);
        self.edit("add_text", summary, args).await
    }

    #[tool(
        description = "Change a text. Missing values do not change. For timing, use move_clip \
                       and trim_clip."
    )]
    async fn update_text(&self, Parameters(args): Parameters<UpdateTextArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("update_text", summary, args).await
    }

    #[tool(description = "Set the volume and fades of a clip.")]
    async fn set_audio(&self, Parameters(args): Parameters<SetAudioArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_audio", summary, args).await
    }

    #[tool(
        description = "Frame a video or an image in the vertical canvas: fit, zoom (fixed or \
                       moving) and aim. Missing values do not change. Check with get_frame."
    )]
    async fn set_framing(&self, Parameters(args): Parameters<SetFramingArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_framing", summary, args).await
    }

    #[tool(
        description = "Place a video, image or text clip in the picture: position, size, \
                       rotation, opacity. Missing values do not change. For a movement, use \
                       set_keyframes."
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
                       rotation, opacity or volume. Keep movements short (0.3 to 0.8 s)."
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
                       blur. Missing values do not change. Keep it subtle."
    )]
    async fn set_effects(&self, Parameters(args): Parameters<SetEffectsArgs>) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("set_effects", summary, args).await
    }

    #[tool(
        description = "Set how a video or image clip comes in over the previous one, which \
                       stays visible underneath during the transition. Use sparingly: most \
                       cuts need none."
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
                       (out_point - in_point) / speed."
    )]
    async fn set_speed(&self, Parameters(args): Parameters<SetSpeedArgs>) -> CallToolResult {
        let summary = format!("{} ×{}", self.clip_name(args.clip_id), args.speed);
        self.edit("set_speed", summary, args).await
    }

    #[tool(description = "Copy a clip with all its settings. Returns the identifier of the copy.")]
    async fn duplicate_clip(
        &self,
        Parameters(args): Parameters<DuplicateClipArgs>,
    ) -> CallToolResult {
        let summary = self.clip_name(args.clip_id);
        self.edit("duplicate_clip", summary, args).await
    }

    #[tool(description = "Take a media out of the project. Its file stays in the project folder.")]
    async fn remove_media(&self, Parameters(args): Parameters<RemoveMediaArgs>) -> CallToolResult {
        let summary = self.media_name(args.media_id);
        self.edit("remove_media", summary, args).await
    }

    #[tool(description = "Mute, hide, lock or rename a track.")]
    async fn set_track(&self, Parameters(args): Parameters<SetTrackArgs>) -> CallToolResult {
        let summary = self.track_name(args.track_id);
        self.edit("set_track", summary, args).await
    }

    #[tool(
        description = "Add a track, for example one for sound effects or a second video track for \
                       pictures shown over the main one. Returns its identifier in `track_id`."
    )]
    async fn add_track(&self, Parameters(args): Parameters<AddTrackArgs>) -> CallToolResult {
        let summary = args.name.clone().unwrap_or_default();
        self.edit("add_track", summary, args).await
    }

    #[tool(description = "Remove a track and its clips.")]
    async fn remove_track(&self, Parameters(args): Parameters<TrackArgs>) -> CallToolResult {
        let summary = self.track_name(args.track_id);
        self.edit("remove_track", summary, args).await
    }

    #[tool(description = "Change the order of the tracks.")]
    async fn move_track(&self, Parameters(args): Parameters<MoveTrackArgs>) -> CallToolResult {
        let summary = self.track_name(args.track_id);
        self.edit("move_track", summary, args).await
    }

    #[tool(
        description = "Create an original, royalty-free sound on this computer and add it to the \
                       project's media: a sound effect, or a background music in a style. \
                       Returns the media item; place it with add_clip (effects on their own \
                       audio track, music on the music track, usually around -18 dB under a \
                       voice). Nothing is downloaded."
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
        description = "Draw an animated scene as a video clip at the project's size and frame \
                       rate, and add it to the media: titles, rolling numbers, bar charts, \
                       progress rings, timelines, lists, simple diagrams. Elements enter, move \
                       and leave on their own. Returns the media item: place it with add_clip \
                       (a full-screen scene goes on the video track), then check it with \
                       get_frame. Keep text large: the video is seen on a phone."
    )]
    async fn create_scene(&self, Parameters(args): Parameters<CreateSceneArgs>) -> CallToolResult {
        let summary = format!("{} ({} s)", args.name, args.scene.duration);
        let work = async {
            let scene = serde_json::from_value(serde_json::to_value(&args.scene)?)?;
            self.engine.create_scene(&args.name, scene).await
        };

        self.run("create_scene", summary, true, work).await
    }

    #[tool(
        description = "Cut moments out of a long video and make each one a new vertical short: \
                       a project of its own, in the shorts folder of this project, holding only \
                       its excerpt, framed 9:16 on the video track. The open project is not \
                       changed. Pick the moments from get_transcript (see the long_to_shorts \
                       prompt); the user opens them from Kadra's « Shorts » button."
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
                       shows it in get_project."
    )]
    async fn set_script(&self, Parameters(args): Parameters<SetScriptArgs>) -> CallToolResult {
        let words = args.script.split_whitespace().count();
        self.edit("set_script", format!("{words} mots"), args).await
    }

    #[tool(
        description = "Write the title, description and hashtags used to publish the video on \
                       YouTube Shorts and TikTok. Kadra shows them next to the exported video, \
                       with copy buttons and checks; the user uploads it themselves. Fields left \
                       out keep their value. Write them in the language of the video."
    )]
    async fn set_publish(&self, Parameters(args): Parameters<SetPublishArgs>) -> CallToolResult {
        let summary = args.title.clone().unwrap_or_default();
        self.edit("set_publish", summary, args).await
    }

    #[tool(description = "Change the name, frame rate or canvas size of the project.")]
    async fn set_project(&self, Parameters(args): Parameters<SetProjectArgs>) -> CallToolResult {
        self.edit("set_project", String::new(), args).await
    }

    #[tool(
        description = "Undo your last edit. Fails if the last edit was made by the user: only \
                       they can undo it."
    )]
    async fn undo(&self) -> CallToolResult {
        let work = async { self.engine.undo_own().map(|label| Done { label }) };
        self.run("undo", "", true, work).await
    }

    #[tool(description = "Redo the last undone edit.")]
    async fn redo(&self) -> CallToolResult {
        let work = async { self.engine.redo().map(|label| Done { label }) };
        self.run("redo", "", true, work).await
    }

    // --- Rendu ------------------------------------------------------------

    #[tool(
        description = "Start a quick 540p render into the cache. Returns a job to follow with \
                       get_job."
    )]
    async fn render_preview(&self) -> CallToolResult {
        let work = async { self.engine.start_render(Quality::Preview, None) };
        self.run("render_preview", "", false, work).await
    }

    #[tool(
        description = "Export the final video to the project's exports folder. The user may \
                       have to accept in the app. Returns a job to follow with get_job."
    )]
    async fn export(&self, Parameters(args): Parameters<ExportArgs>) -> CallToolResult {
        let (preset, label) = match args.preset {
            PresetArg::Shorts => (Preset::Shorts, "Shorts 1080×1920"),
            PresetArg::Youtube => (Preset::Youtube, "YouTube 1920×1080"),
            PresetArg::Project => (Preset::Project, "taille du projet"),
        };

        let options = ExportOptions {
            normalize: args.normalize.unwrap_or(true),
            ..ExportOptions::new(preset)
        };

        let work = async {
            self.engine
                .confirm("Exporter la vidéo ?".into(), label.into())
                .await?;

            self.engine
                .start_render(Quality::Export(options), args.file_name.as_deref())
        };

        self.run("export", label, false, work).await
    }

    #[tool(
        description = "Progress of a job: status, progress (0 to 1) and output file. Set \
                       wait_seconds instead of polling.",
        annotations(read_only_hint = true)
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
        annotations(read_only_hint = true)
    )]
    async fn list_jobs(&self) -> CallToolResult {
        let work = async { Ok(self.engine.jobs().list()) };
        self.run("list_jobs", "", false, work).await
    }

    #[tool(description = "Cancel a running preview, export or transcription.")]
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

/// Nom d'une valeur d'énumération, tel qu'en JSON.
fn name_of(value: &impl Serialize) -> Option<String> {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => Some(name),
        _ => None,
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

#[tool_handler]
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
            .with_instructions(prompts::INSTRUCTIONS)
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
        let value = match request.uri.strip_prefix("kadra://") {
            Some("project") => self.project(),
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
