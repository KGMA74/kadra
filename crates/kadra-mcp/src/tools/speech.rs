//! Outils des paroles : nettoyage, transcription, corrections et sous-titres.

use kadra_core::{
    engine::{Replacement, WordEdit},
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
                       for music."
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
                       then correct what is still wrong with fix_transcript."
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
        description = "What is said, word by word with times. With media_id, each word has the \
                       index that fix_transcript expects. Transcribe the media first.",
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
                        "words": numbered(&transcript.words),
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
        description = "Correct the transcript of a media without touching the times of the \
                       words. replacements change a phrase everywhere it is said (case and \
                       punctuation are ignored when searching); edits change one word by its \
                       index. The number of words may change. Do this before add_captions, or \
                       call add_captions again after."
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
        annotations(read_only_hint = true)
    )]
    async fn find_hesitations(&self) -> CallToolResult {
        let work = async { Ok(self.engine.find_hesitations()) };
        self.run("find_hesitations", "", false, work).await
    }

    #[tool(
        description = "Generate captions from the transcripts, on their own track. Replaces \
                       every existing caption, manual corrections included. With start and end, \
                       only the captions of that part are redone and the others are kept: use \
                       it after changing one scene."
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
            let captions = self.engine.add_captions(limits, style, zone, Origin::Mcp)?;
            Ok(json!({ "captions": captions }))
        };

        self.run("add_captions", "", true, work).await
    }
}

/// Les mots et leur rang, qu'on ne peut pas demander à Claude de compter.
fn numbered(words: &[Word]) -> Vec<Value> {
    words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            json!({ "index": index, "start": word.start, "end": word.end, "text": word.text })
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
