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
- [x] Masquer une piste photo ou vidéo avec le bouton œil : ses images disparaissent de l'aperçu et de l'export, son son reste (`set_track hidden`)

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
- [x] Générateur de scènes natif : carte, écran de téléphone, liste de points (ne plus dépendre d'un script externe) : détaillé en section 20
- [x] `replace_range` en ripple : raccourcir la musique avec un fondu (`trim_music`) et renvoyer la liste des clips touchés (bruitages décalés ou coupés)
- [x] `fix_transcript` : normaliser la ponctuation (« ? » orphelin, majuscules en milieu de phrase)
- [x] FPS du projet : indiquer d'où vient la valeur dans `get_project` et permettre de la fixer avec `set_project`
- [x] `import_media` : une seule approbation pour plusieurs fichiers hors dossier projet
- [x] `remove_media` : option pour supprimer aussi le fichier du dossier
- [x] Écart `list_markers` / `get_project` : 6 repères affichés au lieu de 7 juste après l'ajout
- [ ] Écouter la musique afrobeat générée et décider si elle sonne assez naturelle (les autres aussi : équilibrées par la mesure seulement)

### Réduire les tokens consommés par l'IA
- [x] `analyze_mix` : option `summary_only: true` (marge et passages masqués seulement) ou tableaux à pas de 2 s ; ~2 000 tokens par appel pour trois tableaux de 105 valeurs
- [x] `get_transcript` : format compact (texte avec index par phrase) au lieu d'un objet JSON par mot ; ~3 000 tokens pour 148 mots
- [x] `get_project` : mode `fields: "captions_text"` qui ne renvoie que les textes et les temps des sous-titres ; ~4 000 à 5 000 tokens en mode complet

## 20. Moteur de scènes
Une scène est un arbre d'éléments décrit en JSON. Rien de propre à une marque dans le code : textes, couleurs et polices viennent du JSON et du thème.

### Moteur 2D
- [x] Thème réutilisable : polices, couleurs nommées, fond, carte, arrondis ; enregistré sous son nom
- [x] Fond transparent par défaut (la scène se pose sur le montage), fond du thème ou uni au choix, fondu de sortie de 0,22 s
- [x] Animations nommées, avec `delay` et `speed` : `fade_in`, `pop`, `slide_in`, `shake`, `float`, `pulse`, `stamp`, `rotate_in`, `draw_line`, `type_fill`
- [x] Mise en page : `stack`, `grid`, `free`, conteneurs imbriqués, en 9:16 comme en 16:9
- [x] Primitives simples : `text`, `line`, `chip`, `badge`, `button`, `stamp`, `card`
- [x] Téléphone et ses écrans successifs : `phone`, `field`, `option`, `list_row`, `panel`, `success`
- [x] Déclencheurs : `at` en secondes ou sur un mot de la voix, avec `offset`
- [x] Outils MCP : `create_scene` avec `start` et `theme`, `list_primitives`, images de contrôle d'une scène

### Interface
- [x] Fenêtre « Scène » : huit modèles à remplir, couleurs ou thème enregistré, mot déclencheur, aperçu animé
- [x] Modifier une scène déjà posée : sa description reste avec le média, la fenêtre la rouvre (ses champs, ou ses textes si Claude l'a composée), `get_scene` et `update_scene`

### 3D, niveau 1 : un élément plat mis en perspective (`transform3d`)
- [x] Homographie, copie inverse bilinéaire, bords lissés, alpha prémultiplié
- [x] Face arrière (`back`, `card_back`) lisible, ombre qui suit l'inclinaison
- [x] Animations `flip`, `tilt`, `swing_in`, `orbit`, `push_in`, `follow_pointer`, déclenchées aussi sur un mot
- [x] Reflet qui glisse sur la carte, léger flou de mouvement pendant un `flip`
- [x] Objectif : moins de 2 s de calcul par seconde de vidéo à 60 i/s, sans bords crénelés ni scintillement

### 3D, niveau 2 : objets en volume (`wgpu`, hors écran)
- [x] Plan texturé rendu hors écran (MSAA 4x, fond transparent), composé avec le 2D ; sur une carte Intel intégrée, 0,5 à 1,1 s de calcul par seconde de vidéo à 30 i/s, 0,8 à 1,7 s à 60 i/s
- [x] `card3d` avec épaisseur, éclairage Blinn-Phong, ombre au sol, caméra
- [x] `phone3d`, `coin`, `plane` ; caméra animée (`dolly`, `orbit`, `pan`)
- [x] Repli logiciel sans carte graphique (Windows : environ 4 s par seconde de vidéo), sinon message clair qui renvoie à `transform3d`
- [x] Texte extrudé (`extrude_text`)
- [x] `scene3d` : plusieurs objets devant la même caméra, qui se cachent et posent leur ombre sur le même sol
- [ ] Essayer les objets en volume sur macOS et Linux

### 3D, niveau 3 : n'importe quel objet, décrit par Claude
- [x] `mesh` : points et triangles calculés, vus des deux côtés, arêtes douces lissées
- [x] `box`, `sphere`, `cylinder`, `cone`, `torus`, `lathe` (profil qui tourne)
- [x] `sweep` : profil le long d'un chemin ; `draw_along` le construit, `follow_path` le parcourt
- [x] `extrude` : logo en volume depuis un SVG, chaque tracé avec sa couleur
- [x] `object` : plusieurs formes assemblées qui bougent ensemble
- [x] Matières `plastic`, `glass`, `metal`, `matte` et `light` (un point qui luit)
- [x] `image` : vraies images du projet, à plat, sur un panneau, ou à la place du nom d'une carte (`logo`)
- [ ] Arêtes adoucies sur les tracés extrudés
- [ ] Importer un fichier `.glb`, si une forme décrite ne suffit pas un jour

## 21. Dans l'interface aussi
Ce que seul Claude pouvait faire par le MCP.
- [x] Corriger des mots dans les paroles, partout si besoin ; les sous-titres concernés suivent
- [x] Transcrire avec des noms propres (retenus), une langue ou le texte lu
- [x] Styles de sous-titres enregistrés, la même allure pour tous, place libre à l'écran
- [x] Refaire les sous-titres d'une scène ou de ceux choisis, sans toucher aux autres
- [x] Remplacer le média d'un clip, ou l'image d'une scène
- [x] Retirer un média et mettre son fichier à la corbeille
- [x] Vérifier le mixage : niveaux, passages où la musique couvre la voix
- [x] Débit de l'export

## 22. Qualité pro
Règles de goût vérifiées par du code ; chaque règle d'un skill cite sa source.

### Skills servis par le serveur MCP
- [x] Six skills (direction, mouvement, typo et couleurs, sous-titres, son, vérification), `SOURCES.md` et `CHANGELOG.md`, servis en `skill://kadra/…`
- [x] Chiffres vérifiés dans les sources le 17 décembre (durées M3 corrigées) ; restent à lire : la vitesse de lecture du guide Netflix français (page hors ligne) et le −1 dBTP
- [x] Surcharge locale dans le dossier de données, signalée par `get_project`
- [x] Consigne du serveur et `make_short` : lire les skills, finir par la vérification
- [x] Exemples de scènes : une entrée par élément, une emphase par scène

### Affiner les skills
- [x] `propose_skill_change` : n'écrit que `PROPOSALS.md` ; refuse une règle `standard`, une source inconnue ou un niveau trop haut, et ce que l'utilisateur a déjà refusé
- [x] Onglet « Skills » : mesure sur le banc d'essai (`<données>/bench/`), avant et après, puis Accepter ou Refuser avec la raison
- [x] Acceptée : surcharge du skill, version semver, `CHANGELOG.md` avec les notes du banc, seuil de `review_edit` dans `limits.json`
- [x] Trois changements au plus avant « Exporter mes skills », qui écrit un patch à reverser dans le dépôt
- [ ] Statistiques de rétention saisies dans `set_publish`, pour faire passer une règle `heuristic` en `reference`

### `review_edit`
- [x] `review_edit` : 14 contrôles (scènes, polices, couleurs, taille, zones sûres, contraste mesuré sur l'image, chevauchements, rythme, volume, voix couverte, clics), note sur 100, erreurs et avertissements
- [x] Bouton « Vérifier le montage » dans la fenêtre d'export : un clic sur un problème mène au passage
- [x] Textes 2D des piles, grilles et rangées au repos, zones sûres et chevauchement avec les sous-titres
- [x] Rangées de largeurs variables avec espacement et retour automatique
- [x] Profil de mouvement sur proxy et intentions sur plages (A2, A4)
- [x] Dimensions automatiques des plaques et cartes (C1)

### Mouvement
- [x] Courbes `expo_out`, `spring`, `cubic_bezier`, `emphasized_decelerate` (entrées, 0,35 s) et `emphasized_accelerate` (sorties, 0,25 s) ; option `easing` des animations nommées
- [x] Images clés des clips : `expo_out` et `cubic_bezier`, jusque dans ffmpeg (morceaux droits) et l'aperçu
- [x] Décalage automatique des entrées dans les piles et les grilles (0,08 s, `stagger`, 0 l'annule)
- [x] Sorties nommées `fade_out`, `slide_out`, `scale_out`, `wipe_out`, à `at` ou au `until` de l'élément ; une seule par élément (`review_edit`)
- [x] Flou de mouvement 2D : 4 à 6 instants, obturateur à 180°, `motion_blur: false` ; +10 % de dessin sur les scènes d'exemple
- [x] Glissé de 100 px par défaut, comme le veut le skill motion (40 à 120)

### Presets
- [x] Gabarits `title_reveal`, `lower_third`, `stat_counter`, `list_build`, `quote_card`, `compare`, `cta_end`, listés par `list_primitives` sous `presets`
- [x] Chacun tient dans les zones sûres en 9:16 et en 16:9 (tracé en instantané) ; un montage fait de gabarits n'a aucune erreur de `review_edit`, qui les juge dépliés

### Finition
- [x] Finition par projet (`set_project finish`), facultative et désactivée à la création par MCP : push-in 1,00 → 1,04 des plans de plus de 2 s sans images clés, punch-in sur `punch_words` (1,10 en 120 ms, retour en 300 ms), grain 0,03, vignettage 0,15
- [x] Whooshs à −20 dB sur une piste « SFX », à chaque transition et entrée de scène, refaits à chaque `set_project finish` ; la voix reste au moins 12 dB au-dessus (`analyze_mix`)
- [x] Réglage de la finition dans l'inspecteur du projet (case, push-in, whooshs, grain, vignettage, mots à punch) ; la commande `set_finish` refait les whooshs
- [x] `review_edit` signale les transitions et entrées de scène sans leur whoosh (`whoosh_off`) : on les refait par `set_project finish`, sans écraser à chaque modification ceux qu'on a retouchés
- [x] `review_edit` compte le push-in de la finition comme du mouvement ; un whoosh rogné au début a un fondu
- [x] Grain et vignettage sur les images filmées seulement, posés avant le premier texte ou la première scène ; un texte sombre tout en bas garde pourtant moins de contraste, car le fond s'assombrit derrière lui

### Acceptation
- [x] Crête vraie sous −1 dBTP : limiteur d'export suréchantillonné 4 fois, à −2,5 dBFS (l'AAC ajoute jusqu'à 1 dB entre les échantillons)
- [x] Banc `tests/acceptance.rs` (ignoré, `KADRA_ACCEPT`) : 8 projets réels exportés à −14,1 … −14,8 LUFS et −1,2 … −2,3 dBTP, avec ou sans finition
- [ ] Relire le corpus avec les nouvelles sévérités et vérifier à l’image les zones présumées et à l’oreille les marges faibles.
- [x] Fausses alertes corrigées : taille des textes de scène donnée en fraction de la largeur (lue en px), contraste d'une scène jugé sur la couleur de chaque texte et non sur celle du thème ; le banc relit les thèmes enregistrés (`KADRA_ACCEPT_SETTINGS`), sans quoi les scènes passaient pour des plans fixes
- [x] `KADRA_ACCEPT_REVIEW_ONLY` : la vérification seule des projets, en une minute

## À décider
- [ ] Garder `ui/README.md` (README par défaut d'Angular) ?

## Lot 0 et suite

- [x] A3 et D2. Réserver les erreurs aux défauts mesurés, rendre la finition facultative à la création MCP.
- [x] A1. Protéger les retouches et les copies, proposer la reprise explicite par identifiant.
- [x] Afficher le nombre de projets du banc et les mesures manquantes.
- [x] Lot 1. Fondus sonores, essai de relâchement, largeur des scènes et sous-titres.
- [x] Lot 2. Destination, cadre, seuils communs, consignes MCP et cadence par genre.
- [x] C1 — estimation du masquage du texte de plaque par un objet 3D plus proche de la caméra.
  Cas du VPS avec et sans l’objet (VALIDATION, C2).
- [ ] Vérifier les coupes sur le corpus, les masquages en mouvement et les polices système.

## Lot 4 — Défauts constatés sur projets réels

- [x] Filtrer AbruptCut par RMS et crête du côté conservé, mettre les mesures en
  cache et signaler les contrôles sans mesure.
- [x] Recalibrer A2 sur les quatre projets et tester le bruit léger sur plan fixe.
  Mesures, seuils et limites dans VALIDATION.md.

## Lot 5 — D-9

- [x] Le rythme compte les mouvements de caméra, les animations minutées et la
  frappe d'un texte comme du mouvement.
- [x] Le masquage d'un texte de plaque ne compte que s'il dure : objet qui passe
  devant toléré, texte coupé plus de 1,5 s signalé.
- [x] Un texte posé sur le fond plein d'un groupe voisin doit y tenir, quand les
  deux sont à l'écran en même temps.
- [x] Le message d'une piste vidéo muette dit ce qui manque vraiment à l'export.
- [x] edit_batch garde les repères, le script et la publication qu'il ajoute.
- [x] Les clips modifiés par Claude s'allument dans la timeline (halo, étiquette
  « Claude ») et un seul message par appel annonce l'action.
