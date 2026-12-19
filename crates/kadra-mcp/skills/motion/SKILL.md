---
name: kadra-motion
version: 1.0.0
description: Motion grammar for scenes and text. Read before create_scene or update_scene.
sources: [M3-MOTION, DISNEY12, CREATOR, KADRA]
---
# Motion

A standard states a requirement, a reference gives guidance and a heuristic suggests a starting point.
Report uncertainty separately. Only confirmed defects block export proposals.

Read get_project → review_settings.limits for current review thresholds.

## Rules
<!-- rule:motion-1 -->
- Entering elements decelerate: easing `emphasized_decelerate`, cubic-bezier(0.05, 0.7, 0.1, 1). [M3-MOTION · standard]
<!-- rule:motion-2 -->
- Exiting elements accelerate: easing `emphasized_accelerate`, cubic-bezier(0.3, 0, 0.8, 0.15), and are shorter than entrances. [M3-MOTION · standard]
<!-- rule:motion-3 -->
- Durations from the scale: 250–400 ms (medium) for text and cards, 450–600 ms (long) for full-screen moves. Larger travel needs more time. [M3-MOTION · reference]
<!-- rule:motion-4 -->
- Slow in / slow out on every move; no linear motion except progress bars and counters. [DISNEY12 · reference]
<!-- rule:motion-5 -->
- Staging: one clear focus at a time. Only one element moves for attention at any moment. [DISNEY12 · reference]
<!-- rule:motion-6 -->
- Prefer one entrance animation per element (fade_in, pop, slide_in, rotate_in, swing_in, draw_line or type_fill). Multiple entrances are a warning. Keep a slide and fade that read as one gesture. [DISNEY12 · reference]
<!-- rule:motion-7 -->
- Emphasis (shake, float, stamp, pulse) on at most ONE element per scene, on its key word. [DISNEY12 · heuristic]
<!-- rule:motion-8 -->
- Siblings enter with a stagger of 60–120 ms, in reading order. [M3-MOTION · heuristic]
<!-- rule:motion-9 -->
- Try a slide of 6% of frame width in portrait, 4% in landscape or 5% in square. [CREATOR · heuristic]
<!-- rule:motion-10 -->
- Trigger on the voice: `at: { "word": "...", "offset": -0.1 }` so the element lands as the word is said. [KADRA · reference]
<!-- rule:motion-11 -->
- 3D for one hero object per video at most. [CREATOR · heuristic]
