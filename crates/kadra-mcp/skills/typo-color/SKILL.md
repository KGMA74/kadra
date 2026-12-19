---
name: kadra-typo-color
version: 1.0.0
description: Typography, color and layout rules. Read before create_scene or update_scene.
sources: [WCAG, BRINGHURST, PLATFORM-UI, KADRA]
---
# Typography and color

A standard states a requirement, a reference gives guidance and a heuristic suggests a starting point.
Report uncertainty separately. Only confirmed defects block export proposals.

## Rules
- Text contrast ≥ 4.5:1 against what is actually behind it; ≥ 3:1 only for large text. Check with get_frames. [WCAG · standard]
- Never rely on color alone to carry meaning (good/bad also gets an icon or a word). [WCAG · standard]
- Prefer at most 2 type families in the whole video, captions included; hierarchy comes from size and weight. [BRINGHURST · reference]
- Comfort examples in 1080×1920: title 110–150 px, subtitle 56–72 px, label 40–48 px. Below 42 px at this scale, check readability. This is a warning. [BRINGHURST · heuristic]
- Titles max 2 lines; line height 1.05–1.15 for titles, about 1.3 for body text. [BRINGHURST · reference]
- Always use the project theme; one accent color, for the most important word of a scene. [KADRA · reference]
- Margins: 8% of the width on each side. One alignment per scene (shared left edge or centered). [BRINGHURST · heuristic]
- Check estimated platform margins on the target device: Shorts, TikTok and Reels cover about the bottom 20% and the right 12%. Re-measure on current app screenshots each quarter. [PLATFORM-UI · heuristic]
