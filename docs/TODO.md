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
- [x] Réglage « Accepter sans demander » pour les imports et exports de Claude
- [x] Connexion depuis Claude Code
- [ ] Connexion depuis Claude Desktop

## 8. Distribution
- [x] README, licence MIT, description du dépôt
- [x] Installeur Windows, transcription comprise
- [ ] Essai de l'installeur sur une machine neuve

## 9. Pilotage par l'IA
- [x] Textes lus par Claude en anglais, prompt `make_short`
- [x] Éditions groupées, coupe de passages sur toutes les pistes, réglage des pistes
- [x] Liste des fichiers, planche d'images d'un rush, plusieurs images du montage
- [x] Tâches : liste, attente, annulation
- [x] Jeton MCP conservé d'un lancement à l'autre

## 10. Voix
- [x] Transcription locale, sous-titres automatiques, coupe des silences, repérage des hésitations
- [x] Essai avec le vrai whisper et une voix de synthèse : calage des mots à 0,1 s près
- [x] Essai avec une vraie voix : whisper se trompe sur les noms propres, à relire
- [x] Nettoyage de la voix (bouton « Nettoyer la voix », outil `clean_voice`)

## 11. Cadrage
- [x] Cadrage, zoom fixe ou progressif, vitesse, images fixes

## 12. Habillage
- [x] Textes animés, modèles de style, transitions
- [x] Contrôle d'un vrai export : images conformes à l'aperçu

## 13. Interface
- [x] Aperçu vertical en pleine hauteur, réglages en colonnes
- [x] Formes d'onde et images dans les clips, timecode, barre de défilement
- [x] Nombres réglables en glissant, dossier du projet visible
- [x] Plus de « Connecter Claude » une fois Claude connecté
- [x] Panneaux redimensionnables : médiathèque, aperçu et timeline, gardés d'une session à l'autre

## 14. Montage
- [x] Supprimer un média
- [x] Copier, coller, dupliquer, sélection multiple
- [x] Ajouter, renommer, déplacer et supprimer des pistes
- [x] Cadence (60 i/s) et format du projet
- [x] Une seule fenêtre par projet
- [x] Export par la carte graphique

## 15. Image et son
- [x] Polices au choix
- [x] Position, taille, rotation et opacité d'un clip, animées par images clés
- [x] Effets (couleurs, flou), ombres, nouvelles transitions
- [x] Emojis et mots en couleur
- [x] Volume réglé à l'export

## 16. Ce qui rend Kadra unique
- [x] Monter en modifiant le texte
- [x] Enregistrer sa voix, avec un prompteur
- [x] Bruitages et musiques générés
- [x] Scènes animées créées par Claude
- [x] Discuter avec Claude dans Kadra
- [x] Long vers shorts

## 17. Diffusion
- [x] Interface en anglais : langue du système par défaut, choix dans les réglages du projet
- [x] README en anglais par défaut, version française dans README.fr.md
- [x] Modèles de projets : tutoriel, top 3, avant/après, ou les siens
- [x] Publication sur YouTube et TikTok, assistée : textes à coller, vérifications, pages d'envoi
- [x] Installeur sur GitHub, mises à jour automatiques : release en brouillon sur un tag `v*`, mises à jour signées (docs/RELEASE.md)
- [x] Version Mac et Linux : construite et testée par la CI (macOS Apple Silicon, Ubuntu)

## 18. Retours d'usage de Claude
- [x] Créer, lister et ouvrir des projets ; importer un fichier par son chemin absolu
- [x] Transcription complète et corrigeable : vocabulaire, texte lu, `fix_transcript`
- [x] Remplacer un média ou un passage ; repères de scènes ; sous-titres refaits sur une zone
- [x] `get_project` allégé, pistes muettes signalées avant l'export
- [x] Niveaux du mixage, ducking réglable, aperçu d'un passage, TikTok et Reels, débit
- [x] Styles de sous-titres enregistrés, sous-titres qui évitent ce qui est à l'écran
- [x] Afrobeat, amapiano, coupé-décalé, joués par des instruments échantillonnés
- [x] whisper et les instruments dans les installeurs des trois systèmes
- [ ] Essayer un installeur macOS et Linux avec whisper

## 19. Retours du 12 décembre
- [ ] Générateur de scènes natif : carte, écran de téléphone, liste de points (ne plus dépendre d'un script externe)
- [x] `replace_range` en ripple : raccourcir la musique avec un fondu (`trim_music`) et renvoyer la liste des clips touchés (bruitages décalés ou coupés)
- [x] `fix_transcript` : normaliser la ponctuation (« ? » orphelin, majuscules en milieu de phrase)
- [x] FPS du projet : indiquer d'où vient la valeur dans `get_project` et permettre de la fixer avec `set_project`
- [ ] `import_media` : une seule approbation pour plusieurs fichiers hors dossier projet
- [ ] `remove_media` : option pour supprimer aussi le fichier du dossier
- [ ] Écart `list_markers` / `get_project` : 6 repères affichés au lieu de 7 juste après l'ajout
- [ ] Écouter la musique afrobeat générée et décider si elle sonne assez naturelle (les autres aussi : équilibrées par la mesure seulement)

### Réduire les tokens consommés par l'IA
- [ ] `analyze_mix` : option `summary_only: true` (marge et passages masqués seulement) ou tableaux à pas de 2 s ; ~2 000 tokens par appel pour trois tableaux de 105 valeurs
- [ ] `get_transcript` : format compact (texte avec index par phrase) au lieu d'un objet JSON par mot ; ~3 000 tokens pour 148 mots
- [ ] `get_project` : mode `fields: "captions_text"` qui ne renvoie que les textes et les temps des sous-titres ; ~4 000 à 5 000 tokens en mode complet

## À décider
- [ ] Garder `ui/README.md` (README par défaut d'Angular) ?
