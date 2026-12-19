# Revue de Claude — plan d’amélioration révisé par Codex

19 décembre 2026 · Plan relu : `docs/PLAN-DIRECTION-ARTISTIQUE.md`, version de travail non commitée, postérieure à `815670a` · Code examiné à `815670a` (identique à `526b209` pour le code)

Lus en entier : le plan, `docs/ARCHITECTURE.md`, `docs/TODO.md`, les six skills et le code cité ci-dessous. Chaque critique renvoie à une ligne de code, à un test ou à une observation faite pendant la correction des huit projets réels. Une affirmation que je n’ai pas vérifiée est signalée comme hypothèse.

## Synthèse

| Point | Verdict |
| --- | --- |
| §1 Circularité des huit projets | Accepté |
| §2 Déjà corrigé | Accepté |
| §3 Protocole A/B préalable et films pilotes | Rejeté comme condition préalable |
| A1 Provenance des clips générés | À modifier |
| A2 Mouvement visible | À modifier |
| A3 Défaut, suggestion, non vérifié | À modifier : incomplet sur le point principal |
| A4 Intention sur une plage | À modifier : réutiliser les repères |
| D1 Partir du sujet et des prises | Contesté : capacités manquantes |
| D2 Finition selon le brief | Contesté : le défaut doit changer maintenant |
| A5 Règles selon le support | Accepté, une hypothèse à lever |
| A6 Consignes avant la première action | Accepté, avec une méthode de validation |
| A7 Seuils partagés | Accepté, un risque sur les propositions |
| B3 Sous-titres | Accepté, dépend de C2 |
| C1 Formes ajustées au texte | Accepté |
| C2 Débordement réel | Accepté, faisable sans dépendance nouvelle |
| C3 Rangées | À modifier : étendre `stack` |
| B1 Clics aux coupes | Accepté, une contradiction dans le modèle |
| B2 Baisse de la musique | À modifier : solution plus simple |
| D4 Raccords sonores | Accepté, priorité basse |
| D3 Avec et sans effet, contre-lecture | À modifier : Claude n’entend pas et ne voit pas le mouvement |
| P3 Réalisme | Accepté |
| §5 Ordre de réalisation | Contesté |

Trois désaccords demandent l’arbitrage de l’utilisateur : le protocole A/B en préalable (§3), le moment où la finition cesse d’être imposée (D2), et l’ordre des lots (§5).

## 1. Trois constats qui changent les priorités

### 1.1 La revue rend bloquantes des règles que les skills déclarent souples

`IssueCode::severity` ([review.rs:69](../crates/kadra-core/src/review.rs)) classe en erreur `TooManyEntrances`, `TextTooSmall`, `OutsideSafeZone` et `VoiceMasked`. Les skills donnent pourtant à ces règles un niveau souple :

- « ONE entrance animation per element » est `reference` ([motion](../crates/kadra-mcp/skills/motion/SKILL.md)) ;
- « Nothing under 42 px » et les zones des applications sont `heuristic` ([typo-color](../crates/kadra-mcp/skills/typo-color/SKILL.md)).

La règle 1 du skill [review](../crates/kadra-mcp/skills/review/SKILL.md), de niveau `standard`, ordonne de corriger toute erreur. Une valeur de départ devient ainsi une limite absolue. C’est le mécanisme d’uniformisation le plus direct du code, et le plan ne le nomme nulle part.

Sur vps-k3s-wireguard, 17 erreurs « double entrée » ont été corrigées en retirant un `fade_in` accolé à un `slide_in`. Ce couple est un geste courant en motion design. La correction n’a rien apporté à l’image, mais elle était obligatoire pour atteindre zéro erreur.

### 1.2 Le banc d’essai ne mesure pas ce qu’il prétend mesurer

`Engine::bench` ([engine/review.rs:71](../crates/kadra-core/src/engine/review.rs)) juge les projets avec `Measures::default()` (ligne 94). Il ne mesure donc ni le mixage, ni le niveau sonore, ni le contraste à l’image. Le dossier `<données>/bench/` est vide sur la machine de l’utilisateur.

L’onglet « Skills » annonce pourtant une mesure « avant et après » sur ce banc ([TODO §22](TODO.md)). Toute proposition de skill acceptée aujourd’hui le serait sans preuve. Le plan le relève (§5) mais ne le traite pas comme un chantier.

### 1.3 Claude ne voit que des images fixes et n’entend rien

Les outils de contrôle renvoient des PNG (`get_frames`, `preview_media`) et des chiffres (`analyze_mix`, `loudness`). Plusieurs validations du plan demandent d’« écouter » ou de « regarder à vitesse réelle » : B1, B2, D3 et D4. Elles ne peuvent être faites que par un humain ou par une mesure. Le plan le reconnaît pour D3 seulement. Toute validation qui repose sur le jugement de Claude doit dire quel signal il reçoit réellement.

