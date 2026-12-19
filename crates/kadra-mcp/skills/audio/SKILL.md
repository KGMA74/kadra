---
name: kadra-audio
version: 1.0.0
description: Mixing targets and sound design. Read before set_audio or adding music.
sources: [ITU-BS1770, EBU-R128, AES-TD1008, PLATFORM-NORM, REMOTION-SKILLS, KADRA]
---
# Audio

A standard states a requirement, a reference gives guidance and a heuristic suggests a starting point.
Report uncertainty separately. Only confirmed defects block export proposals.

Read get_project → review_settings.limits for current review thresholds.

## Rules
<!-- rule:audio-1 -->
- Measure loudness with ITU-R BS.1770 (the loudness tool does). [ITU-BS1770 · standard]
<!-- rule:audio-2 -->
- Check max_peak_dbtp at export. [EBU-R128 · reference]
<!-- rule:audio-3 -->
- Export target: −14 LUFS integrated, the level YouTube and Spotify normalize to in practice. It is a widely used reference, not a published YouTube requirement. [PLATFORM-NORM · reference]
<!-- rule:audio-4 -->
- Speech-only content may sit lower (AES recommends −18 LUFS for speech, −16 LUFS for music); never go louder than −14. [AES-TD1008 · reference]
<!-- rule:audio-5 -->
- Compare analyze_mix margin_db with voice_margin_db while speaking. Lower music where words get lost. [KADRA · reference]
<!-- rule:audio-6 -->
- Clean the voice (clean_voice) before setting levels. [KADRA · reference]
<!-- rule:audio-7 -->
- Fade every audio cut by at least 10 ms; music ends on a fade or on the beat. [EBU-R128 · heuristic]
<!-- rule:audio-8 -->
- Consider a soft whoosh or pop (about −20 dB) on transitions and scene entrances, not on every caption. [REMOTION-SKILLS · heuristic]
