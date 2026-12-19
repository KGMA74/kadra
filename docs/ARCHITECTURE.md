# Architecture

État réel du code et choix déjà faits. L'avancement est dans [TODO.md](TODO.md).

## Vue d'ensemble

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/architecture-dark.svg">
  <img src="images/architecture-light.svg" alt="Vous et Claude envoyez des intentions au même moteur Rust, qui met le projet à jour et s’appuie sur ffmpeg et whisper.cpp">
</picture>

`src-tauri` (fenêtre) et `kadra-mcp` (serveur) partagent un même `Arc<Engine>`.
`kadra-core` ne dépend d'aucun des deux, ni de Tauri.

| Dossier | Rôle |
| --- | --- |
| `crates/kadra-core` | modèle, édition, undo/redo, ffmpeg |
| `crates/kadra-mcp` | serveur MCP : HTTP sur 127.0.0.1, jeton Bearer, outils |
| `src-tauri` | fenêtre, commandes, relais des events, réglages |
| `ui` | Angular : affiche l'état reçu de Rust et envoie des intentions |

- `Engine` (`engine.rs` et `engine/` : médias, voix, sorties, Claude) détient le projet et publie des `Event` (projet, tâche,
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
- **Ajouts au modèle de la spec** : `Track.role` (voix, musique, sous-titres), vitesse,
  cadrage et transition des clips, animation des textes, images fixes, vignettes. Un
  ancien projet se relit : tous ont une valeur par défaut.
- **Durée d'un clip** = (`out_point` − `in_point`) / `speed`. Tout passe par
  `Clip::time_of` et `Clip::source_at`.
- **Éditions groupées** (`Batch`, `CutRanges`) : une seule entrée d'historique, et seul
  l'état final doit être valide.
- **Transitions** : le clip entrant passe par-dessus le précédent, prolongé d'autant ;
  les clips ne se chevauchent donc toujours pas sur la timeline.
- **Proxies et vignettes hors historique** : ce ne sont pas des éditions.
- **« Annuler tout » (MCP)** s'arrête à la dernière modification de l'utilisateur,
  pour ne pas la perdre ; `UndoMcp.remaining` indique ce qui reste.
- **Rendu** : composition aux dimensions du projet, puis mise à l'échelle avec
  bandes noires ; une source qui n'a pas le bon format est rognée pour remplir.
- **Textes** : leur contenu passe par des fichiers (`textfile=`), jamais par le
  graphe ffmpeg, ce qui évite l'injection de filtres. Les textes animés passent par un
  fichier ASS (`render/ass.rs`), où les balises de l'utilisateur sont neutralisées.
- **Transcription** (`transcribe.rs`) : whisper.cpp, cherché dans `whisper/` à côté des
  sidecars et facultatif. Les paroles vont dans `.kadra/transcripts/`, hors du projet. Le son
  est coupé aux pauses en passages de 25 s au plus : d'un bloc, whisper saute parfois des
  phrases entières. Un texte fourni est calé mot à mot sur ce qui est entendu (`align.rs`).
- **Ducking** : un compresseur piloté par la voix. Avec `Track.duck_db`, il coupe presque
  tout et se mélange au son d'origine, pour que la baisse demandée soit celle qu'on entend.
- **Sous-titres sans gêne** (`render/room.rs`) : `avoid_overlap` cherche, sur quelques images,
  la hauteur où il y a le moins de contours nets, donc de texte déjà à l'écran. Les visages ne
  sont pas reconnus.
- **Musiques** (`synth/`) : chaque style écrit des notes, jouées par une banque
  d'échantillons (`instruments/`, facultative) ou, à défaut, par des sons de synthèse, au même
  niveau : l'équilibre ne s'écrit qu'une fois.
- **Repères** (`Project.markers`) : ils nomment les scènes et suivent les coupes.
- **Nettoyage de la voix** (`denoise.rs`) : le bruit est retiré en Rust, puis ffmpeg règle
  le timbre et le niveau. Le résultat est un nouveau média de même durée, qui remplace
  l'original dans les clips : rien à recalculer au rendu, et une seule annulation.
- **Jeton MCP** : gardé dans les réglages d'un lancement à l'autre, pour ne pas avoir à
  reconnecter Claude ; « Nouveau jeton » le remplace aussitôt.
- **Port MCP occupé** : le serveur réessaie toutes les deux secondes (`mcp::retry`), car une
  fenêtre de Kadra qui se ferme garde le port un moment.
- **Claude n'annule que ses propres modifications** (`Engine::undo_own`).
- **Confirmations** : l'utilisateur peut s'en passer (« Accepter sans demander »). Ce
  réglage n'est accessible que depuis l'UI, jamais par un outil MCP.
- **Fichiers** : le MCP ne sort pas du dossier du projet (`paths.rs`), sauf pour importer un
  fichier d'un disque local, copié dans le projet après un accord demandé à chaque fois, même
  avec « Accepter sans demander ». ffmpeg ne lit que des fichiers locaux
  (`-protocol_whitelist`).
- **Pistes vidéo masquées** (`Track.hidden`) : le bouton œil retire les images de l'aperçu et
  de l'export, le son reste. `muted` garde son sens (le son, ou les textes d'une piste de
  texte), pour que les anciens projets se relisent sans changement.
