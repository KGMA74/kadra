# Sources of the Kadra skills

Every rule of a skill ends with `[ID · level]`. The ID is one of the rows below.

Levels:
- `standard`: a norm or an official specification. A hard limit. It changes only when the
  source itself changes.
- `reference`: a recognised book or guide. Followed unless a written reason says otherwise.
- `heuristic`: common practice. A starting value, to be calibrated with the bench and the
  user's retention figures.

A rule is never stricter than its source's maximum level.

| ID | Source | What we take from it | Max level |
|---|---|---|---|
| `M3-MOTION` | Material Design 3, *Easing and duration* (m3.material.io/styles/motion/easing-and-duration) | Emphasized decelerate / accelerate curves, the 50–1000 ms duration scale | standard |
| `DISNEY12` | F. Thomas and O. Johnston, *The Illusion of Life* (1981): the 12 principles of animation | Slow in / slow out, staging, anticipation, follow-through | reference |
| `MURCH` | W. Murch, *In the Blink of an Eye* (2001): the "Rule of Six" | Order of the criteria for a cut: emotion, story, rhythm… | reference |
| `WCAG` | W3C WCAG 2.2, SC 1.4.3 (Contrast Minimum) and 1.4.1 (Use of Color) | 4.5:1 and 3:1, never color alone | standard |
| `BRINGHURST` | R. Bringhurst, *The Elements of Typographic Style* | Few families, hierarchy, line spacing | reference |
| `NETFLIX-TTSG` | Netflix, *Timed Text Style Guide*: general requirements, subtitle timing guidelines and the language guides (partnerhelp.netflixstudios.com) | 2 lines, 42 characters per line, reading speed, minimum and maximum durations, 2-frame gap | standard |
| `ITU-BS1770` | ITU-R BS.1770: measurement of loudness and true peak | Measuring method | standard |
| `EBU-R128` | EBU R 128: loudness normalisation | Mixing and measuring practice, true peak ceiling | reference |
| `AES-TD1008` | AES TD1008: loudness of internet audio streaming and on-demand distribution | −18 LUFS for speech, −16 LUFS for music | standard |
| `PLATFORM-NORM` | Normalisation applied by YouTube and Spotify (about −14 LUFS), documented by the industry | Export target | reference |
| `REMOTION-SKILLS` | Official `remotion-best-practices` skill (github.com/remotion-dev/skills) | Timing, transitions, TikTok-style captions, video layout: compared with our rules, never copied | reference |
| `PLATFORM-UI` | Screenshots of the current YouTube Shorts, TikTok and Reels interfaces | Safe zones, to re-measure every quarter | heuristic |
| `CREATOR` | Common practice of short-form creators | Hook, pace of the cuts: to calibrate with retention | heuristic |
| `KADRA` | Kadra's own rules (tools, analyze_mix thresholds) | How the tools work | standard |

## Checks against the sources

Checked on 2026-12-17. "Confirmed" means the figure was read on the page named.

| Figure | Rule | Result |
|---|---|---|
| Emphasized decelerate cubic-bezier(0.05, 0.7, 0.1, 1) | motion | Confirmed in the Material Web tokens (v0.192, `_md-sys-motion.scss`); m3.material.io did not render for the check |
| Emphasized accelerate cubic-bezier(0.3, 0, 0.8, 0.15) | motion | Confirmed, same file |
| Durations: medium 250–400 ms, long 450–600 ms | motion | Confirmed, same file. The first draft said 250–450 ms: corrected |
| Contrast 4.5:1, 3:1 for large text (18 pt, or 14 pt bold) | typo-color, captions | Confirmed, WCAG 2.2 SC 1.4.3 |
| 2 lines, 42 characters per line | captions | Confirmed: general requirements (2 lines) and the English (USA) guide (42) |
| Minimum 5/6 s, maximum 7 s per caption | captions | Confirmed, general requirements. The timing guidelines page says 20 frames (4/5 s) at least |
| At least 2 frames between captions | captions | Confirmed, subtitle timing guidelines, section 5 |
| 17 characters per second | captions | The French guide is offline (HTTP 404). 17 cps is the adult limit of several Latin-alphabet guides (Croatian, Slovak, Sámi); English allows 20. Kept as `reference`, not `standard`, until a French figure is read |
| −18 LUFS speech, −16 LUFS music | audio | Confirmed through two summaries of TD1008 (Production Advice, Telos Alliance); the AES PDF refused the download (HTTP 403) |
| True peak ≤ −1 dBTP | audio | Not read on a source page: the EBU R 128 PDF could not be read and the TD1008 summaries give no figure. Kept as the common broadcast ceiling, to check again |
| −23 LUFS | none (EBU broadcast target, for context) | Confirmed on tech.ebu.ch/publications/r128 |
