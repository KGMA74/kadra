---
name: kadra-captions
version: 1.0.0
description: Caption style for shorts. Read before add_captions or apply_caption_style.
sources: [NETFLIX-TTSG, WCAG, REMOTION-SKILLS, CREATOR]
---
# Captions

Rules tagged `standard` are hard limits. `reference` rules are followed unless you write down
why not. `heuristic` rules are starting values: follow them unless the user's style says
otherwise.

## Rules
- Max 2 lines, 42 characters per line; prefer one line. When two, break after punctuation and keep the bottom line longer. [NETFLIX-TTSG · standard]
- Reading speed: at most 17 characters per second (the adult limit of many Netflix language guides; English allows 20). [NETFLIX-TTSG · reference]
- Each caption stays on screen at least 5/6 s and at most 7 s; leave at least 2 frames between two captions. [NETFLIX-TTSG · standard]
- Contrast ≥ 4.5:1 (outline or box if the background varies). [WCAG · standard]
- Fix the transcript (names, brands, numbers) with fix_transcript before add_captions. [NETFLIX-TTSG · reference]
- Short-form style: 2–4 words per caption, word-by-word highlight, at most ONE highlighted keyword per sentence. [REMOTION-SKILLS · heuristic]
- Same saved style for the whole video, stable vertical position (y 0.62–0.72), never over a face, a scene title or an interface (avoid_overlap). [CREATOR · heuristic]
- No captions while a scene already shows the same words. [CREATOR · heuristic]
