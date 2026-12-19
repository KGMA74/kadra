---
name: kadra-review
version: 1.0.0
description: Quality check to run before offering to export. Follow every step.
sources: [KADRA, CREATOR]
---
# Review

A standard states a requirement, a reference gives guidance and a heuristic suggests a starting point.
Report uncertainty separately. Only confirmed defects block export proposals.

## Rules
1. Call review_edit. Report unverified checks separately. Fix every error. For each warning, fix it or say why it is intentional. [KADRA · standard]
2. Call get_frames at 0.3 s, 1.5 s, each cut, the middle of each scene and the last second (batches of 8). For each frame: is the main message readable in 1 second? Fix confirmed clipping, hidden text or text outside the frame. Verify estimated overlaps and comfort warnings. [KADRA · reference]
3. analyze_mix with summary_only: check flagged passages by ear. loudness: within the audio skill's target. [KADRA · standard]
4. Judge the hook as a stranger: would you stop scrolling? If not, rework the first 1.5 s. [CREATOR · heuristic]
5. Run review_edit again. Only at 0 errors, report (score, what you fixed) and offer to export. [KADRA · standard]
6. If the user rejects something a rule allowed, call propose_skill_change with the rule, the change and the reason. [KADRA · standard]
