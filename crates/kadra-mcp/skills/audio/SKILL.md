---
name: kadra-audio
version: 1.0.0
description: Mixing targets and sound design. Read before set_audio or adding music.
sources: [ITU-BS1770, EBU-R128, AES-TD1008, PLATFORM-NORM, REMOTION-SKILLS, KADRA]
---
# Audio

Rules tagged `standard` are hard limits. `reference` rules are followed unless you write down
why not. `heuristic` rules are starting values: follow them unless the user's style says
otherwise.

## Rules
- Measure loudness with ITU-R BS.1770 (the loudness tool does). [ITU-BS1770 · standard]
- True peak ≤ −1 dBTP at export. [EBU-R128 · reference]
- Export target: −14 LUFS integrated, the level YouTube and Spotify normalize to in practice. It is a widely used reference, not a published YouTube requirement. [PLATFORM-NORM · reference]
- Speech-only content may sit lower (AES recommends −18 LUFS for speech, −16 LUFS for music); never go louder than −14. [AES-TD1008 · reference]
- Voice ≥ 12 dB above music while speaking (analyze_mix margin_db); passages under 8 dB are errors. [KADRA · reference]
- Clean the voice (clean_voice) before setting levels. [KADRA · reference]
- Fade every audio cut by at least 10 ms; music ends on a fade or on the beat. [EBU-R128 · heuristic]
- A soft whoosh or pop (about −20 dB) on transitions and scene entrances, not on every caption. [REMOTION-SKILLS · heuristic]
