# TODO

Mis à jour au fur et à mesure. `[x]` = implémenté **et** testé.

## 1. Scaffold
- [x] Workspace Cargo, `kadra-core` (modèle, validation, sauvegarde/chargement)
- [x] Script de téléchargement de ffmpeg (`scripts/fetch-ffmpeg.ps1`)
- [ ] `src-tauri` : conf Tauri v2, sidecars (`externalBin`), commandes, relais des events
- [ ] Angular : remplacer la page d'exemple par l'écran unique (thème sombre)

## 2. Médias
- [x] Core : import (copie dans `media/`), ffprobe, proxies 540p, vignettes
- [ ] UI : bibliothèque, glisser-déposer de fichiers

## 3. Timeline et preview
- [ ] Timeline canvas (règle, tête de lecture, zoom)
- [ ] Preview 9:16 synchronisée (proxies via le protocole `asset`), zones sûres

## 4. Édition
- [x] Core : `EditCommand`, undo/redo, move/trim/split/delete/texte/son/piste
- [ ] UI : drag, poignées, magnétisme, raccourcis, inspecteur

## 5. Export
- [x] Core : `filter_complex`, presets, progression, annulation, ducking
- [ ] UI : fenêtre d'export et barre de progression
- [ ] Contrôle visuel et auditif d'un vrai export (seuls dimensions, durée, cadence et présence du son sont testées)

## 6 et 7. MCP
- [x] Core : sandbox des chemins, confirmations, journal, « annuler tout », silences, loudness
- [ ] `crates/kadra-mcp` : serveur `rmcp` 3.13 + axum (127.0.0.1, Bearer)
- [ ] Outils, ressources, prompts
- [ ] UI : journal MCP, écran « Connexion MCP », dialogue de confirmation

## À décider
- [ ] Le token est régénéré à chaque démarrage (spec) : la config de Claude Desktop est à recopier à chaque lancement. Le garder d'un lancement à l'autre ?
- [ ] Garder `ui/README.md` (README par défaut d'Angular) ?
