# Lot 0 — 19 décembre 2026

## Réalisation

- A3. Le niveau des sources guide les skills. Les erreurs automatiques concernent le niveau sonore et le contraste mesuré. Les indices incertains et les écarts de confort restent dans les avertissements pour conserver le format MCP. Le score part de 100 et perd 12 points par erreur, 4 par avertissement, au plus trois occurrences par code. Les mesures manquantes sont listées séparément.
- A1. La provenance facultative suit les décalages collectifs. Les retouches détachent le clip avant la commande, y compris les deux fragments d’une coupe. Une copie est manuelle.
- D-5. Exemple de paramètres de set_project : `{"finish":true,"reclaim_whooshes":["<uuid>"]}`. La réponse liste les identifiants dans `reclaimed_whooshes`. Le réglage MCP, l’ajout éventuel de piste et le remplacement sont annulés ensemble. Un média synthétisé peut rester dans le chutier.
- Banc. Le nombre de projets lisibles correspond au nombre de lignes. Chaque projet distingue les contrôles statiques des mesures absentes. Aucun score comparatif sur un banc vide.
- D2. Base neutre à la création MCP et proposition motivée dans les deux consignes. La création locale et les fichiers enregistrés gardent leur réglage.

## Écarts et suite

La reprise requiert les identifiants choisis car un clip manuel peut avoir exactement la même position et le même rognage. Aucune migration au chargement. Vérifier visuellement le texte coupé, hors cadre ou caché jusqu’à la mesure géométrique C2 du lot 1. B1, essai B2 et B3 restent aussi au lot 1. Le corpus réel reste à relire par Claude. Aucun projet personnel utilisé par Codex.

## Commits proposés à Claude

Répartir les fichiers communs par blocs fonctionnels. Les chemins du cœur sont relatifs à `crates/kadra-core/src/`, ceux du serveur à `crates/kadra-mcp/`.

1. `Align review severity and report unverified checks`
   - Cœur — `review.rs`, `review/{pace,scenes,text,tests}.rs`, `review/snapshots/kadra_core__review__tests__report_of_the_sample_project.snap`, `engine/review.rs`
   - Serveur — `src/{compact,tools,prompts,skills/proposals/tests}.rs`, `tests/server.rs`, les six `skills/*/SKILL.md`
2. `Show benchmark project counts and check coverage`
   - `ui/src/app/core/{models,i18n-en}.ts`, `ui/src/app/skills-panel.{html,ts}`
3. `Preserve manual edits and reclaim legacy whooshes by ID`
   - Cœur — `model.rs`, `intent.rs`, `engine/finish.rs`
   - Serveur — `src/{args,tools}.rs`
4. `Start MCP projects without an automatic finish`
   - Cœur — `engine/projects.rs`
   - Serveur — `src/{prompts,tools}.rs`, `tests/server.rs`
5. `Document lot zero and the revised implementation order`
   - `docs/{PLAN-DIRECTION-ARTISTIQUE,ARCHITECTURE,TODO,IMPLEMENTATION}.md`

## Vérifications

- `cargo fmt --all` et `cargo clippy --workspace --all-targets -- -D warnings` ont réussi.
- `cargo test --workspace` a donné 302 tests réussis, 5 ignorés et aucun échec.
- Depuis `ui/`, `npx tsc -p tsconfig.app.json --noEmit` et `npx prettier --check src` ont réussi.
- Claude relancera `npx ng test --watch=false` hors du bac à sable, où esbuild pourra démarrer. Le banc factice inclut désormais `checked` et `unverified`. Le test vérifie l’affichage de « Non vérifié · Mixage ».

## Lot 1

### Réalisation

- B1. Deux réglages indépendants dans set_audio, appliqués par SetAudio. Les clips anciens
  conservent le comportement commun. Les clips neufs commencent en automatique. La revue
  signale le risque physique d’une coupe sèche, même choisie. Voir le saut dans VALIDATION.
- B2. SetProject règle duck_release_ms. Les projets neufs passent à 1 200 ms et les anciens
  restent à 400 ms. Le banc mesure le bus musique avant mélange. Aucune clé ajoutée.
- C2. SceneTextOverflow est une erreur. Mesure au repos de la ligne la plus large avec
  les mêmes polices, dimensions et échelles que le dessin.
- B3. Largeurs mesurées pour les polices intégrées, repli pour Arial. Instantané de vingt
  phrases françaises avec leur écart en pixels à l’ancienne estimation.

### Écarts et suite