- **Skills** (`crates/kadra-mcp/skills/`) : les règles de goût lues par Claude (direction,
  mouvement, typo et couleurs, sous-titres, son, vérification), servies comme ressources
  `skill://kadra/<nom>/SKILL.md`. Chaque règle cite une source de `SOURCES.md` et un niveau
  (`standard`, `reference`, `heuristic`), contrôlés par des tests. Un fichier
  `skills/<nom>/SKILL.md` du dossier de données remplace la version embarquée, relu à chaque
  lecture : on affine les règles sans republier l'application. `get_project` le signale.
- **Affiner les skills** (`kadra-mcp/src/skills/proposals.rs`, onglet « Skills ») : Claude propose
  (`propose_skill_change`), l'utilisateur mesure la proposition sur le banc d'essai (projets
  de référence relus sans rendu, `Engine::bench`) puis décide. Les seuils de `review_edit`
  (`review::Limits`) qu'une règle change vont dans `skills/limits.json`. Tout est dans
  `PROPOSALS.md`, lisible à la main ; trois changements au plus entre deux exports.
- **Mouvement des scènes** (`easing.rs`, `scene/motion.rs`, `scene/blur.rs`) : les courbes sont
  partagées par les images clés des clips et les animations des scènes ; ffmpeg ne résout pas
  une Bézier, on la découpe en 12 morceaux droits. Les piles et les grilles décalent les entrées
  de leurs éléments (`stagger`). Le flou de mouvement mesure ce qui bouge pendant la pose et ne
  mélange plusieurs instants que si ça se voit (plus de 3 px) ; les objets en volume gardent leur
  propre flou.