## 2. Revue action par action

### §1 — Circularité des huit projets

**Verdict : accepté.**

**Justification** — Codex a raison : les projets ont été corrigés selon les alertes de l’outil qui les a ensuite déclarés conformes. Zéro erreur prouve la cohérence avec la revue, pas la qualité. J’en tire une conséquence de plus : il faut mesurer la précision de la revue elle-même.

**Alternative** — Constituer une vérité terrain. Pour chaque projet, l’utilisateur annote les vrais défauts visibles ou audibles. On compte ensuite les alertes de la revue qui ne correspondent à aucun défaut annoté (fausses alarmes), et les défauts annotés qu’elle manque.

**Risques** — L’annotation prend du temps. La limiter aux erreurs suffit pour commencer.

**Critères de validation** — Sur le corpus annoté, aucune erreur de la revue ne correspond à un faux défaut. Chaque fausse alarme découverte devient un test unitaire, comme les cinq déjà corrigées.

### §2 — Déjà corrigé

**Verdict : accepté.**

**Justification** — La ligne sur les whooshs décrit exactement la limite du correctif de `526b209` : reconnaissance par le nom du fichier ([engine/finish.rs:122](../crates/kadra-core/src/engine/finish.rs)).

**Critères de validation** — Rejouer le test synthétique « volume seul » du plan initial pour confirmer le retour à 92. Il n’a pas été rejoué.

### §3 — Protocole A/B préalable et films pilotes

**Verdict : rejeté comme condition préalable.** Accepté plus tard comme outil d’évaluation du style.

**Justification**

1. **L’utilisateur a déjà tranché.** Après la première version de ce protocole, il a demandé « l’action d’amélioration, pas un test A/B ». Le plan révisé rétablit le protocole et en fait la condition de tout codage (§5, ligne « Avant codage »). Un tel retour demande un nouvel arbitrage explicite.
2. **Les films pilotes ne correspondent pas à l’usage réel.** Les huit projets sont des vidéos à voix off, avec des scènes générées et des sous-titres. Aucun n’est une publicité horlogère ni un portrait documentaire. Seule la démonstration logicielle s’en approche. Optimiser Kadra pour des rushes filmés qu’il ne reçoit pas, c’est régler le produit sur un usage hypothétique.
3. **Les capacités manquent.** Le portrait documentaire suppose de juger des regards et des respirations. Or Kadra ne reconnaît pas les visages ([ARCHITECTURE](ARCHITECTURE.md), « Sous-titres sans gêne »), et Claude ne voit que des images fixes (§1.3). L’essai mesurerait surtout ces manques, qui sont déjà connus.
4. **La plupart des actions n’ont pas besoin d’un A/B pour se justifier.** Une fausse alarme, un clic, un texte coupé ou un bruitage manuel effacé sont des défauts vérifiables.

**Alternative** — Séparer deux types de chantiers :

- **les défauts objectifs** (A1, A3, A5 à A7, B1, B3, C1 à C3) : validés par des tests et par le corpus annoté, sans A/B ;
- **les choix de style** (D1, D2, cadence, finition) : évalués par une comparaison légère sur le genre réel. Deux versions d’une vidéo que l’utilisateur publie de toute façon, jugées à l’aveugle par l’utilisateur lui-même, et sur la rétention réelle quand c’est possible.

**Risques** — Sans A/B, un choix de style peut se dégrader sans qu’on le voie. D’où l’obligation de jugement à l’aveugle pour D1 et D2, et pour eux seulement.

**Critères de validation** — Pour un changement de style : deux exports de la même vidéo, un ordre de présentation tiré au sort et consigné, la préférence de l’utilisateur et l’instant précis qui la motive, notés dans `docs/VALIDATION.md` avant de révéler quelle version est laquelle.

### A1 — Provenance des clips générés

**Verdict : à modifier.**

**Justification** — Le principe est juste : le nom du fichier ne suffit pas. Deux règles de Codex posent pourtant problème.

1. **« Un déplacement retire au générateur le droit de remplacer le clip. »** `CutRanges` décale tous les clips en aval ([intent.rs:248](../crates/kadra-core/src/intent.rs)). `ReplaceRange` aussi, en mode `Ripple`. Si ces décalages comptent comme des déplacements manuels, chaque coupe de silence transforme tous les whooshs en clips manuels. La finition ne pourrait plus les refaire, `whoosh_off` se déclencherait partout et les clips s’empileraient.
2. **« Préserver les clips anciens d’origine incertaine. »** Les whooshs des projets existants n’ont pas de provenance. Ils deviendraient manuels pour toujours : désactiver la finition ne les retirerait plus.

**Alternative**

