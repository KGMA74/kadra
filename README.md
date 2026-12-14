<div align="center">

<img src="src-tauri/icons/kadra.svg" alt="" width="96" height="96">

# Kadra

**The vertical shorts editor that Claude drives with you.**

Edit by hand, or ask in one sentence: a built-in [MCP](https://modelcontextprotocol.io) server
gives Claude the same commands as you, on the same timeline, right before your eyes.

**English** · [Français](README.fr.md)

[![MIT License](https://img.shields.io/badge/license-MIT-5b8def)](LICENSE)
[![CI](https://github.com/KGMA74/kadra/actions/workflows/ci.yml/badge.svg)](https://github.com/KGMA74/kadra/actions/workflows/ci.yml)
[![M8ven Score](https://m8ven.ai/badge/mcp/kgma74/kadra)](https://m8ven.ai/mcp/kgma74/kadra?s=readme)
![Windows · macOS · Linux](https://img.shields.io/badge/Windows_·_macOS_·_Linux-5b8def)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8d8?logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.95-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Angular 21](https://img.shields.io/badge/Angular-21-dd0031?logo=angular&logoColor=white)](https://angular.dev)
[![MCP](https://img.shields.io/badge/MCP-69_tools-4fb286)](https://modelcontextprotocol.io)

[Features](#features) ·
[Installation](#installation) ·
[Connect Claude](#connect-claude) ·
[Shortcuts](#shortcuts) ·
[Architecture](#architecture) ·
[Contributing](#contributing)

<img src="docs/images/interface.png" alt="The Kadra window: media and settings on the left, vertical preview on the right, multitrack timeline at the bottom">

</div>

## Why Kadra

- **Built for vertical.** The 9:16 preview fills the whole height of the window, and texts go
  where the YouTube interface does not hide them.
- **The AI works inside your edit.** Claude looks at your footage, cuts, captions and lines the
  pictures up with the voice. You see every move, and you can undo everything in one click.
- **Your videos stay with you.** Rendering and transcription run on your machine. Claude only
  receives what it looks at: frames of the edit and transcripts.

## Features

| | |
| --- | --- |
| **Editing** | Multitrack timeline, split, trim, snapping, everything undoable, autosave, resizable panels |
| **Framing** | Fill, or keep the whole picture on a blurred background, still or moving zoom, speed from ×0.25 to ×4, transitions |
| **Text** | Ten style presets, word-by-word animations: karaoke, one word at a time, bounce… |
| **Voice** | Noise removal, local transcription with whisper, automatic captions, silence and filler cutting |
| **Sound** | Volume, fades, music automatically lowered under the voice |
| **Recording** | Record your voice in Kadra, with a teleprompter whose text Claude can write |
| **Sound effects and music** | Made on your computer: original and royalty-free, including afrobeat, amapiano and coupé-décalé |
| **Animated scenes** | Titles, bank cards, phone screens, lists, counters and charts, drawn by Kadra over the edit, timed on the words of the voice, tilted or flipped in perspective, with reusable themes. Real 3D objects too: cards, phones, coins and thick letters, your logo from its SVG, or any shape Claude describes (blocks, rings, roads, raw triangles), with light, shadows and a moving camera. Your own pictures fit in too. Eight ready-made ones to fill in from the « Scene » button, any other by asking Claude, and any of them can be changed once placed |
| **Shorts** | Several shorts from one long video, each in its own project |
| **Chat** | A tab to talk to Claude inside Kadra, through Claude Code |
| **Templates** | Start from a tutorial, a top 3 or a before/after, or save your own project as a template |
| **Languages** | English or French interface |
| **Export** | Shorts, TikTok and Reels 1080×1920 or YouTube 1920×1080, in H.264/AAC |
| **Publishing** | Title, description and hashtags ready to paste, checks, and the YouTube and TikTok upload pages one click away |
| **Updates** | Installers for Windows, macOS and Linux; Kadra offers each new version, signed, and installs it when you choose |

<p align="center">
  <img src="docs/images/templates.png" alt="The Projects window: new project from the Tutorial, Top 3 or Before/after template, or save this project as a template" width="49%">
  <img src="docs/images/publish.png" alt="The Publish window: video title, description and hashtags, checks, and the YouTube Shorts and TikTok buttons" width="49%">
</p>

## Installation

Installers for Windows, macOS (Apple Silicon) and Linux (AppImage, .deb) are built by
GitHub Actions for each version and published on the
[Releases](https://github.com/KGMA74/kadra/releases) page. An installed Kadra checks for a
newer version at startup and offers to install it; nothing is installed without your click.

### From source

Used daily on Windows 11; macOS and Linux are built and tested by the CI. You need
[Rust](https://rustup.rs) and [Node.js](https://nodejs.org), plus
[PowerShell 7](https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-windows)
on Windows or the [Tauri system packages](https://tauri.app/start/prerequisites/) on Linux.

```sh
git clone https://github.com/KGMA74/kadra.git
cd kadra
npm install
npm run setup        # Windows: interface dependencies and ffmpeg
npm run setup:unix   # macOS and Linux
npm run dev
```

The installers already include transcription and the instruments. From source they are
optional; on macOS and Linux, run the `.sh` scripts of the same name. Transcription weighs
about 200 MB:

```powershell
pwsh scripts/fetch-whisper.ps1
```

To have the music played by real sampled instruments instead of synthetic sounds (30 MB):

```powershell
pwsh scripts/fetch-instruments.ps1
```

<details>
<summary><b>Build the installer</b></summary>

<br>

It is created in `target/release/bundle` (`nsis` on Windows, `dmg` on macOS, `appimage` and
`deb` on Linux). Publishing a version is described in [docs/RELEASE.md](docs/RELEASE.md).

```powershell
npm run build                                                 # without whisper
npm run build -- --config src-tauri/tauri.whisper.conf.json   # with whisper

# with whisper and the instruments
npm run build -- --config src-tauri/tauri.whisper.conf.json --config src-tauri/tauri.instruments.conf.json
```

</details>

## Connect Claude

The simplest way: the **Claude** tab, next to the settings, if
[Claude Code](https://claude.com/claude-code) is installed. Otherwise, click **Connect Claude**,
top right, and copy the configuration for Claude Desktop or Claude Code. You only do this once.
Then ask, for example:

> Look at my footage and make a 45-second short out of it, with a hook and captions.

Four request templates are included:

| Template | What it does |
| --- | --- |
| `make_short` | Turns footage into a finished short |
| `align_voice` | Starts each sentence with the scene it describes |
| `cut_silences` | Cuts the silences and closes the gaps |
| `long_to_shorts` | Pulls several shorts out of a long video |

<details>
<summary><b>The 69 MCP tools</b></summary>

<br>

| Area | Tools |
| --- | --- |
| Project | `list_projects` `create_project` `open_project` `get_project_folder` `get_project` `set_project` `make_shorts` `list_files` `list_media` `import_media` `remove_media` `probe_media` |
| See and hear | `get_frame` `get_frames` `preview_media` `render_preview` `loudness` `analyze_mix` |
| Editing | `add_clip` `duplicate_clip` `remove_clip` `move_clip` `trim_clip` `split_clip` `replace_media` `replace_range` `cut_ranges` `edit_batch` `undo` `redo` |
| Markers | `list_markers` `add_marker` `update_marker` `remove_marker` |
| Tracks | `add_track` `remove_track` `move_track` `set_track` |
| Picture | `set_framing` `set_speed` `set_transition` `set_transform` `set_keyframes` `set_effects` `create_scene` `get_scene` `update_scene` `preview_scene` `list_primitives` |
| Text | `add_text` `update_text` `add_captions` `save_caption_style` `list_caption_styles` `apply_caption_style` |
| Sound and voice | `set_audio` `clean_voice` `transcribe` `get_transcript` `fix_transcript` `detect_silences` `find_hesitations` `generate_sound` `set_script` |
| Export and tasks | `export` `set_publish` `get_job` `list_jobs` `cancel_job` |

</details>

### You stay in control

- The server only listens on `127.0.0.1` and requires a token.
- Claude only sees the project folder. To import a file from elsewhere, it gives the path and
  you accept each time, even with “Accept without asking”.
- Importing, exporting and switching projects wait for your approval, unless you tick “Accept
  without asking”.
- Every action shows up in the **MCP log**. **Undo all** reverts Claude's actions without
  touching yours.

<img src="docs/images/journal.png" alt="The MCP log: the list of Claude's actions and the “Undo all” button" width="600">

## Shortcuts

| Key | Action |
| --- | --- |
| <kbd>Space</kbd> | Play, pause |
| <kbd>S</kbd> | Split at the playhead |
| <kbd>Del</kbd> | Delete the selected clip |
| <kbd>←</kbd> <kbd>→</kbd> | Previous frame, next frame (with <kbd>Shift</kbd>: ten at a time) |
| <kbd>Home</kbd> | Back to start |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd>, <kbd>Ctrl</kbd> + <kbd>Y</kbd> | Undo, redo |
| <kbd>Ctrl</kbd> + wheel | Zoom the timeline |
| Double-click a panel border | Back to its default size |

## Architecture

The timeline only exists in Rust. The interface and Claude send the same intents to the same
engine, which turns them into undoable commands.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
  <img src="docs/images/architecture-light.svg" alt="You and Claude send intents to the same Rust engine, which updates the project and relies on ffmpeg and whisper.cpp">
</picture>

| Folder | Role |
| --- | --- |
| [`crates/kadra-core`](crates/kadra-core) | Model, editing, history, rendering |
| [`crates/kadra-mcp`](crates/kadra-mcp) | MCP server |
| [`src-tauri`](src-tauri) | Window and settings |
| [`ui`](ui) | Interface |

Details and technical choices are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (in French).

## Contributing

Ideas and fixes are welcome: open an [issue](https://github.com/KGMA74/kadra/issues) or a pull
request. What is done and what is left is in [docs/TODO.md](docs/TODO.md).

Before sending a change:

```powershell
npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

## License

Kadra is released under the [MIT](LICENSE) license.

ffmpeg, downloaded separately and shipped with the installer, is under
[GPL v3](https://www.ffmpeg.org/legal.html). whisper.cpp is under MIT. The
instruments come from [GeneralUser GS](https://www.schristiancollins.com/generaluser) by
S. Christian Collins.
