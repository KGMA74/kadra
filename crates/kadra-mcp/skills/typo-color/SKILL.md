---
name: kadra-typo-color
version: 1.0.0
description: Typography, color and layout rules. Read before create_scene or update_scene.
sources: [WCAG, BRINGHURST, PLATFORM-UI, KADRA]
---
# Typography and color

A standard states a requirement, a reference gives guidance and a heuristic suggests a starting point.
Report uncertainty separately. Only confirmed defects block export proposals.

Read get_project → review_settings.limits for current review thresholds.

## Rules
<!-- rule:typo-color-1 -->
- Text contrast must meet min_contrast (large_contrast from large_text_px). Check with get_frames. [WCAG · standard]
<!-- rule:typo-color-2 -->
- Never rely on color alone to carry meaning (good/bad also gets an icon or a word). [WCAG · standard]
<!-- rule:typo-color-3 -->
- Prefer up to max_families type families in the whole video, captions included; hierarchy comes from size and weight. [BRINGHURST · reference]
<!-- rule:typo-color-4 -->
- Comfort examples in 1080×1920 portrait, 1920×1080 landscape and 1080×1080 square: try titles at 120, 100 and 110 px respectively. Scale min_text_px by short side / 1080. [BRINGHURST · heuristic]
<!-- rule:typo-color-5 -->
- Titles max 2 lines; line height 1.05–1.15 for titles, about 1.3 for body text. [BRINGHURST · reference]
<!-- rule:typo-color-6 -->
- Always use the project theme; one accent color, for the most important word of a scene. [KADRA · reference]
<!-- rule:typo-color-7 -->
- Margins: 8% of the width on each side. One alignment per scene (shared left edge or centered). [BRINGHURST · heuristic]
<!-- rule:typo-color-8 -->
- Check estimated platform margins on the target device: check safe_bottom and safe_right for Shorts, TikTok and Reels. Use orientation only if destination is unset (portrait assumes overlays). Re-measure on current app screenshots each quarter. [PLATFORM-UI · heuristic]