- Ne retirer le marquage que sur une intention qui nomme le clip : `MoveClip`, `TrimClip`, `SetAudio`, `SplitClip`, `SetKeyframes`. `DuplicateClip` produit un clip manuel. Les décalages en cascade de `CutRanges` et `ReplaceRange` conservent le marquage.
- Migrer au chargement : un clip de la piste « SFX » dont le média est le whoosh, le volume −20 dB, et le `start` égal à une valeur de `whoosh_times` (à 1 ms près) est marqué généré. Les autres restent manuels.

**Risques** — Le champ doit être `#[serde(default)]` pour relire les anciens projets. Une intention groupée (`edit_batch`) qui déplace un whoosh par son identifiant le rend manuel : c’est voulu, et doit être testé.

**Critères de validation**

- Sur une copie de vps-k3s-wireguard : `cut_ranges` sur trois silences, puis `set_project finish` → aucun doublon, aucun whoosh orphelin.
- Déplacer un whoosh à la main, recalculer, puis désactiver la finition → seul ce whoosh reste.
- Annuler chaque étape → état identique à l’état de départ (comparaison du JSON).
- Sauvegarder, rouvrir, recommencer → même résultat.

### A2 — Distinguer le mouvement visible

**Verdict : à modifier.**

**Justification** — Codex a raison sur le fond. Aujourd’hui, un clip filmé sans image clé est déclaré immobile ([pace.rs](../crates/kadra-core/src/review/pace.rs) : seuls le cadrage animé, le push-in et les clés visuelles comptent). Un travelling réel déclenche donc `static_shot`. En revanche, « comparer les images rendues sur la durée du plan » à chaque revue coûte cher. La revue rend déjà jusqu’à 8 images pour le contraste (`MAX_BACKDROPS`, [engine/review.rs](../crates/kadra-core/src/engine/review.rs)), et une revue complète prend plusieurs secondes.

**Alternative** — Calculer une fois par média un profil de mouvement sur le proxy 540p, par exemple la différence moyenne entre images à 4 i/s. Le stocker dans `.kadra/` comme les formes d’onde et les vignettes. La revue lit la plage `in_point`…`out_point`. Ne rendre des images que pour les plages encore douteuses : un zoom programmé sur un plan uni, par exemple. Deux images en début et en fin suffisent.

**Risques** — Le grain ou le bruit d’une vidéo compressée passe pour du mouvement : prévoir un seuil. Il faut aussi recalculer si le média est remplacé.

**Critères de validation**

- Un plan de noir de 6 s avec un zoom de 4 % → `static_shot`.
- Un travelling réel de 4 s sans image clé → pas d’alerte.
- Une mire FFmpeg animée → pas d’alerte.
- Calcul du profil sur 1 min de proxy en moins de 2 s sur la machine de développement, puis aucun calcul supplémentaire lors de la revue suivante.

### A3 — Défaut mesuré, suggestion, contrôle non effectué

**Verdict : à modifier.** La proposition est juste mais laisse le point principal implicite.

**Justification** — Voir §1.2 et §1.1. Les catégories de Codex sont bonnes, mais le plan ne dit pas que `TooManyEntrances`, `TextTooSmall` et `OutsideSafeZone` sont aujourd’hui des erreurs alors que leurs règles sont souples. Sans le dire, l’implémentation risque de garder la sévérité actuelle et d’ajouter seulement une étiquette.

**Alternative**

- **Une seule règle de sévérité.** Erreur si et seulement si la règle est `standard` et mesurée sur le rendu. Avertissement pour `reference`. Suggestion pour `heuristic`.
- **Des conséquences explicites** :
  - `TooManyEntrances` devient avertissement ;
  - `TextTooSmall` reste une erreur sous un plancher de lisibilité absolu, à fixer avec l’utilisateur (par exemple 28 px en 1080 de large), et devient suggestion entre ce plancher et la valeur de confort ;
  - `OutsideSafeZone` devient avertissement pour les vidéos verticales.
- Le statut « non vérifié » s’applique aussi au banc d’essai, qui n’a ni mixage ni contraste.

**Risques** — Moins d’erreurs, c’est aussi moins de garde-fous. Un texte illisible doit rester bloquant : d’où le plancher absolu. Le champ `score` reste pour compatibilité MCP, mais sa valeur va changer. Le dire dans la description de l’outil.

**Critères de validation**

- Un test vérifie, pour chaque `IssueCode`, que sa sévérité correspond au niveau de la règle du skill qui le porte.
- Les huit projets, dans leur état d’avant correction quand il existe, ne produisent plus d’erreur sur une règle `heuristic`.
- Une analyse audio qui échoue renvoie « non vérifié » et pas zéro problème (test avec un ffmpeg introuvable).

### A4 — Protéger une intention sur une plage

**Verdict : à modifier.**