**C2 — masquage 3D confirmé.** Dans la scène complète à 820 × 62, le VPS cache
la fin de « ouvert ». Le retrait du seul objet rétablit les deux dernières lettres
et la partie cachée du « e ». Les mesures de VALIDATION montrent une perte de 37,8 %
à 11,5 s et de 37,6 % à 15 s. La revue signale le débordement à 640 × 62 et épargne
les plaques de 820 × 62 et 560 × 116 sur deux lignes. D-7 réserve au lot suivant avec C1 le cas
« texte de plaque caché par un objet 3D plus proche de la caméra ».
Aucun changement de détection ni de conversion des unités dans cette vérification.

Les bornes du média servent à identifier une coupe interne. Pas de décodage de sonde
pour distinguer un silence, afin de conserver une revue statique sans ffmpeg.
La comparaison de musique porte sur une voix harmonique et un accord synthétique.
Claude pourra vérifier les pauses sur voix réelle et relire le corpus.
Le lien entre texte et fond dans un groupe libre reste déduit de la superposition.
Les rotations individuelles, textes animés hors de leur position de repos, occultations
et masquages par d’autres objets demandent encore une revue des images.
Les vingt phrases sont des exemples rédigés pour le test, sans projet personnel.

### Commits proposés à Claude

Chemins relatifs à crates/kadra-core/src sauf mention contraire. Séparer les blocs
de review/tests.rs entre les deux premiers commits.

1. `Add per-edge audio fades and tune music release` — model.rs, command.rs,
   command/{project,tests}.rs, intent.rs, intent/tests.rs, render/graph/{sound,tests}.rs,
   render/graph/snapshots, review/{sound,tests}.rs, instantané du rapport de revue,
   ffmpeg.rs, crates/kadra-core/tests/engine.rs et crates/kadra-mcp/src/args.rs.
2. `Check scene and caption widths with drawing metrics` — scene.rs,
   scene/{draw,pen,space,tests}.rs, scene/solid/{build,mesh}.rs, review.rs,
   review/{text,tests}.rs et instantané des largeurs.
3. `Record lot 1 decisions and validation` — docs/{DECISIONS,IMPLEMENTATION,TODO,
   ARCHITECTURE,VALIDATION}.md.

### Vérifications du lot 1

- `cargo fmt --all` et `cargo clippy --workspace --all-targets -- -D warnings` réussis.
- `cargo test --workspace` a donné 315 réussites, 5 tests ignorés et aucun échec.
- La comparaison GPU complémentaire sur la scène WireGuard complète a réussi aux deux
  instants. Le test temporaire ignoré par défaut a été supprimé après la mesure.
- Les deux tests de plaque 3D ont été exécutés, y compris la comparaison GPU.
  Les 33 écarts de seuil ont tous un voisin vert à un pixel au plus par axe.
- Le test de réenregistrement compare le JSON complet. Sans réglages initiaux,
  audio_fade_in, audio_fade_out et duck_release_ms restent absents.
- Le test des modes isole la chaîne du clip contrôlé. Le second clip de même durée
  conservait son propre fondu. La mesure du saut utilise le graphe audio du moteur.
- Le test de mixage compare la parole à la dernière demi-seconde de trois secondes
  de silence. Avec une pause de seulement une seconde, la remontée à 1 200 ms était
  encore en cours. Les seuils de baisse attendue sont inchangés.
- Interface inchangée. La validation sur copies de projets réels reste à faire par Claude.

## Lot 2

### Réalisation

A5 donne priorité à la destination et sépare la zone présumée du cadre.
A7 partage les seuils, conserve les anciennes citations et exporte les valeurs modifiées.
A6 livre les réglages au démarrage et à chaque lecture. D1a décline le rythme selon
le genre et le cadre, avec lecture des résultats et méthode J/L.

### Écarts et suite

A6. Le premier essai à 1 500 caractères supprimait des règles d’usage des outils.
D-8 rétablit les consignes de main et porte le plafond de contrôle à 4 000 caractères.
Le format, la destination et les seuils restent générés. Le jeton de version sert à
détecter les changements pendant la session et peut varier entre versions de Rust.

Le réglage passe par `set_publish`. Les polices système demandent une vérification visuelle
quand leur contour est inconnu. Aucun changement de seuil pour StaticShot et DeadTime.
D-2 reste en vigueur, sans comparaison D2. Le masquage 3D rejoint C1 au lot suivant.

### Commits proposés à Claude

1. `Review text against publication overlays and measured frame bounds`
   — dans `crates/kadra-core/src`, model.rs, intent.rs, command/tests.rs, scene.rs,
   scene/pen.rs, review.rs, review/text.rs et review/tests.rs pour A5.
