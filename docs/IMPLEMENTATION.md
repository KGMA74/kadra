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