**Justification** — Les repères suivent déjà les coupes ([command/range.rs:246](../crates/kadra-core/src/command/range.rs) ; [ARCHITECTURE](ARCHITECTURE.md), « Repères »). Concevoir une nouvelle représentation, comme le propose Codex (« décider comment la plage suit les coupes avant de figer sa représentation »), referait ce travail.

**Alternative** — Ajouter au repère une fin facultative et une liste de codes qu’il accepte, avec une raison. Par exemple : `end: 15.8`, `accepts: ["dead_time", "static_shot"]`, `reason: "réaction après la révélation"`. La logique de décalage s’applique aux deux bornes. Une plage entièrement coupée disparaît, une plage coupée en partie rétrécit. Ce mécanisme sert aussi à la règle 1 du skill review (« fix it or say why it is intentional ») : la justification est enfin enregistrée au lieu d’être perdue à la fin de la conversation.

**Risques** — Une plage ne doit jamais pouvoir accepter une erreur technique de niveau `standard` (crête, texte coupé). L’outil doit le refuser.

**Critères de validation**

- Une plage qui accepte `dead_time` fait taire cette seule alerte.
- Une plage qui demande d’accepter un défaut de crête est refusée avec un message.
- `cut_ranges` avant la plage la décale ; une coupe au milieu la raccourcit ; l’annulation la rétablit (comparaison du JSON).
- Les projets sans ces champs se relisent sans changement.

### D1 — Partir du sujet, des prises et du public

**Verdict : contesté.** Juste comme intention, mais impossible avec les capacités actuelles.

**Justification** — « Examiner les regards, les gestes, la continuité lumineuse et sonore » suppose une perception que Kadra n’a pas. Il n’y a ni détection de visages, ni détection de plans, ni mesure de netteté ou d’exposition : aucune occurrence de `scdet`, `cropdetect` ou `mestimate` utilisée pour une analyse. Claude voit des planches d’images espacées. À partir d’elles, un regard ou un geste ne se juge pas de façon fiable.

Pour le genre réel de l’utilisateur (voix off et scènes), le levier est ailleurs. La règle « Change something on screen every 1.5–3 s » et « Nothing static for more than 2 s » du skill [direction](../crates/kadra-mcp/skills/direction/SKILL.md), avec `static_shot_s: 3.0` et `dead_time_s: 0.6` dans `Limits` ([review.rs:197](../crates/kadra-core/src/review.rs)), fabriquent précisément l’esthétique « tout bouge » que l’utilisateur veut éviter. Un schéma explicatif doit pouvoir tenir 6 s si un élément nouveau y apparaît.

**Alternative** — Diviser D1 :

- **D1a, maintenant** : des règles de cadence par genre et par format dans direction et dans `Limits`. Le seuil de plan fixe est relevé pour un schéma qui se construit. La règle des 1,5 à 3 s ne vaut que pour le short d’accroche.
- **D1b, après les capacités de §4** (analyse des rushes) : la sélection des prises.

**Risques** — Des règles par genre multiplient les seuils. Trois profils suffisent : short d’accroche, explication, interview.

**Critères de validation** — Sur vps-k3s-wireguard, avec le profil « explication » : plus d’alerte `static_shot` sur un schéma où une scène fait apparaître un élément au moins toutes les 4 s. Un plan vide de 6 s reste signalé.

### D2 — Proposer la finition selon le brief

**Verdict : contesté sur le calendrier.**

**Justification** — Aujourd’hui, chaque projet créé par MCP reçoit la finition d’office ([engine/projects.rs:127](../crates/kadra-core/src/engine/projects.rs)). Cela veut dire un push-in de 4 % sur tout plan principal de plus de 2 s, du grain, un vignettage et un whoosh à chaque transition et à chaque entrée de scène. C’est exactement l’« automatisme répétitif » que l’objectif écarte. Codex conditionne le changement au protocole A/B, qui peut prendre des semaines. Pendant ce temps, chaque nouveau projet reçoit la même signature.

**Alternative** — Rendre la finition facultative dès maintenant pour les nouveaux projets. Claude la propose en une phrase avec sa raison ; l’utilisateur l’accepte ou la refuse. Les projets existants gardent leur réglage. Le retour arrière tient en une ligne. La base neutre ne coûte rien, tandis que l’effet imposé a un coût artistique.

**Risques** — Une vidéo produite sans consigne particulière paraîtra plus sobre. C’est le but, mais l’utilisateur doit le savoir.

**Critères de validation**

- Un projet créé par MCP a `finish: null`.
- Un projet existant garde sa finition après chargement (test sur un JSON enregistré).
- `make_short` propose la finition et la raison dans sa première réponse.

### A5 — Règles selon le support

**Verdict : accepté**, avec une hypothèse à lever.

**Justification** — Le correctif `7d9097c` a traité les zones des applications. La consigne du serveur dit encore « Kadra is a vertical video editor (1080×1920, about 60 s) » ([prompts.rs:4](../crates/kadra-mcp/src/prompts.rs)), et typo-color donne ses tailles « in 1080×1920 ».

