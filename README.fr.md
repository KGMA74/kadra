<div align="center">

<img src="src-tauri/icons/kadra.svg" alt="" width="96" height="96">

# Kadra

**L'éditeur de shorts verticaux que Claude pilote avec vous.**

Montez à la main, ou demandez-le en une phrase : un serveur [MCP](https://modelcontextprotocol.io)
intégré donne à Claude les mêmes commandes qu'à vous, sur la même timeline, sous vos yeux.

[English](README.md) · **Français**

[![Licence MIT](https://img.shields.io/badge/licence-MIT-5b8def)](LICENSE)
[![CI](https://github.com/KGMA74/kadra/actions/workflows/ci.yml/badge.svg)](https://github.com/KGMA74/kadra/actions/workflows/ci.yml)
[![M8ven Score](https://m8ven.ai/badge/mcp/kgma74/kadra)](https://m8ven.ai/mcp/kgma74/kadra?s=readme)
![Windows · macOS · Linux](https://img.shields.io/badge/Windows_·_macOS_·_Linux-5b8def)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8d8?logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.95-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Angular 21](https://img.shields.io/badge/Angular-21-dd0031?logo=angular&logoColor=white)](https://angular.dev)
[![MCP](https://img.shields.io/badge/MCP-69_outils-4fb286)](https://modelcontextprotocol.io)

[Fonctionnalités](#fonctionnalités) ·
[Installation](#installation) ·
[Connecter Claude](#connecter-claude) ·
[Raccourcis](#raccourcis) ·
[Architecture](#architecture) ·
[Contribuer](#contribuer)

<img src="docs/images/interface.fr.png" alt="La fenêtre de Kadra : médias et réglages à gauche, aperçu vertical à droite, timeline multipiste en bas">

</div>

## Pourquoi Kadra

- **Pensé pour le vertical.** L'aperçu 9:16 occupe toute la hauteur de la fenêtre, et les textes
  se placent là où l'interface de YouTube ne les cache pas.
- **L'IA travaille dans votre montage.** Claude regarde vos rushes, coupe, sous-titre et cale
  les images sur la voix. Vous voyez chaque geste, et vous pouvez tout annuler d'un clic.
- **Vos vidéos restent chez vous.** Le rendu et la transcription se font sur votre machine.
  Claude ne reçoit que ce qu'il consulte : des images du montage et des transcriptions.

## Fonctionnalités

| | |
| --- | --- |
| **Montage** | Timeline multipiste, coupe, rognage, magnétisme, tout annulable, enregistrement automatique, panneaux redimensionnables |
| **Cadrage** | Remplir ou garder l'image entière sur fond flouté, zoom fixe ou progressif, vitesse de ×0,25 à ×4, transitions |
| **Textes** | Dix modèles, animations mot à mot : karaoké, un mot à la fois, rebond… |
| **Voix** | Nettoyage du bruit, transcription locale par whisper, sous-titres automatiques, coupe des silences et des hésitations |
| **Son** | Volume, fondus, musique baissée automatiquement sous la voix |
| **Enregistrement** | Voix enregistrée dans Kadra, avec un prompteur dont Claude peut écrire le texte |
| **Bruitages et musiques** | Fabriqués sur l'ordinateur : originaux et libres de droits, dont afrobeat, amapiano et coupé-décalé |
| **Scènes animées** | Titres, cartes bancaires, écrans de téléphone, listes, compteurs et graphiques, dessinés par Kadra par-dessus le montage, calés sur les mots de la voix, inclinés ou retournés en perspective, avec des thèmes réutilisables. Aussi de vrais objets 3D : cartes, téléphones, pièces et lettres épaisses, ton logo à partir de son SVG, ou toute forme que Claude décrit (blocs, anneaux, routes, triangles bruts), avec lumière, ombres et caméra qui bouge. Tes propres images y trouvent aussi leur place. Huit modèles à remplir depuis le bouton « Scène », toute autre scène en la demandant à Claude, et chacune se modifie une fois posée |
| **Shorts** | D'une vidéo longue, plusieurs shorts, chacun dans son propre projet |
| **Discussion** | Un onglet pour parler à Claude dans Kadra, via Claude Code |
| **Modèles** | Partir d'un tutoriel, d'un top 3 ou d'un avant/après, ou enregistrer son projet comme modèle |
| **Langues** | Interface en français ou en anglais |
| **Export** | Shorts, TikTok et Reels 1080×1920 ou YouTube 1920×1080, en H.264/AAC |
| **Publication** | Titre, description et hashtags prêts à coller, vérifications, et les pages d'envoi de YouTube et TikTok à un clic |
| **Mises à jour** | Installeurs Windows, macOS et Linux ; Kadra propose chaque nouvelle version, signée, et l'installe quand vous le décidez |

<p align="center">
  <img src="docs/images/templates.fr.png" alt="La fenêtre Projets : nouveau projet à partir des modèles Tutoriel, Top 3 ou Avant / après, ou enregistrer ce projet comme modèle" width="49%">
  <img src="docs/images/publish.fr.png" alt="La fenêtre Publier : titre de la vidéo, description et hashtags, vérifications, et les boutons YouTube Shorts et TikTok" width="49%">
</p>

## Installation

Les installeurs Windows, macOS (Apple Silicon) et Linux (AppImage, .deb) sont construits par
GitHub Actions à chaque version et publiés dans les
[Releases](https://github.com/KGMA74/kadra/releases). Un Kadra installé cherche une version
plus récente au démarrage et propose de l'installer ; rien ne s'installe sans votre clic.

### Depuis les sources

Utilisé tous les jours sous Windows 11 ; macOS et Linux sont construits et testés par la CI.
Il faut [Rust](https://rustup.rs) et [Node.js](https://nodejs.org), plus
[PowerShell 7](https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-windows)
sous Windows ou les [paquets système de Tauri](https://tauri.app/start/prerequisites/) sous Linux.

```sh
git clone https://github.com/KGMA74/kadra.git
cd kadra
npm install
npm run setup        # Windows : dépendances de l'interface et ffmpeg
npm run setup:unix   # macOS et Linux
npm run dev
```

Les installeurs contiennent déjà la transcription et les instruments. Depuis les sources, ils
sont facultatifs ; sous macOS et Linux, lancez les scripts `.sh` du même nom. La transcription
pèse environ 200 Mo :

```powershell
pwsh scripts/fetch-whisper.ps1
```

Pour que les musiques soient jouées par de vrais instruments échantillonnés plutôt que par des
sons de synthèse (30 Mo) :

```powershell
pwsh scripts/fetch-instruments.ps1
```

<details>
<summary><b>Fabriquer l'installeur</b></summary>

<br>

Il est créé dans `target/release/bundle` (`nsis` sous Windows, `dmg` sous macOS, `appimage` et
`deb` sous Linux). Publier une version est décrit dans [docs/RELEASE.md](docs/RELEASE.md).

```powershell
npm run build                                                 # sans whisper
npm run build -- --config src-tauri/tauri.whisper.conf.json   # avec whisper

# avec whisper et les instruments
npm run build -- --config src-tauri/tauri.whisper.conf.json --config src-tauri/tauri.instruments.conf.json
```

</details>

## Connecter Claude

Le plus simple : l'onglet **Claude**, à côté des réglages, si [Claude Code](https://claude.com/claude-code)
est installé. Sinon, cliquez sur **Connecter Claude**, en haut à droite, et copiez la configuration
pour Claude Desktop ou Claude Code. C'est à faire une seule fois. Demandez ensuite, par exemple :

> Regarde mes rushes et fais-en un short de 45 secondes, avec une accroche et des sous-titres.

Quatre modèles de demande sont fournis :

| Modèle | Ce qu'il fait |
| --- | --- |
| `make_short` | Transforme des rushes en short fini |
| `align_voice` | Fait commencer chaque phrase avec la scène qu'elle décrit |
| `cut_silences` | Coupe les silences et referme les trous |
| `long_to_shorts` | Tire plusieurs shorts d'une vidéo longue |

<details>
<summary><b>Les 69 outils MCP</b></summary>

<br>

| Domaine | Outils |
| --- | --- |
| Projet | `list_projects` `create_project` `open_project` `get_project_folder` `get_project` `set_project` `make_shorts` `list_files` `list_media` `import_media` `remove_media` `probe_media` |
| Voir et entendre | `get_frame` `get_frames` `preview_media` `render_preview` `loudness` `analyze_mix` |
| Montage | `add_clip` `duplicate_clip` `remove_clip` `move_clip` `trim_clip` `split_clip` `replace_media` `replace_range` `cut_ranges` `edit_batch` `undo` `redo` |
| Repères | `list_markers` `add_marker` `update_marker` `remove_marker` |
| Pistes | `add_track` `remove_track` `move_track` `set_track` |
| Image | `set_framing` `set_speed` `set_transition` `set_transform` `set_keyframes` `set_effects` `create_scene` `get_scene` `update_scene` `preview_scene` `list_primitives` |
| Texte | `add_text` `update_text` `add_captions` `save_caption_style` `list_caption_styles` `apply_caption_style` |
| Son et voix | `set_audio` `clean_voice` `transcribe` `get_transcript` `fix_transcript` `detect_silences` `find_hesitations` `generate_sound` `set_script` |
| Export et tâches | `export` `set_publish` `get_job` `list_jobs` `cancel_job` |

</details>

### Vous gardez la main

- Le serveur n'écoute que sur `127.0.0.1` et exige un jeton.
- Claude ne voit que le dossier du projet. Pour importer un fichier d'ailleurs, il donne son
  chemin et vous acceptez à chaque fois, même avec « Accepter sans demander ».
- Importer, exporter et changer de projet attendent votre accord, sauf si vous cochez
  « Accepter sans demander ».
- Chaque action apparaît dans le **journal MCP**. **Annuler tout** défait les siennes sans toucher
  aux vôtres.

<img src="docs/images/journal.fr.png" alt="Le journal MCP : la liste des actions de Claude et le bouton « Annuler tout »" width="600">

## Raccourcis

| Touche | Action |
| --- | --- |
| <kbd>Espace</kbd> | Lecture, pause |
| <kbd>S</kbd> | Couper à la tête de lecture |
| <kbd>Suppr</kbd> | Supprimer le clip sélectionné |
| <kbd>←</kbd> <kbd>→</kbd> | Image précédente, image suivante (avec <kbd>Maj</kbd> : de dix en dix) |
| <kbd>Début</kbd> | Revenir au début |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd>, <kbd>Ctrl</kbd> + <kbd>Y</kbd> | Annuler, rétablir |
| <kbd>Ctrl</kbd> + molette | Zoomer sur la timeline |
| Double-clic sur le bord d'un panneau | Revenir à sa taille par défaut |

## Architecture

La timeline n'existe qu'en Rust. L'interface et Claude envoient les mêmes intentions au même
moteur, qui les transforme en commandes annulables.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
  <img src="docs/images/architecture-light.svg" alt="Vous et Claude envoyez des intentions au même moteur Rust, qui met le projet à jour et s’appuie sur ffmpeg et whisper.cpp">
</picture>

| Dossier | Rôle |
| --- | --- |
| [`crates/kadra-core`](crates/kadra-core) | Modèle, édition, historique, rendu |
| [`crates/kadra-mcp`](crates/kadra-mcp) | Serveur MCP |
| [`src-tauri`](src-tauri) | Fenêtre et réglages |
| [`ui`](ui) | Interface |

Le détail et les choix techniques sont dans [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Contribuer

Les idées et les corrections sont bienvenues : ouvrez une
[issue](https://github.com/KGMA74/kadra/issues) ou une pull request. Ce qui est fait et ce qui
reste à faire est dans [docs/TODO.md](docs/TODO.md).

Avant d'envoyer une modification :

```powershell
npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Licence

Kadra est distribué sous licence [MIT](LICENSE).

ffmpeg, téléchargé à part et joint à l'installeur, est sous
[GPL v3](https://www.ffmpeg.org/legal.html). whisper.cpp est sous MIT. Les
instruments viennent de [GeneralUser GS](https://www.schristiancollins.com/generaluser), de
S. Christian Collins.
