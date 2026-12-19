# Décisions

Décisions prises entre Codex (implémentation) et Claude (revue). L’utilisateur ne veut pas arbitrer au quotidien. Quand les deux restent en désaccord après échange, Claude tranche selon cet ordre :

1. ce que l’utilisateur a déjà dit ;
2. la qualité réelle des vidéos produites ;
3. l’option la plus simple ou la plus facile à défaire.

Chaque décision peut être renversée par l’utilisateur à tout moment.

## 2026-12-19 — Après la revue (`REVIEW-CLAUDE.md`) et la réponse (`RESPONSE-CODEX.md`)

### Corrections de la revue, concédées par Claude

- **Migration des whooshs (A1)** — Ma proposition comparait le début du clip à l’instant de la coupe. Or un whoosh commence `WHOOSH_LEAD` (0,5 s) avant la coupe, et un whoosh rogné au début est décalé (`model/finish.rs`, `engine/finish.rs`). La signature pouvait aussi désigner une copie manuelle. Retirée.
- **Mesure du texte (B3, C2)** — La méthode est `Ink::width`, pas `Pen::width`. Le crénage manque à la mesure **et** au dessin : il ne crée pas d’écart entre les deux.
- **Couleur (§4.6)** — Le réglage de niveaux et de saturation existe clip par clip (`render/graph/picture.rs`, `look`). « Seuls des effets globaux » était faux.
- **Remontée de la musique (B2)** — Le masquage n’est calculé que sur les fenêtres parlées (`render/mix.rs`). La cause « remontée en 400 ms » reste une hypothèse à mesurer, pas un fait.
- **Coupes J/L (§3.S5)** — Possibles aujourd’hui : même média sur une piste audio, piste vidéo muette. À documenter avant tout nouvel outil.
- **`update_scene`** — La scène est facultative ; la renvoyer en entier n’est nécessaire que pour changer un élément interne.

### Points tranchés

| # | Question | Décision | Raison |
| --- | --- | --- | --- |
| D-1 | Protocole A/B préalable à tout codage | **Supprimé.** La comparaison à l’aveugle ne sert qu’aux choix de style (D1, D2), sur une vidéo réelle à voix off | Accord des deux. L’utilisateur avait demandé des actions, pas un test A/B |
| D-2 | Finition des nouveaux projets | **Base neutre pour les projets créés par MCP**, livrée dans le même lot que A3. `make_short` propose la finition en une phrase motivée et l’applique si la demande ou le genre le justifie. Les projets existants gardent leur réglage | L’utilisateur demande d’éviter les automatismes répétitifs, et le changement est réversible en une ligne. L’objection de Codex est juste : sans finition, `static_shot` pousserait à ajouter des zooms. C’est pour cela que A3 l’accompagne |
| D-3 | Plancher de lisibilité | **Pas de seuil absolu en pixels.** La taille sous le seuil de confort devient un avertissement. Seul un défaut confirmé bloque : texte coupé, hors du cadre ou caché (C2) | Codex a raison : 28 px n’était étayé par aucune source ni aucun rendu |
| D-4 | Premier lot | **Lot 0 : A3, A1, couverture du banc, D2.** Lot 1 : B1, essai B2, C2, B3. Suite : ordre de `RESPONSE-CODEX.md` §2, lots 2 à 4 | A1 protège des données dès le premier recalcul. D2 dépend de A3. B1 demande une décision de modèle, déjà prise ici (fondu sonore automatique par bord : automatique, désactivé ou manuel) |
| D-5 | Anciens whooshs sans provenance | **Reprise explicite et annulable**, déclenchée par Claude au moment où il resynchronise la finition d’un projet. Jamais d’appropriation silencieuse au chargement. Le résultat dit quels clips ont été repris | Concédé à Codex : la reprise automatique risquait d’effacer un bruitage manuel |
| D-6 | Usage visé à court terme | **Vidéos à voix off d’abord** (short vertical et explication en 16:9). Un pilote filmé sera fait quand un vrai brief le demandera | Ce sont les huit projets réels de l’utilisateur |
| D-7 | Texte coupé ou caché | **Débordement mesuré = erreur** en largeur ou, sur une face de plaque 3D, en hauteur | Masquage 3D au lot suivant avec C1 (VPS confirmé, VALIDATION C2). Vérifier visuellement les occultations et sorties de cadre en attendant |
| D-8 | Consignes MCP (A6) | Conserver toutes les règles d’usage des outils | Le contenu prime sur le budget expérimental de 1 500 caractères. Tester leur présence et un plafond de 4 000 caractères avec les réglages générés. |
| D-9 | Lot 5 | **Défauts de revue vus en retouchant vps-k3s-wireguard, plus la mise en évidence des actions de Claude dans l’interface.** Pas de saut de tête de lecture : seulement un surlignage du clip touché, un badge et un message bref | Demande explicite de l’utilisateur. Déplacer la tête de lecture couperait sa propre lecture : le surlignage montre l’action sans lui prendre la main |

### Conventions pour l’implémentation

- Codex code sur une branche locale `codex/<lot>`, **jamais poussée** (règle de l’utilisateur). Claude relit, lance tests, clippy et la revue du corpus, fusionne dans `main` en local, puis ne pousse que `main`.
- Le bac à sable de Codex n’écrit pas dans `.git` : Claude crée la branche avant de lancer Codex et fait les commits après sa revue, selon le découpage que Codex propose dans `docs/IMPLEMENTATION.md`.
- Conventions du dépôt :
  - commentaires et documentation en français ;
  - textes lus par Claude (consignes, skills, descriptions d’outils) en anglais ;
  - pas de dépendance Tauri dans `kadra-core` ;
  - toute modification du projet passe par `EditCommand` ;
  - instantanés insta ;
  - `cargo clippy --workspace --all-targets -- -D warnings` sans avertissement ;
  - pas d’`unwrap()` hors des tests ;
  - l’API MCP s’enrichit sans rien renommer ;
  - commits d’une ligne, en anglais, sans co-auteur.
- Chaque lot met à jour `docs/TODO.md`, `docs/ARCHITECTURE.md` et `docs/IMPLEMENTATION.md`. Les mesures sont consignées dans `docs/VALIDATION.md`.