**Hypothèse non démontrée** — « Déduire les zones sûres de la destination. » Le projet ne connaît pas sa destination : `Project.publish` contient le titre, la description et les hashtags, pas la plateforme. Ou bien on ajoute ce champ, ou bien on déduit tout de l’orientation. Je recommande l’orientation seule pour commencer.

**Risques** — Une vidéo verticale destinée à un site web subira les zones TikTok. C’est un cas rare.

**Critères de validation** — Un test par orientation : 1080×1920, 1920×1080 et 1080×1080, avec le même texte en bas à droite et le diagnostic attendu pour chacun.

### A6 — Consignes avant la première action

**Verdict : accepté.** Je retire ma proposition précédente.

**Justification** — Codex a raison : joindre les règles à la réponse de `create_scene` arrive après la première scène. Les instructions du serveur, elles, sont bien livrées : elles figurent dans le contexte de cette session, sous « MCP Server Instructions ». Les descriptions des outils arrivent aussi avant le premier appel, même quand Claude Code diffère leur chargement.

**Alternative / précision** — La constante `INSTRUCTIONS` est statique. Elle doit être générée au démarrage du serveur à partir de `Limits`, des surcharges locales et du format du projet ouvert. Sinon, A7 ne s’applique pas aux instructions. La partie « règles » doit rester sous une taille plafond, par exemple 1 500 caractères, pour ne pas alourdir chaque session.

**Risques** — Des instructions générées au démarrage ne suivent pas un changement de projet en cours de session (1080×1920 puis 1920×1080). `get_project` doit donc renvoyer les seuils du format ouvert.

**Critères de validation** — Le comportement d’un modèle n’est pas déterministe. La validation doit être répétée :

- 5 sessions sans aucune lecture de ressource, avec le même brief ;
- on compte les scènes créées qui respectent la taille minimale du format dès le premier `create_scene`, avec l’objectif de 5 sur 5 ;
- un test unitaire vérifie que les instructions contiennent la valeur effective de `min_text_px` après une surcharge `limits.json`.

### A7 — Seuils partagés entre moteur et consignes

**Verdict : accepté**, avec un risque à traiter.

**Justification** — Vérifié : le contraste (4,5:1) et la marge voix-musique (8 dB) sont codés hors de `Limits`.

**Risque** — `propose_skill_change` modifie le texte d’une règle en cherchant une chaîne qui y figure ([proposals.rs](../crates/kadra-mcp/src/skills/proposals.rs), « no rule of this skill contains … »). Si les nombres deviennent des variables du gabarit (`{min_text_px}`), une proposition qui cite « 42 px » ne trouvera plus sa règle. La boucle d’amélioration, déjà inutilisée, cesserait de fonctionner.

**Alternative** — Les propositions modifient soit le texte, soit une valeur de `Limits`, jamais un nombre dans le texte. Le texte servi est généré par substitution, et le texte source garde les variables.

**Critères de validation**

- Un test parcourt les six skills et échoue si un nombre suivi de `px`, `dB` ou `:1` apparaît en dehors d’une variable.
- Une proposition qui change la taille minimale modifie `limits.json`, le texte servi et le diagnostic, et l’export du patch reste applicable avec `git apply --check`.

### B3 — Sous-titres qui tiennent

**Verdict : accepté**, mais dépend de C2.

**Justification** — Les deux projets corrigés (« Mon short », « warilink ») débordaient selon l’estimation `0,55 × taille` par caractère ([review/text.rs:144](../crates/kadra-core/src/review/text.rs)), pas selon la mesure réelle. À l’image, les sous-titres de 76 px tenaient. Une partie de B3 corrige donc une fausse alarme.

**Alternative** — Mesurer avec `Pen::width` ([scene/pen.rs:155](../crates/kadra-core/src/scene/pen.rs)), qui lit les avances réelles des glyphes avec `ttf-parser`, avant d’ajouter une logique de redécoupage.

**Risques** — Les sous-titres sont dessinés par libass, les scènes par le moteur maison. Les largeurs peuvent différer de quelques pour cent : prévoir une marge et un test qui compare les deux.

**Critères de validation** — Pour 20 lignes réelles des projets, l’écart entre la largeur mesurée et la largeur détectée sur l’image rendue est inférieur à 3 %. Aucune ligne n’est déclarée hors zone si elle tient à l’image.

### C1 — Formes ajustées à leur texte

**Verdict : accepté.**

**Justification** — C’est la cause directe du travail manuel sur vps-k3s-wireguard : une vingtaine de plaques, cartouches et pastilles élargies une à une dans cinq scènes, et une plaque qui coupait son texte.

