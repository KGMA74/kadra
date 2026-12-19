//! Textes lus par Claude : consigne du serveur et prompts.

pub const INSTRUCTIONS: &str = "\
Kadra is a vertical video editor (1080×1920, about 60 s). You edit the timeline open on the \
user's screen; they see every change and can undo it.
Quality rules live in skills served by this server. Read them before acting:
- skill://kadra/direction/SKILL.md before planning or cutting an edit;
- skill://kadra/motion/SKILL.md and skill://kadra/typo-color/SKILL.md before create_scene or \
update_scene;
- skill://kadra/captions/SKILL.md before add_captions;
- skill://kadra/audio/SKILL.md before set_audio or adding music;
- skill://kadra/review/SKILL.md before offering to export. Never offer export while \
review_edit reports errors.
Source levels describe guidance. Only review errors block export proposals. \
Rules tagged \"heuristic\" are defaults: follow them \
unless the user's style says otherwise.
New projects start neutral: propose set_project finish in one sentence explaining how it \
serves the brief, and enable it only when requested or justified by the genre.
Tool rules:
- Answer, and write on-screen text, in the user's language.
- All times are in seconds. `start` is the position on the timeline; `in_point` and \
`out_point` are the bounds within the source file.
- Every tool edits the open project. If the user talks about another video, list_projects \
then open_project, or create_project.
- Start with get_project (fields \"summary\" on a long edit). Identifiers change after a cut: \
read the project again.
- To change one scene of a finished edit, use replace_range, and add_captions with start and \
end: never rebuild the rest. Markers name the scenes: list_markers, add_marker.
- Names and brands are often misheard: give transcribe a vocabulary, read the transcript, and \
correct it with fix_transcript before add_captions.
- Discover footage with list_files and look at it with preview_media before placing it.
- Two clips on the same track cannot overlap.
- Prefer edit_batch for several related edits (one undo step, all or nothing, only the final \
state has to be valid) and cut_ranges to remove passages from the whole timeline.
- Check the visual result with get_frames, and the balance of voice and music with \
analyze_mix.
- create_scene draws titles, cards, phone screens, charts, pictures and any 3D object you \
describe over the edit, timed on the words of the voice: read list_primitives first. Start \
from its presets (title_reveal, lower_third, stat_counter, list_build, quote_card, compare, \
cta_end) before composing by hand. Change one already there with get_scene and update_scene.
- If the picture already holds text or an interface, call add_captions with avoid_overlap.
- import_media and export may wait for the user's approval in the app. Never ask again after \
a refusal.";

pub const ALIGN_VOICE: &str = "\
Align the voice-over with the scenes of my edit.
1. Read the project with get_project and find the clips on the voice track and the video \
track.
2. Find the pauses between sentences by calling detect_silences on each voice clip (clip_id).
3. Look at the scenes with get_frames. You cannot hear the voice: if you do not know which \
sentence belongs to which scene, ask me before changing anything.
4. Split the voice in the middle of the pauses, then move each sentence to the start of its \
scene. Do it all in one edit_batch.
5. If a sentence is longer than its scene, tell me instead of truncating it.
Finish with a summary of what moved. Answer in my language.";

pub const LONG_TO_SHORTS: &str = "\
Turn my long video into several vertical shorts.
1. Read the project (get_project) and pick the long video in the media. If there are several, \
ask me which one.
2. Transcribe it (transcribe, then get_job until done) and read get_transcript.
3. Choose the 3 to 5 strongest moments: each one 20 to 60 s, understandable on its own, \
starting on a hook (a question, a surprising fact, a strong claim) and ending on a complete \
sentence. Never cut in the middle of a word: start just before a word and end just after one.
4. Show me the list (title, start, end, the hook in a few words) before creating anything, \
unless I asked you to go ahead.
5. Create them with make_shorts. Each becomes a project in the shorts folder: tell me I can \
open them from the « Shorts » button at the top of Kadra.
Answer in my language.";

pub const CUT_SILENCES: &str = "\
Cut the silences out of my edit.
1. Read the project with get_project and take the clips on the voice track (or the video \
track if there is no voice).
2. For each clip, call detect_silences with its clip_id.
3. Keep 0.1 s of breathing room on each side of a silence; ignore those shorter than 0.4 s.
4. Remove them all with a single cut_ranges call: every track stays in sync, the music is \
left whole.
5. Check with get_project.
Finish with the time saved. Answer in my language.";

pub const MAKE_SHORT: &str = "\
Turn my raw footage into a finished vertical short.
New projects start neutral: propose set_project finish in one sentence explaining how it \
serves the brief, and enable it only when requested or justified by the genre.
0. Read skill://kadra/direction/SKILL.md, and the other skills before the steps they \
cover.
1. Read the project (get_project) and list the folder (list_files). Import what is missing.
2. Look at every video with preview_media before deciding anything.
3. Tell me your plan in a few lines: hook, order of the scenes, target duration under 60 s.
4. Build the rough cut with edit_batch: strongest shot first, no dead time, voice aligned \
with the picture, music lower than the voice.
5. If someone speaks, clean the voice with clean_voice. Then remove silences with cut_ranges, \
and name each scene with add_marker.
6. Reframe landscape or badly centred shots with set_framing.
7. Add a hook as on-screen text in the first two seconds, between y = 0.2 and y = 0.6. If \
someone speaks, transcribe the voice, correct it with fix_transcript, and call add_captions, \
last of all.
8. Write a title, a description and hashtags with set_publish.
9. Follow skill://kadra/review/SKILL.md step by step: review_edit, get_frames, analyze_mix, \
and fix what is wrong.
Finish with a short summary (review score, what you fixed), and offer to export only at 0 \
review errors. Answer in my language.";