2. `Share effective review limits across text and audio checks`
   — dans le même dossier, reste de review.rs et review/text.rs, review/defaults.rs,
   review/sound.rs, engine/output.rs, engine/review.rs et render/mix.rs.
3. `Generate MCP guidance and preserve skill rule identities across edits`
   — dans `crates/kadra-mcp`, les six skills, src/args.rs, src/prompts.rs, src/tools.rs,
   src/skills/{legacy.json,proposals.rs,proposals/tests.rs,tests.rs} et tests/server.rs.
4. `Document publication review and defer plate occlusion to C1`
   — docs/{ARCHITECTURE,DECISIONS,IMPLEMENTATION,TODO,VALIDATION}.md.

### Vérifications du lot 2

- `cargo fmt --all` et `cargo clippy --workspace --all-targets -- -D warnings` réussis
  après la dernière correction.
- `cargo test -p kadra-mcp --lib` réussi, 20 tests.
- `cargo test --workspace` lancé une fois après reprise. Seul échec observé, la liste
  des champs de set_publish omettait destination. Correction dans intent.rs puis
  `cargo test -p kadra-mcp --test server` réussi, 19 tests et un ignoré.
  Pas de second passage global. Détail dans VALIDATION.md.
- Interface Angular inchangée. Aucun contrôle TypeScript ou Prettier lancé.
- `git diff --check` réussi. Aucun commit ni envoi.
- Après D-8, formatage et Clippy réussis. `cargo test -p kadra-mcp` passe avec 21 tests
  unitaires et 19 tests serveur réussis, un ignoré. Claude relancera la suite complète.

## Lot 3 — Livraison partielle

Ouverture des consignes MCP et C3. La revue utilise les rectangles des textes 2D au
repos pour les collisions avec les sous-titres et leur centre pour les zones sûres.
Les autres éléments gardent le contrôle déclaratif. Les libellés identiques peuvent
rendre ambigu le rapprochement avec ce contrôle. Retour automatique activé par défaut.

### Reste à réaliser

- C1, dimensions locales automatiques des cartes et plans, contraintes explicites,
  occultation et test avec et sans VPS. Distinguer estimation et confirmation.
- A2, profil sur proxy à 4 i/s, invalidation, rognage et vitesse, états inconnu et
  non vérifié, mesures à froid et à chaud sur les cinq signaux.
- A4, plages et intentions, validation des codes, coupes, remplacement et annulation,
  lecture des anciens projets et conservation des portions non couvertes des alertes.

### Commits proposés

1. `Introduce Kadra in MCP instructions` — `crates/kadra-mcp/src/prompts.rs`.
2. `Share packed text placement with review and support wrapping rows` —
   sous `crates/kadra-core/src/`, `scene.rs`, `scene/draw.rs`, `scene/catalogue.rs`,
   `review/text.rs` et `review/tests.rs`.
3. `Document row layout and remaining lot 3 work` — sous `docs/`, `TODO.md`,
   `ARCHITECTURE.md`, `VALIDATION.md` et `IMPLEMENTATION.md`.

### Vérifications

Tests ciblés de géométrie et de revue réussis. `cargo fmt --all` et
`cargo clippy --workspace --all-targets -- -D warnings` réussis.
`cargo test --workspace` exécuté une fois, 325 réussites, 5 ignorés, aucun échec.
Interface inchangée.

## Lot 3 — seconde moitié

### Réalisation

- A4. `add_marker` et `update_marker` prennent `end`, `reason` et `accepts`.
  `list_markers` donne la fin explicite ou, à défaut, la borne de scène habituelle.
  `accepts: []` révoque les dérogations. Les erreurs et les défauts techniques restent
  exclus. Le rapport détaillé et la sortie MCP distinguent les portions intentionnelles.
- C1. Taille automatique des plans et cartes, contrôle des dimensions imposées et
  estimation des occultations dans la scène animée. Le témoin WireGuard conserve la
  caméra et les autres objets. Seul le VPS disparaît dans la seconde variante.
- A2. Profil par média sur proxy à 4 i/s, invalidation sur changement de source ou de
  proxy, conversion des temps et traitement des intervalles inconnus. L’instantané
  du projet sans proxy indique désormais une mesure manquante.

### Écarts et limites

- Les suggestions sans date ne sont pas acceptées sur une plage. Un repère motivé
  doit avoir une fin pour porter une dérogation. Les portions restantes conservent
  le message initial de l’alerte, y compris sa durée initiale.