**Risques** — Les plaques 3D (`plane`) portent leur texte en texture, en unités du monde et non en pixels. La largeur « ajustée » dépend de la perspective. Ajuster en unités du monde, et vérifier à l’image.

**Critères de validation** — Rejouer le scénario réel : prendre les scènes de vps-k3s-wireguard dans leur version d’avant correction, porter tous les textes à 42 px sans toucher aux largeurs, rendre, et vérifier qu’aucun texte n’est coupé. La détection se fait par comparaison avec un rendu du même texte sans forme.

### C2 — Contrôle du débordement réel

**Verdict : accepté.** Faisable sans dépendance nouvelle.

**Justification** — `Pen` mesure déjà la largeur réelle d’un texte avec sa police. La revue utilise une estimation alors que la mesure existe dans le même crate.

**Risques** — `Pen::width` additionne les avances sans crénage : il n’y a aucune occurrence de `kern` dans le code. L’écart est faible à 42 px, mais il est réel pour les titres.

**Critères de validation** — Le cas cité par le plan (« initié depuis la maison · reste ouvert », plaque de 640) est signalé. Le même texte dans une plaque de 820 doit l’être aussi : à l’image, cette largeur coupait encore la fin du texte, d’où le passage sur deux lignes. Ce second cas est un test de non-régression direct, car une estimation trop généreuse le laisserait passer.

### C3 — Rangées qui se répartissent

**Verdict : à modifier.**

**Justification** — Les scènes ont déjà `layout: stack | grid | free` ([scene/catalogue.rs:58](../crates/kadra-core/src/scene/catalogue.rs)). `stack` empile verticalement et `grid` aligne en colonnes. Il manque une rangée horizontale qui passe à la ligne. Les scènes réelles placent leurs pastilles à la main, en coordonnées absolues, ce qui explique les chevauchements.

Autre point : une case de [TODO §22](TODO.md) reste ouverte. Les éléments rangés par une pile ou une grille ne sont pas jugés pour les zones sûres et les chevauchements. Pousser vers `stack` et `grid` sans fermer cette case réduirait la couverture de la revue.

**Alternative** — Ajouter `layout: row` avec `wrap` et `gap`, réutiliser le placement existant, et fermer d’abord la case ouverte de TODO §22.

**Critères de validation** — Trois pastilles de 380, 420 et 520 de large dans une rangée de 1640 tiennent sur une ligne ; dans une rangée de 1000, elles passent sur deux lignes. Dans les deux cas, la revue juge leurs positions réelles.

### B1 — Clics aux coupes

**Verdict : accepté**, avec une contradiction du modèle à lever.

**Justification** — Vérifié : `Clip.fade_in` et `fade_out` estompent à la fois le son ([sound.rs:66-72](../crates/kadra-core/src/render/graph/sound.rs)) et l’image d’un clip vidéo ([picture.rs:243-254](../crates/kadra-core/src/render/graph/picture.rs), vers le noir). On ne peut donc pas poser un fondu sonore sur un clip filmé sans assombrir l’image. C’est pour cela que les coupes du son de `pq-film.mp4` (Mon short) ont été laissées sans fondu.

Deuxième point : « respecter un choix explicite de coupe franche » demande un état qui n’existe pas, puisque `fade_in: 0` est aussi la valeur par défaut.

**Alternative** — Appliquer le micro-fondu au rendu, sur le son seul, sans toucher au modèle. Pour la coupe franche, ajouter un réglage facultatif `audio_fade: none`, absent par défaut. Séparer plus tard des fondus sonores propres au clip si le besoin se confirme.

**Risques** — Un fondu de 20 ms adoucit une attaque de percussion. Le restreindre aux coupes qui tombent au milieu d’un fichier, et ne pas l’appliquer à une coupe sur un silence (niveau mesuré sous −50 dBFS).

**Critères de validation**

- Mesure objective : à chaque coupe, la discontinuité d’échantillon est inférieure à un seuil (le plus grand saut entre deux échantillons successifs, comparé au voisinage).
- Les images d’une coupe sur un clip filmé sont identiques, pixel pour pixel, avant et après le changement.
- `abrupt_cut` disparaît des huit projets sans action manuelle.

### B2 — Baisse de la musique

**Verdict : à modifier.** La solution est plus simple que ne le laisse penser le plan.

**Justification** — La remontée de la musique entre deux phrases vient du compresseur : `release=400` ms ([sound.rs:150](../crates/kadra-core/src/render/graph/sound.rs)). Les passages masqués corrigés à la main sur warilink, Mon short et vps-k3s-wireguard tombaient tous dans des pauses de voix d’environ 1 s. Viser une « cible de 12 dB de marge » demanderait un gain adaptatif en deux passes, que `sidechaincompress` ne sait pas faire.

**Alternative**

