//! Outils des paroles : nettoyage, transcription, corrections et sous-titres.

use kadra_core::{
    engine::{Replacement, SavedStyle, WordEdit},
    transcribe::{Hints, Word},
};

use super::*;

#[tool_router(router = speech_tools, vis = "pub(super)")]
impl KadraServer {
    #[tool(
        description = "Clean the voice of a media, on this computer: remove background noise, \
                       make speech clearer and even out its level. The cleaned copy is a new \
                       media that replaces the original in every clip (one undo step); it keeps \
                       the transcript of the original. Returns a job: wait for it with get_job, \
                       whose media_id is then the cleaned media. Tracks keep their settings. Not \
                       for music.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn clean_voice(&self, Parameters(args): Parameters<CleanVoiceArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = async {
            let replace = args.replace.unwrap_or(true);
            self.engine
                .start_cleaning(args.media_id, replace, Origin::Mcp)
        };
        self.run("clean_voice", name, true, work).await
    }

    #[tool(
        description = "Transcribe the speech of a media, word by word, on this computer. Give \
                       vocabulary (names, brands) to have them spelled right, or script when \
                       the person reads a known text: the words are then exactly those of the \
                       script. Returns a job: wait for it with get_job, read get_transcript, \
                       then correct what is still wrong with fix_transcript.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn transcribe(&self, Parameters(args): Parameters<TranscribeArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = async {
            let hints = Hints {
                language: args.language,
                vocabulary: args.vocabulary,
                script: args.script,
            };

            self.engine.start_transcription(args.media_id, hints)
        };

        self.run("transcribe", name, false, work).await
    }

    #[tool(
        description = "What is said, one line per sentence or pause: start-end | text. With \
                       media_id, each line begins with the index of its first word (index | \
                       start-end | text); count from it to get the index that fix_transcript \
                       expects. Ask for words only to cut inside a sentence. Transcribe the \
                       media first.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_transcript(&self, Parameters(args): Parameters<TranscriptArgs>) -> CallToolResult {
        let work = async {
            let (time, language, words) = match args.media_id {
                Some(id) => {
                    let transcript = self.engine.transcript(id)?;
                    ("media", Some(transcript.language), transcript.words)
                }
                None => ("timeline", None, self.engine.timeline_words()),
            };

            // Le rang compte tous les mots, même avec from et to.
            let from = args.from.unwrap_or(0.0);
            let to = args.to.unwrap_or(f64::INFINITY);
            let first = words.iter().take_while(|w| w.end <= from).count();
            let count = words[first..].iter().take_while(|w| w.start < to).count();
            let shown = first..first + count;
            let numbered = args.media_id.is_some();

            let mut answer = json!({ "time": time });
            if let Some(language) = language {
                answer["language"] = json!(language);
            }

            if args.words {
                answer["words"] = json!(each_word(&words, shown, numbered));
            } else {
                answer["lines"] = json!(crate::compact::transcript(&words, shown, numbered));
            }

            Ok(answer)
        };

        self.run("get_transcript", "", false, work).await
    }

    #[tool(
        description = "Correct the transcript of a media without touching the times of the \
                       words. replacements change a phrase everywhere it is said (case and \
                       punctuation are ignored when searching); edits change one word by its \
                       index. The number of words may change. The punctuation that followed the \
                       phrase is kept, unless you write it in from: « phone ? » → « phone » \
                       removes a stray question mark, and the next word loses its capital if it \
                       no longer starts a sentence. An edit with the same word without its \
                       punctuation does the same. Do this before add_captions, or \
                       call add_captions again after.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn fix_transcript(
        &self,
        Parameters(args): Parameters<FixTranscriptArgs>,
    ) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = async {
            let edits: Vec<WordEdit> = serde_json::from_value(json!(args.edits))?;
            let phrases: Vec<Replacement> = serde_json::from_value(json!(args.replacements))?;
            if edits.is_empty() && phrases.is_empty() {
                return Err(Error::invalid("donne edits ou replacements"));
            }

            let done = self
                .engine
                .fix_transcript(args.media_id, &edits, &phrases)
                .await?;

            let replaced: Vec<Value> = phrases
                .iter()
                .zip(&done.replaced)
                .map(|(phrase, count)| json!({ "from": phrase.from, "found": count }))
                .collect();

            Ok(json!({ "words": done.words, "replacements": replaced }))
        };

        self.run("fix_transcript", name, false, work).await
    }

    #[tool(
        description = "Fillers (um, euh), repeated words and long pauses in the transcribed \
                       edit, in timeline time, ready for cut_ranges. Some repetitions are \
                       intended: read the context before cutting.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn find_hesitations(&self) -> CallToolResult {
        let work = async { Ok(self.engine.find_hesitations()) };
        self.run("find_hesitations", "", false, work).await
    }

    #[tool(
        description = "Generate captions from the transcripts, on their own track. Replaces \
                       every existing caption, manual corrections included. With start and end, \
                       only the captions of that part are redone and the others are kept: use \
                       it after changing one scene.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_captions(&self, Parameters(args): Parameters<CaptionsArgs>) -> CallToolResult {
        let limits = CaptionLimits::default();
        let limits = CaptionLimits {
            max_words: args.max_words.unwrap_or(limits.max_words),
            max_chars: args.max_chars.unwrap_or(limits.max_chars),
        };

        let zone = match (args.start, args.end) {
            (None, None) => None,
            (start, end) => Some((start.unwrap_or(0.0), end.unwrap_or(f64::MAX))),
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
            let style = match &args.saved_style {
                Some(name) => TextPatch::look(style.apply(self.engine.caption_look(name)?)?),
                None => style,
            };

            if args.avoid_overlap {
                let placed =
                    self.engine
                        .add_captions_clear(limits, style, zone, args.max_y, Origin::Mcp);
                let (captions, room) = placed.await?;
                return Ok(json!({ "captions": captions, "y": room.y, "clear": room.clear }));
            }

            let captions = self.engine.add_captions(limits, style, zone, Origin::Mcp)?;
            Ok(json!({ "captions": captions }))
        };

        self.run("add_captions", "", true, work).await
    }

    #[tool(
        description = "Keep the look of the current captions (font, colours, size, position, \
                       animation) under a name, to reuse it in any project with add_captions \
                       saved_style or apply_caption_style.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn save_caption_style(
        &self,
        Parameters(args): Parameters<SaveCaptionStyleArgs>,
    ) -> CallToolResult {
        let work = async { Ok(described(&self.engine.save_caption_style(&args.name)?)) };
        self.run("save_caption_style", &args.name, false, work)
            .await
    }

    #[tool(
        description = "Caption looks saved with save_caption_style, in every project.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_caption_styles(&self) -> CallToolResult {
        let work = async {
            let saved = self.engine.caption_styles()?;
            Ok(saved.iter().map(described).collect::<Vec<_>>())
        };
        self.run("list_caption_styles", "", false, work).await
    }

    #[tool(
        description = "Change the look or the height of the captions already there, without \
                       generating them again: their words, corrections and times stay.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn apply_caption_style(
        &self,
        Parameters(args): Parameters<ApplyCaptionStyleArgs>,
    ) -> CallToolResult {
        let summary = args.name.clone().unwrap_or_default();
        let work = async {
            let mut captions = self.engine.captions();
            let current = captions.iter().find_map(|c| c.text.clone());
            let mut look = match (&args.name, current) {
                (Some(name), _) => self.engine.caption_look(name)?,
                (None, Some(current)) => current,
                (None, None) => {
                    return Err(Error::invalid("le montage n'a pas de sous-titres"));
                }
            };
            look.y = args.y.unwrap_or(look.y);

            let mut clear = None;
            if args.avoid_overlap {
                // La place à trouver dépend de la taille et de la hauteur voulues.
                for text in captions.iter_mut().filter_map(|c| c.text.as_mut()) {
                    (text.size, text.outline, text.y) = (look.size, look.outline, look.y);
                }
                let room = self
                    .engine
                    .free_caption_height(&captions, args.max_y)
                    .await?;
                (look.y, clear) = (room.y, Some(room.clear));
            }

            let count = self.engine.restyle_captions(&look, Origin::Mcp)?;
            Ok(json!({ "captions": count, "y": look.y, "clear": clear }))
        };

        self.run("apply_caption_style", summary, true, work).await
    }
}

/// Un style sans le texte, qu'il n'a pas.
fn described(saved: &SavedStyle) -> Value {
    let mut style = json!(saved.style);
    if let Some(fields) = style.as_object_mut() {
        fields.remove("content");
        fields.remove("word_times");
        fields.insert("name".into(), json!(saved.name));
    }

    style
}

/// Les mots et leur rang, qu'on ne peut pas demander à Claude de compter.
fn each_word(words: &[Word], shown: std::ops::Range<usize>, numbered: bool) -> Vec<Value> {
    shown
        .map(|index| {
            let mut word = json!(words[index]);
            if numbered {
                word["index"] = json!(index);
            }

            word
        })
        .collect()
}

/// Nom d'une valeur d'énumération, tel qu'en JSON.
fn name_of(value: &impl Serialize) -> Option<String> {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => Some(name),
        _ => None,
    }
}
