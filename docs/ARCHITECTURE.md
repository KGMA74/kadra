# Architecture

État réel du code et choix déjà faits. L'avancement est dans [TODO.md](TODO.md).

## Vue d'ensemble

`src-tauri` (fenêtre) et `kadra-mcp` (serveur) partagent un même `Arc<Engine>`.
`kadra-core` ne dépend d'aucun des deux, ni de Tauri.

| Dossier | Rôle |
| --- | --- |
| `crates/kadra-core` | modèle, édition, undo/redo, ffmpeg |
| `crates/kadra-mcp` | serveur MCP : HTTP sur 127.0.0.1, jeton Bearer, outils |
| `src-tauri` | fenêtre, commandes, relais des events, réglages |
| `ui` | Angular : affiche l'état reçu de Rust et envoie des intentions |

- `Engine` (`engine.rs`) détient le projet et publie des `Event` (projet, tâche,
  journal, confirmation) que `src-tauri/src/events.rs` relaie à l'UI.
- UI et MCP envoient un `EditIntent` (`intent.rs`) à `Engine::edit`, qui en fait un
  `EditCommand` (`command.rs`) exécuté par `History`.
- `History::execute` applique, appelle `Project::validate()`, et annule si un
  invariant est violé : les règles sont à un seul endroit (`model.rs`).

## Dossier d'un projet

| Chemin | Contenu |
| --- | --- |
| `.kadra.json` | le projet, écrit de façon atomique, enregistré automatiquement |
| `media/` | copies des fichiers importés depuis l'UI |
| `exports/` | vidéos exportées |
| `.kadra/` | proxies, vignettes, temporaires : régénérable |

## Choix

- **Pas de chevauchement** de clips sur une même piste.
- **Ajouts au modèle de la spec** : `Track.role` (voix/musique, pour le ducking) et
  `MediaItem.thumbnail_path`.
- **Proxies et vignettes hors historique** : ce ne sont pas des éditions.
- **« Annuler tout » (MCP)** s'arrête à la dernière modification de l'utilisateur,
  pour ne pas la perdre ; `UndoMcp.remaining` indique ce qui reste.
- **Rendu** : composition aux dimensions du projet, puis mise à l'échelle avec
  bandes noires ; une source qui n'a pas le bon format est rognée pour remplir.
- **Textes** : leur contenu passe par des fichiers (`textfile=`), jamais par le
  graphe ffmpeg, ce qui évite l'injection de filtres.
- **Fichiers** : le MCP ne sort pas du dossier du projet (`paths.rs`) ; ffmpeg ne lit
  que des fichiers locaux (`-protocol_whitelist`).

## Interface

- `core/backend.ts` est le seul fichier qui parle à Tauri ; `core/store.ts` garde
  l'état dans des signals. Un `project-changed` plus ancien que l'état affiché est
  ignoré (`revision`).
- Pendant un glisser, la timeline ne montre qu'un aperçu : l'édition part au
  relâchement, en une seule commande annulable.
- `core/timeline-math.ts` (aimant, rognage, place libre) est pur et testé ; Rust
  revalide toujours.
- Le glisser depuis la bibliothèque utilise les événements pointeur : Tauri capte
  le glisser-déposer HTML5 pour les fichiers.
- **L'aperçu est approché** : proxies dans des `<video>` recalés à chaque image,
  ducking simulé. L'export fait foi.
- Le protocole `asset` ne donne accès qu'au dossier `.kadra/` du projet ouvert.

## Lancer

```powershell
npm install; npm --prefix ui install
pwsh scripts/fetch-ffmpeg.ps1
npx tauri dev
```

`kadra.exe <dossier>` ouvre ce projet sans changer celui du prochain démarrage.

## Vérifier

```powershell
pwsh scripts/fetch-ffmpeg.ps1
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix ui test -- --watch=false
```

Les tests de `crates/kadra-core/tests` utilisent le vrai ffmpeg et sont ignorés s'il
est absent.
