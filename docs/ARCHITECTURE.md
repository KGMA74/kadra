# Architecture

État réel du code et choix déjà faits. L'avancement est dans [TODO.md](TODO.md).

## Vue d'ensemble

`kadra-core` ne dépend pas de Tauri. `src-tauri` (UI) et `kadra-mcp`, encore à
écrire, partageront un même `Arc<Engine>`.

- `Engine` (`engine.rs`) détient le projet et publie des `Event` (projet, tâche,
  journal, confirmation) que `src-tauri` relaiera à l'UI.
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

## Vérifier

```powershell
pwsh scripts/fetch-ffmpeg.ps1
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Les tests de `crates/kadra-core/tests` utilisent le vrai ffmpeg et sont ignorés s'il
est absent.
