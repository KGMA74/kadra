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
les plaques de 820 × 62 et 560 × 116 sur deux lignes. D-7 réserve au lot 2 le cas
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
