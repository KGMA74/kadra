---
name: kadra-review
version: 1.0.0
description: Quality check to run before offering to export. Follow every step.
sources: [KADRA, CREATOR]
---
# Review

Rules tagged `standard` are hard limits. `reference` rules are followed unless you write down
why not. `heuristic` rules are starting values: follow them unless the user's style says
otherwise.

## Rules
1. Call review_edit. Fix every error. For each warning, fix it or say why it is intentional. [KADRA · standard]
2. Call get_frames at 0.3 s, 1.5 s, each cut, the middle of each scene and the last second (batches of 8). For each frame: is the main message readable in 1 second? Anything cut off, overlapping or too small? [KADRA · reference]
3. analyze_mix with summary_only: no masked passage. loudness: within the audio skill's target. [KADRA · standard]
4. Judge the hook as a stranger: would you stop scrolling? If not, rework the first 1.5 s. [CREATOR · heuristic]
5. Run review_edit again. Only at 0 errors, report (score, what you fixed) and offer to export. [KADRA · standard]
6. If the user rejects something a rule allowed, call propose_skill_change with the rule, the change and the reason. [KADRA · standard]
