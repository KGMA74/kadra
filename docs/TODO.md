# TODO

Mis à jour au fur et à mesure. `[x]` = implémenté **et** testé.

## 1. Scaffold
- [x] Workspace Cargo, `kadra-core` (modèle, validation, sauvegarde/chargement)
- [x] Script de téléchargement de ffmpeg (`scripts/fetch-ffmpeg.ps1`)
- [x] `src-tauri` : conf Tauri v2, sidecars (`externalBin`), commandes, relais des events
- [x] Angular : écran unique (thème sombre)

## 2. Médias
- [x] Core : import (copie dans `media/`), ffprobe, proxies 540p, vignettes
- [x] UI : bibliothèque, glisser de la bibliothèque vers la timeline
- [ ] À essayer à la main : dépôt de fichiers depuis l'Explorateur, fenêtres « Importer » et « Ouvrir »

## 3. Timeline et preview
- [x] Timeline canvas (règle, tête de lecture, zoom)
- [x] Preview 9:16 synchronisée (proxies via le protocole `asset`), zones sûres

## 4. Édition
- [x] Core : `EditCommand`, undo/redo, move/trim/split/delete/texte/son/piste
- [x] UI : drag, poignées, magnétisme, raccourcis, inspecteur

## 5. Export
- [x] Core : `filter_complex`, presets, progression, annulation, ducking
- [x] UI : fenêtre d'export et barre de progression
- [x] Contrôle d'un vrai export : images conformes à l'aperçu, ducking mesuré (−15 dB sous la voix)
- [ ] Écoute avec de vraies voix et musiques (mesuré seulement sur des sons de synthèse)

## 6 et 7. MCP
- [x] Core : sandbox des chemins, confirmations, journal, « annuler tout », silences, loudness
- [x] `crates/kadra-mcp` : serveur `rmcp` 3.13 + axum (127.0.0.1, Bearer)
- [x] Outils, ressources, prompts
- [x] UI : journal MCP, écran « Connexion MCP », dialogue de confirmation
- [ ] Connexion depuis Claude Desktop et Claude Code (testé seulement avec un client HTTP)

## 8. Distribution
- [ ] Installeur Windows (`npx tauri build`)

## À décider
- [ ] Le token est régénéré à chaque démarrage (spec) : la config de Claude Desktop est à recopier à chaque lancement. Le garder d'un lancement à l'autre ?
- [ ] Garder `ui/README.md` (README par défaut d'Angular) ?