1. Allonger la remontée (`release` de 1 200 à 1 500 ms), qui est un paramètre existant.
2. Si ce n’est pas suffisant, générer des images clés de volume à partir d’`analyze_mix`. Elles se voient sur la timeline, se modifient à la main, et l’aperçu correspond alors à l’export, ce que le ducking simulé en CSS ne garantit pas ([ARCHITECTURE](ARCHITECTURE.md), « L’aperçu est approché »).

**Risques** — Une remontée lente fait « pomper » la musique sur une narration entrecoupée de longues pauses. À tester sur une pause de 3 s.

**Critères de validation**

- Sur les copies d’avant correction des trois projets, `analyze_mix` ne signale aucun passage masqué sans clé posée à la main.
- Pendant une pause de 3 s, la musique regagne au moins 6 dB en moins de 2 s.

### D4 — Raccords sonores dans leur contexte

**Verdict : accepté, priorité basse.**

**Justification** — Les projets réels ont une seule voix off nettoyée. Les ruptures d’ambiance concernent surtout les rushes avec son direct, que l’utilisateur ne monte pas encore.

**Risque** — C’est une nouvelle source de fausses alarmes. Classer en suggestion dès l’origine (A3).

**Critères de validation** — Sur un montage synthétique avec deux ambiances de −40 et −30 dBFS, une suggestion apparaît. Sur deux ambiances de −35 dBFS de textures différentes, aucune alerte (Codex le note justement : le niveau seul ne suffit pas).

### D3 — Avec et sans effet, contre-lecture

**Verdict : à modifier.**

**Justification** — Voir §1.3. « Regarder d’abord à vitesse réelle » est impossible pour Claude. La contre-lecture par un regard indépendant est juste, mais l’« agent indépendant » ne verra lui aussi que des images fixes.

**Alternative** — Donner à Claude des représentations du mouvement et du son :

- une bande de 6 à 8 images rapprochées autour d’une transition (`get_frames` le permet déjà, à condition de prescrire l’échantillonnage) ;
- un spectrogramme ou une forme d’onde en PNG de ±1 s autour d’une coupe.

La contre-lecture à vitesse réelle reste humaine, avec la grille de Codex : trois passages, minutage, problème, correction.

**Critères de validation** — Pour 10 transitions annotées par l’utilisateur (5 réussies, 5 ratées), Claude classe correctement au moins 8 transitions à partir de la bande d’images. Sinon, la vérification du mouvement reste humaine, et le plan doit l’écrire.

### P3 — Réalisme sur preuve visuelle

**Verdict : accepté.**

**Justification** — Le moteur 3D utilise un éclairage Blinn-Phong ([TODO §20](TODO.md)), sans réflexions d’environnement. Cela explique le « métal qui ressemble à du plastique » du tableau. La démarche qui part d’un défaut visible est la bonne.

### §5 — Ordre de réalisation

**Verdict : contesté.**

**Justification** — Le lot « Avant codage » bloque tout (§3). Le lot P1 regroupe neuf actions, dont des réécritures de skills et du moteur de scènes. B1 et B2 sont reportés en P2 alors qu’ils sont peu coûteux et règlent des gestes répétés sur chaque projet.

**Alternative**

| Lot | Contenu | Pourquoi |
| --- | --- | --- |
| 0 — quelques jours | A3 (sévérités alignées sur les niveaux), D2 (finition facultative), B1 (fondu sonore au rendu), B2 (`release`) | Peu de code, grand effet sur l’uniformité et le travail répété |
| 1 | C2 puis B3, A1, A7 puis A6, A5 | La revue mesure au lieu d’estimer, et ses règles arrivent jusqu’à Claude |
| 2 | C1, C3, A2 (profil de mouvement), A4 | Les scènes tiennent seules, et les intentions sont enregistrées |
| 3 | D1a, D3, D4 | Le style, jugé à l’aveugle sur le genre réel (§3) |
| 4 | D1b et les capacités de §4 | Seulement si l’utilisateur monte des rushes filmés |

**Critères de validation** — Chaque lot se termine par :

- les tests ;
- `review_edit` sur le corpus annoté, sans aucune fausse alarme de niveau erreur ;
- un export réel d’au moins deux projets avec mesure du niveau sonore et de la crête ;
- un compte rendu dans `docs/VALIDATION.md`.

## 3. Limites du moteur, de l’architecture MCP et des skills

### Moteur de rendu
- **L’aperçu n’est pas l’export** : proxies, animations refaites en CSS, ducking simulé. L’utilisateur juge son montage sur une approximation. Pour un rendu professionnel, il faut au moins un aperçu fidèle d’un passage court (rendu ffmpeg d’une plage), servi dans l’interface.
- **Fondus liés** : son et image partagent `fade_in` et `fade_out` (B1).
- **Pas de crénage** dans la mesure du texte (C2). C’est à vérifier aussi dans le dessin : un titre de 110 px sans crénage se remarque.
- **3D en Blinn-Phong** sans réflexions d’environnement (P3).
- **Une scène modifiée est entièrement recalculée** : chaque `update_scene` refait tout le `.mov`. Sur vps-k3s-wireguard, huit scènes ont été redessinées pour des changements de taille de texte.