- Le contrôle 3D échantillonne les textes directs des plaques, deux fois par seconde
  avec un maximum de 240 instants. Il ignore les tubes courbes dont la boîte englobe
  trop de vide. Les boîtes peuvent surestimer un obstacle et un passage bref peut
  échapper au contrôle. Aucun verdict GPU automatique. Le masquage estimé reste
  un avertissement. La taille automatique garde les dimensions historiques minimales.
- Le cache utilise les métadonnées des fichiers. Une substitution qui conserve chemin,
  taille et date peut lui échapper. Les cas ambigus interrompent le diagnostic fixe.
  Le bruit dépasse la cible de calcul à froid, voir les mesures dans VALIDATION.

### Commits proposés

Chemins Rust relatifs à `crates/kadra-core/src/` sauf indication contraire. Répartir
les changements de `review.rs` et `review/tests.rs` par chantier.

1. `Track editorial intentions across timeline edits` — `model.rs`, `command.rs`,
   `command/range.rs`, `intent.rs`, `intent/tests.rs`, `review.rs`, `review/tests.rs`
   et sous `crates/kadra-mcp/src/`, `args.rs`, `tools.rs`, `compact.rs`.
2. `Fit local plate text and flag estimated 3D occlusion` — `scene.rs`,
   `scene/catalogue.rs`, `scene/read.rs`, `scene/draw.rs`, `scene/widgets.rs`,
   `scene/solid.rs`, `scene/solid/project.rs`, `scene/tests/wireguard.json`,
   `review.rs`, `review/text.rs`.
3. `Cache proxy motion and account for trim and speed in review` — `ffmpeg.rs`,
   `ffmpeg/motion.rs`, `engine/review.rs`, `review.rs`, `review/pace.rs`, `review/tests.rs`,
   `review/snapshots/kadra_core__review__tests__report_of_the_sample_project.snap`.
4. `Document range intentions, 3D review and motion measurements` — sous `docs/`,
   `ARCHITECTURE.md`, `TODO.md`, `VALIDATION.md`, `IMPLEMENTATION.md`.

### Vérifications

- Tests ciblés des commandes, de la revue, des plaques, du cache et du mouvement réussis.
- `benchmark_motion` exécuté explicitement avec les cinq signaux synthétiques.
- `cargo fmt --all` et `cargo clippy --workspace --all-targets -- -D warnings` réussis.
- `cargo test --workspace` lancé une seule fois pour cette seconde moitié. 333 tests
  réussis, 6 ignorés, aucun échec. Interface inchangée.

## Lot 4 — D-4

### Réalisation et écarts

- AbruptCut exploite les niveaux de la source et conserve le diagnostic prudent si
  la mesure manque. Tests du côté conservé, du silence, du cosinus et du cache.
- A2 tolère le bruit de compression. Test déterministe sur deux images avec bruit
  léger et déplacement simulé. Ancien cache invalidé par version.
- Manifestes réels .kadra.json. Mesures sur sorties temporaires, sans lancer
  review_edit sur les originaux. Les onze temps sont des positions de montage.
  Plusieurs coupes restent sonores. Voir VALIDATION.md pour les deux horloges
  et les distributions des quatre projets.

### Commits proposés

Chemins Rust relatifs à crates/kadra-core/src.

- `Measure retained audio at unfaded cuts and cache source levels` —
  engine/review.rs, ffmpeg.rs, ffmpeg/edges.rs, review.rs, review/sound.rs,
  review/tests.rs.
- `Tolerate compression noise in source motion profiles` — ffmpeg/motion.rs.
- `Document real project calibration and lot 4 checks` — docs/TODO.md,
  docs/ARCHITECTURE.md, docs/VALIDATION.md, docs/IMPLEMENTATION.md.

### Vérifications

- cargo fmt --all et cargo clippy --workspace --all-targets -- -D warnings réussis.
- cargo test --workspace exécuté une seule fois. 336 réussis, 6 ignorés, aucun échec.

## Lot 5 — D-9

Codé par Claude : Codex avait atteint sa limite d'usage.

### Réalisation et écarts

- Point 6 (repères perdus) venait de build_batch, pas de list_markers, qui renvoyait
  déjà fin, raison et acceptations.
- Le cas « 47 % …figé » à x 0,414 tient en réalité (moins de 1 px de marge) ;
  le test prend x 0,45.
- Le masquage garde une part par texte au lieu d'un booléen ; le seuil 25 % de la
  consigne aurait manqué le défaut réel (6 %), d'où 4 % pendant 1,5 s.

### Vérifications

- cargo fmt, clippy -D warnings, cargo test --workspace : 342 réussis, 6 ignorés.
- ng test : 90 réussis ; tsc app et spec ; prettier.