- **Finition** (`model/finish.rs`, `render/graph/finish.rs`, `engine/finish.rs`) : réglée dans
  `ProjectSettings`, donc annulable. Le push-in et le punch-in grossissent les clips des pistes
  principales (pas les scènes ni les clips posés par-dessus) ; la règle est `Finish::pushes`,
  partagée par le rendu et `review_edit`. Le grain et le vignettage passent sur les images
  filmées, juste avant le premier texte ou la première scène (`Builder::grade_footage`). Les instants des mots à punch sont trouvés dans la
  transcription juste avant le rendu (`Engine::for_render`). Les whooshs sont des clips de la
  piste « SFX », refaits par `sync_whooshes` (`set_project finish`, `set_finish` dans
  l'interface) : on peut les couper ou les déplacer, et `review_edit` signale ceux qui ne suivent
  plus les coupes. L'export limite les crêtes sur un son suréchantillonné 4 fois, à −2,5 dBFS,
  pour rester sous −1 dBTP après l'AAC.
- **Gabarits** (`scene/presets.rs`) : un gabarit se déplie en groupe d'éléments simples à la
  lecture de la scène ; les réglages de tout élément restent sur le groupe. `review_edit` juge
  la scène dépliée (`scene::unfolded`), donc avec les vraies tailles de texte.
- **Vérification** (`review.rs`, `engine/review.rs`) : `review_edit` juge le montage sur ce que
  les skills demandent et que du code peut contrôler. Les contrôles sont purs ; le moteur
  leur fournit les scènes relues depuis leur description, les mots de la voix, le mixage, le
  volume mesuré avant sa mise au niveau de l'export, et la luminance de l'image sous chaque
  texte sans contour (textes cachés, 8 images au plus). Une erreur coûte 12 points, un
  avertissement 4, trois fois au plus par code.
- **Modèles** (`template.rs`) : trois livrés dans le code, ceux de l'utilisateur dans le
  dossier de l'application ; un modèle garde pistes et textes, jamais les médias.
- **Publication** : titre, description et hashtags sont dans le projet (`Project.publish`),
  modifiables par l'UI et par `set_publish`. Kadra n'envoie rien lui-même : il ouvre la page
  d'envoi de YouTube ou de TikTok, et seulement celles-là (`open_publish_site`).
- **Mises à jour** (`src-tauri/src/update.rs`) : `tauri-plugin-updater` lit `latest.json` de
  la dernière release, signé avec la clé de `tauri.conf.json`. Les versions de développement
  ne cherchent rien. Le projet est enregistré avant l'installation. Comme le plugin compile
  reqwest sans fournisseur de chiffrement, `main` installe celui de `ring`.
- **Démarrage** (`src-tauri/src/splash.rs`, Windows seulement) : une petite fenêtre Win32
  s'affiche pendant que WebView2 démarre ; la fenêtre principale, cachée, apparaît quand
  sa page est chargée.

## Interface

- `core/backend.ts` est le seul fichier qui parle à Tauri ; `core/store.ts` garde
  l'état dans des signals. Un `project-changed` plus ancien que l'état affiché est
  ignoré (`revision`).
- Pendant un glisser, la timeline ne montre qu'un aperçu : l'édition part au
  relâchement, en une seule commande annulable.
- **Disposition** : la vidéo est verticale, l'aperçu prend donc toute la hauteur à droite ;
  les réglages se rangent en colonnes au-dessus de la timeline. Trois séparateurs
  (`splitter.ts`) changent la largeur de la médiathèque et de l'aperçu, et la hauteur de la
  timeline ; `core/layout.ts` garde ces tailles dans `localStorage`.
- **Couleurs** : gris neutres, pour ne pas fausser celles de la vidéo, et un seul accent
  (`--accent`) pour ce qui est sélectionné ou actif. Les clips ont une couleur par nature.
- **Dessin des clips** : `Engine::waveform` et `Engine::filmstrip` calculent formes d'onde et
  images une fois, dans `.kadra/` ; `core/clip-art.ts` les demande au premier dessin.
- `core/number-field.ts` : un nombre se fait glisser de côté ou se saisit. Une seule
  modification part au relâchement.
- `core/timeline-math.ts` (aimant, rognage, place libre) est pur et testé ; Rust
  revalide toujours.
- Le glisser depuis la bibliothèque utilise les événements pointeur : Tauri capte
  le glisser-déposer HTML5 pour les fichiers.
- **L'aperçu est approché** : proxies dans des `<video>` recalés à chaque image, cadrage,
  transitions et animations refaits en CSS, ducking simulé. L'export fait foi.
- Le protocole `asset` ne donne accès qu'au dossier `.kadra/` du projet ouvert.

## Lancer

```sh
npm install; npm --prefix ui install
pwsh scripts/fetch-ffmpeg.ps1   # Windows
bash scripts/fetch-ffmpeg.sh    # macOS, Linux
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

La CI (`.github/workflows/ci.yml`) fait la même chose sous Windows, macOS et Linux à chaque
push. Les installeurs ne sont construits que pour un tag `v*` (`release.yml`, voir
[RELEASE.md](RELEASE.md)).

## Revue et finition depuis le lot 0

Les projets créés par MCP partent avec `finish: null`. La lecture conserve la valeur enregistrée. La création locale par `storage::load_or_create` garde son réglage.

La finition pose directement des commandes `AddClip` avec `generated_by: "finish_whoosh"`. La copie efface ce champ facultatif. Une intention ciblée groupe le détachement et la commande, même dans un lot. Une coupe détache donc les deux fragments. Les modifications de plage gardent la provenance. La synchronisation regroupe retraits et insertions dans un historique annulable. Avec `set_project finish`, `reclaim_whooshes` liste les anciens identifiants SFX autorisés et `reclaimed_whooshes` les restitue. Aucune migration au chargement.

Les niveaux de sources des skills qualifient les règles. Les erreurs couvrent le contraste mesuré, le niveau sonore hors limite et les débordements de scène confirmés. Chaque code coûte au plus trois fois sa pénalité (12 par erreur, 4 par avertissement). Les contrôles absents ne coûtent rien et figurent dans `unverified`. Le nombre de lignes renvoyées par `Engine::bench` compte les projets lisibles. Le banc applique les règles statiques sans rendu ni mesure audio.

## Son et largeur des textes (lot 1)

`Clip::audio_edges` donne à la revue et au graphe les mêmes durées. Chaque bord
audio_fade_in ou audio_fade_out accepte automatic, disabled ou un objet manual en secondes.
Un champ absent conserve le fondu commun. Un nouveau clip utilise automatic, qui respecte
un fondu commun existant et adoucit les coupes internes de 20 ms au plus. La continuité
de source et les transitions excluent cette correction. La détection repose sur les bornes,
sans analyse du silence. L’image continue à lire fade_in et fade_out.
Le projet porte duck_release_ms, commun aux deux variantes du compresseur.
Les commandes set_audio et set_project passent par les intentions et l’historique.

La revue utilise les avances de glyphes du dessin. Dans un groupe libre, elle associe le
texte à la dernière plaque dessinée sous son point d’ancrage. La position et l’alignement
déterminent les marges disponibles. Sur une face Board, les fractions se rapportent à la
plaque. La revue déduit le biseau du maillage et compare aussi le tracé des glyphes
aux limites verticales de la face. Les cartes bancaires ajustent leurs propres champs par Ink::fit.
Les sous-titres gardent une boîte de hauteur approximative et une largeur estimée si
la police manque. Aucun changement de lignes n’est écrit dans le projet.

## Destination et consignes de revue (lot 2)

`set_publish` passe par la commande annulable SetPublish. Le champ facultatif
`publish.destination` se retire par une chaîne vide. Les noms sont normalisés en minuscules.
Seuls `shorts`, `tiktok` et `reels` activent les zones présumées. Sans destination, le portrait
les active. `web` les désactive même en portrait. OutsideSafeZone reste un avertissement.
TextOutsideFrame est une erreur indépendante du support. La revue utilise les contours
centrés des polices livrées et la position de l'ancre, sans simuler les mouvements de libass.

Les valeurs de référence sont dans `review/defaults.rs`. Les surcharges de `skills/limits.json`
alimentent la revue, l'analyse du mixage et les consignes initiales.
`get_project.review_settings` expose le schéma 1, les dimensions, la destination et `limits`.
Comparer `version` entre lectures, même si la révision de montage reste stable. Ce jeton opaque
dépend du contenu et peut aussi changer entre versions du serveur.

Le commentaire `<!-- rule:typo-color-4 -->` donne la clé à fournir dans le champ `rule`
de `propose_skill_change`. Une citation reste acceptée. `skills/legacy.json` conserve les
formulations remplacées. Le patch exporte aussi les changements de valeurs par défaut.

### Placement des textes 2D

Dans `scene/draw.rs`, `group_places` centre les enfants et applique l’ancrage de la première
rangée. Le dessin et la revue partagent ce calcul. Avec `layout: row`, chaque ligne est
centrée séparément. Le retour se fait à la largeur du cadre sauf si `wrap: false`.
Le même `gap` sépare les éléments et les lignes. La hauteur de ligne est celle du plus
grand enfant. La revue transforme les rectangles au repos dans le repère du cadre et
les réutilise pour les sous-titres et les zones sûres. Elle ne simule pas les animations.

### Repères de plage et revue

Un repère conserve son identifiant et son instant. Sa fin facultative est exclusive.
Les commandes de coupe et de remplacement transforment les deux bornes comme les repères
ponctuels. L’historique restaure aussi les plages supprimées. La validation limite
`accepts` aux suggestions éditoriales et exige une plage motivée. La revue découpe
les avertissements datés aux bornes. Seules les portions extérieures restent dans la note.
Les portions acceptées figurent dans `intentional`.

### Texte en volume

Le dessin mesure les enfants texte directs dans le repère de la face. Les dimensions
omises du plan gardent les minima de 700 et 440. La carte automatique réserve la largeur
des libellés de la maquette de référence. Les contraintes explicites restent inchangées.
Pour les scènes 3D, la revue reprend les poses et la caméra du dessin. Elle intersecte
les segments entre le texte et la caméra avec les boîtes orientées des autres objets.
Cette estimation CPU produit un avertissement `scene_text_occluded` non dérogeable.

### Mouvement du média

Le moteur analyse chaque proxy vidéo utilisé sur une piste visible, hors images fixes
et scènes générées. FFmpeg fournit quatre images de luminance à 64 × 36 par seconde.
Les différences entre images successives donnent trois états, fixe, mobile ou inconnu.
Le cache `.kadra/motion/<uuid>.json` porte une version et les chemins, tailles et dates
de modification de la source et du proxy. La revue convertit les intervalles du média
en temps du montage avec les bornes du clip et sa vitesse. Les intervalles inconnus
interrompent les passages fixes. Sans mesure, `source_motion` figure dans `unverified`.

## Lot 4 — Revue des coupes et des plans fixes

Le moteur partage avec la revue la sélection des bords audio discontinus sans
fondu suffisant. FFmpeg décode 20 ms de chaque côté en stéréo 48 kHz dans le
temps source. Le cache .kadra/audio-edges/<uuid>-<bits du temps>.json contient
les deux couples RMS/crête et une signature versionnée (chemin, taille, date).
Seul le côté conservé décide du risque, après une entrée ou avant une sortie.
Une mesure manquante conserve l’alerte structurelle et place audio_edges dans
unverified. Sans bord candidat, le contrôle structurel suffit.

Le cache de mouvement passe à v2 pour recalculer les états. Sur 2 304 pixels,
Still accepte au plus 8 écarts ≥ 8 et une somme ≤ 400. Moving commence à 14
écarts ou une somme de 600. Entre ces bornes, Unknown interrompt le plan fixe.

## Lot 5 — Revue des scènes et actions de Claude

build_batch applique chaque action à un brouillon pour valider l'ensemble, puis
défait ces actions sur le brouillon avant de les rejouer sur le projet. Sans ce
retour, les commandes qui échangent leur valeur (repères, script, publication)
rendaient l'ancienne valeur au projet.

Le rythme ajoute aux plans animés les mouvements de caméra d'une scène 3D (orbite
avec vitesse ou amplitude, panoramique, travelling), les animations minutées et
les entrées Type et Draw, bornés par la présence de l'élément.

Le masquage échantillonne chaque scène 3D tous les 0,25 s et garde la part de
chaque texte de plaque cachée par un objet plus proche. Un texte est signalé si
au moins 4 % de ses points restent cachés pendant 1,5 s d'affilée.

Le débordement compare aussi un texte aux rectangles pleins rangés dans un groupe
libre voisin, à l'échelle 1, sans rotation ni 3D. Les présences (at + delay,
until, héritées du groupe) doivent se croiser.

Le journal MCP porte les clips nommés par la réponse d'une modification
(clip_id, clip_ids). L'interface en garde la dernière liste : halo à la couleur de
Claude qui s'éteint en 2,2 s, fixe si l'utilisateur réduit les animations, vue
ramenée sur le premier clip sans déplacer la tête de lecture, un message qui
remplace le précédent.