### Architecture MCP
- **`update_scene` exige la scène entière** : 10 à 15 Ko de JSON renvoyés pour changer une largeur. Le risque d’erreur est réel, et le coût en tokens élevé. Un mode correctif (opérations de type JSON Patch sur un chemin) réduirait les deux.
- **Perception limitée** à des images fixes et à des chiffres (§1.3).
- **Instructions statiques** (A6).
- **Pas de point d’entrée pour la vérité terrain** : rien ne permet d’enregistrer qu’une alerte était fausse. Les repères de plage d’A4 couvrent une partie du besoin.

### Skills
- **Des sévérités contraires aux niveaux** (§1.1).
- **Des règles surtout chiffrées, peu de guidage artistique.** Le skill direction donne une cadence, pas de critère pour décider qu’un plan mérite d’être tenu. Le skill motion décrit des courbes, pas quand renoncer à animer.
- **Des valeurs pensées pour la verticale** (A5).
- **Une boucle d’amélioration inactive, et un banc qui ne mesure pas** (§1.2).
- **Une règle sans moyen d’application** : direction recommande les coupes J/L pour 0,1 à 0,3 s, mais pour un rush filmé avec son direct, rien ne permet de décaler le son de l’image d’un même clip. Il n’y a aucune occurrence de `detach`, `unlink` ou `linked`. Hypothèse à vérifier : placer le même média sur une piste audio et baisser le son du clip vidéo. Si c’est possible, le documenter ; sinon, retirer la règle ou ajouter la capacité.

## 4. Capacités manquantes pour un rendu professionnel

Classées par effet attendu sur le genre réel de l’utilisateur, du plus fort au plus faible.

1. **Aperçu fidèle d’un passage** (voir §3). Sans lui, ni l’utilisateur ni le contrôle ne jugent ce qui sera exporté.
2. **Mesure réelle du texte et mise en page automatique** (C1 à C3).
3. **Fondus sonores indépendants de l’image** et coupes J/L sur les rushes avec son direct.
4. **Musique calée sur le montage** : il n’y a pas de détection des temps forts d’une musique importée (les occurrences de `beat` concernent la synthèse). Couper sur le temps, et finir la musique sur une phrase musicale plutôt qu’en fondu, sont des marques de monteur.
5. **Analyse des rushes** : détection des plans, profil de mouvement (A2), netteté, exposition. C’est la condition de D1b.
6. **Correspondance colorimétrique entre plans** : seuls des effets globaux existent, sans LUT ni appariement.
7. **Recadrage 16:9 vers 9:16 qui suit le sujet**, pour « Long vers shorts » : le cadrage est manuel.

Aucune de ces capacités ne doit être construite avant d’avoir été rattachée à un défaut observé sur une vidéo réelle de l’utilisateur. C’est le critère que Codex applique au réalisme 3D, et il vaut ici aussi.

## 5. Critères de validation transversaux

1. **Corpus annoté et figé** : les huit projets, copiés dans `<données>/bench/` avec leur état d’avant correction quand il existe, et les défauts réels annotés par l’utilisateur. Ce dossier sert aussi au banc des skills.
2. **Instantanés de la revue** : la sortie de `review_edit` sur chaque projet du corpus, figée avec insta. Toute différence est relue avant d’être acceptée.
3. **Une fausse alarme, un test** : chaque fausse alarme découverte devient un test unitaire minimal, comme les cinq déjà corrigées.
4. **Mesures objectives** : niveau sonore et crête sur l’export réel, discontinuités aux coupes (B1), marge voix-musique (B2), largeur mesurée contre largeur rendue (C2).
5. **Comportement du modèle** : répétition sur 5 sessions avec un brief fixe, résultat en proportion (A6).
6. **Jugement artistique** : à l’aveugle, ordre tiré au sort et consigné, préférence et instant motivé écrits avant la levée de l’anonymat (§3). Le score n’est jamais montré avant.

## 6. Décisions demandées à l’utilisateur

1. **Le protocole A/B** reste-t-il une condition préalable à tout codage (proposition de Codex), ou seulement l’outil d’évaluation des choix de style (ma proposition) ?
2. **La finition** cesse-t-elle d’être imposée aux nouveaux projets dès maintenant (ma proposition) ou après les essais (proposition de Codex) ?
3. **Quel plancher de lisibilité** reste bloquant pour les textes ? Je propose 28 px en 1080 de large, le confort de 42 px devenant une suggestion.
4. **Les rushes filmés** (interview, publicité) font-ils partie de l’usage visé à court terme ? La réponse décide de D1b et de la section 4.
