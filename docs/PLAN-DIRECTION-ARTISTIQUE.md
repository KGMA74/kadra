# Kadra — Plan d’amélioration des montages

**Plan arrêté selon [les décisions](DECISIONS.md)** · 19 décembre 2026
Révision du plan `815670a` · Code examiné au commit `526b209`

**Objectif** — Obtenir des montages crédibles qui portent la signature du sujet et du réalisateur. Une interview peut tenir sur un regard, une publicité sur le son d’un mécanisme, un tutoriel sur la lisibilité d’un geste. Kadra doit aussi savoir tenir un rythme intense quand le brief le demande.

**Premier lot** — Protéger les retouches, expliciter la portée de la revue et démarrer les projets MCP sans finition.

## 1. Le constat

Les huit projets ont été corrigés jusqu’à zéro erreur de revue. Les difficultés rapportées pendant ces corrections sont les suivantes.

1. **Fausses alertes de la revue.** Cinq causes distinctes, toutes dans le contrôle et non dans les montages. Chacune pousse Claude à « corriger » ce qui n’en avait pas besoin.
2. **Réglages répétés à la main.** Les mêmes gestes, projet après projet : fondus de 0,02 s à chaque coupe de voix, taille des sous-titres réduite pour éviter le bord droit, musique creusée pendant les courtes pauses de la voix.
3. **Mise en page des scènes.** Des cartes, pastilles et cartouches élargies une à une pour qu’un texte de 42 px y tienne. Une plaque coupait la fin de son texte.
4. **Règles pensées pour un seul format.** Les consignes décrivent un short vertical d’environ 60 s. Une partie des projets est en 16:9 et dure plus de deux minutes.
5. **Skills peu lus.** Les six skills sont servis comme ressources MCP, mais rien n’oblige Claude à les lire : Claude Code ne charge pas les ressources de lui-même. Pendant la correction des projets, ce sont les seuils codés dans `review_edit` qui ont guidé le travail, pas les skills. Ces seuils sont recopiés en texte dans les skills : deux sources à garder alignées. La boucle d’amélioration (`propose_skill_change`) n’a jamais servi : `PROPOSALS.md` est vide et aucun skill n’est remplacé localement.

Ces observations montrent où les monteurs ont perdu du temps. Elles laissent ouverte la question centrale du style. Les huit projets ont été corrigés en suivant les alertes du même outil qui les a ensuite déclarés conformes. Pour savoir si les vidéos paraissent naturelles, il faut aussi regarder et écouter de nouveaux montages sans connaître leur score.

## 2. Déjà corrigé

| Problème | Correction | Commit |
| --- | --- | --- |
| Tailles de scène relatives lues comme des pixels | Conversion par la largeur de l’image | `ddbd35e` |
| Contraste jugé sur le thème, pas sur la couleur du texte | Contraste de chaque texte contre le fond | `ddbd35e` |
| Astérisques de mise en couleur comptés dans la largeur | Ignorés dans l’estimation | `7d9097c` |
| Zones des boutons de TikTok appliquées au 16:9 | Réservées aux vidéos verticales | `7d9097c` |
| Clés de volume prises pour du mouvement | Seules les clés visuelles comptent | `526b209` |
| Bruitages posés à la main retirés par la finition | Retrait limité aux médias reconnus comme whooshs par leur nom. Cas manuel restant en A1 | `526b209` |
| Crête de l’export au-dessus de −1 dBTP | Limiteur suréchantillonné | `78015ca` |

## 3. Validation sur vidéos réelles

Les lots démarrent sans préalable A/B. Privilégier un short vertical et une explication en 16:9 à voix off. Attendre un brief réel pour un pilote filmé. Pour les seuls choix de style D1 et D2, comparer à l’aveugle sur un même extrait réel, sans score visible. Consigner compréhension, préférence motivée et temps de reprise. Accepter une égalité ou le rejet des deux versions.

## 4. Chantiers proposés après discussion

Les identifiants A à D reprennent le plan précédent pour faciliter la revue. Les modifications du projet passent par `EditCommand` et restent annulables. L’API MCP conserve les noms et les champs existants.

### P0 — Protéger le travail humain et fiabiliser la revue

**A1. Identifier les clips générés par leur provenance.**

Remplacer seulement les clips marqués par la finition. Un whoosh commence 0,5 s avant la coupe et peut être rogné. Même une signature complète peut désigner une copie manuelle. Reprendre les anciens clips sur liste explicite et annulable, avec retour des identifiants. Les décalages collectifs préservent la provenance, les copies et retouches ciblées sont manuelles.

*Validation* — Sur une piste mixte, activer, recalculer, désactiver puis annuler conserve les clips manuels, leurs positions et leurs réglages, y compris une réutilisation du même fichier audio. Vérifier aussi après sauvegarde et réouverture.

**A2. Distinguer mouvement de la prise, animation et intérêt narratif.**

Le [calcul du rythme](../crates/kadra-core/src/review/pace.rs) sait repérer une animation prévue. Pour estimer le mouvement visible, comparer les images rendues sur la durée du plan. Si elles manquent, indiquer que le mouvement réel reste inconnu. L’accroche relève du visionnage éditorial.

*Validation* — Sur six secondes de noir, un zoom de 4 % ne suffit pas à valider l’accroche. Un travelling sans image clé ne doit pas être déclaré immobile. Modifier seulement le volume laisse le diagnostic visuel inchangé. Un mouvement imperceptible et deux clés visuelles identiques ne suffisent pas à prouver une action.

**A3. Distinguer défaut mesuré, suggestion et contrôle non effectué.**

Réserver les blocages de la proposition d’export par Claude aux défauts techniques confirmés, par exemple un niveau ou une crête hors limite, un texte coupé, caché ou illisible. Une estimation incertaine appelle une vérification. Le rythme, les pauses et les couleurs d’accent relèvent des suggestions. Conserver `score` pour compatibilité et le retirer des décisions créatives.

*Validation* — Une analyse audio impossible apparaît comme « non vérifié ». Un silence volontaire ne dégrade pas le bilan technique. Un texte réellement coupé reste signalé même sur un montage artistiquement apprécié.

**A4. Protéger une intention sur une plage temporelle.**

Un [marqueur actuel](../crates/kadra-core/src/model.rs) désigne un instant. Définir un début, une fin, une intention et une raison facultative. Par exemple, de 12,4 à 15,8 s, conserver la réaction après une révélation. Décider comment la plage suit les coupes avant de figer sa représentation.

*Validation* — Seules les suggestions de rythme concernées sont neutralisées sur la plage. Une saturation audio ou un texte tronqué reste visible. Une coupe avant la réaction, puis son annulation, préserve le lien avec le bon passage.

### P1 — Donner à l’IA les moyens de choisir avant de monter

**D1. Partir du sujet, des prises et du public.**

Réviser ensemble les [consignes de direction](../crates/kadra-mcp/skills/direction/SKILL.md) et le [parcours de montage](../crates/kadra-mcp/src/prompts.rs). Examiner les prises candidates, les regards, les gestes, la continuité lumineuse et sonore. Repérer les moments à préserver avant de couper les silences. Rendre facultatifs l’accroche textuelle et les changements à cadence fixe. Un genre donne des pistes de départ.

*Validation* — Sur les pilotes, pouvoir justifier une coupe et un plan tenu par un détail des rushes. Vérifier le montage brut avant l’habillage. Consigner les décisions impossibles sur images fixes pour D3.

**D2. Proposer la finition en fonction du brief.**

Créer les projets MCP sans finition. Proposer les effets utiles en une phrase et respecter le choix de l’utilisateur. Préserver le rendu des projets déjà enregistrés.

*Validation* — Une interview peut garder un cadre stable sans zoom, grain, vignette ni bruitage ajouté. Une demande de montage énergique reste réalisable.

**A5. Adapter les règles au support.**

Déduire les zones sûres et la taille de lecture du format et de la destination. Distinguer les contraintes de diffusion des choix de rythme. Mettre à jour la présentation du serveur et les consignes de typographie.

*Validation* — Un schéma tenu dans une démonstration 16:9 de 2 min 30 reste lisible sans alerte liée aux boutons d’une application verticale. Vérifier aussi le même contenu en 9:16 sur téléphone.

**A6. Fournir les consignes avant la première action.**

Inclure les principes essentiels dans les instructions initiales du serveur. Fournir les règles spécialisées dans la description des outils ou lors d’une lecture préalable du projet. La réponse de [`create_scene`](../crates/kadra-mcp/src/tools.rs) arrive trop tard pour guider la scène déjà créée. Garder les ressources MCP, versionner les règles et éviter de répéter le texte complet à chaque appel.

*Validation* — Dans une session qui ne lit aucune ressource, vérifier ce que le modèle reçoit avant de préparer la première scène, y compris si son premier appel est directement `create_scene`. Tester également les sous-titres, l’audio et une mise à jour des règles en cours de session.

**A7. Partager les seuils entre le moteur et les consignes.**

Étendre [`Limits`](../crates/kadra-core/src/review.rs) aux valeurs communes, dont le contraste et la marge voix-musique. Dériver le texte servi de la configuration effective, y compris les surcharges de `limits.json` et les modifications acceptées via `propose_skill_change`.

*Validation* — Modifier la taille minimale une seule fois et vérifier par test la règle reçue par Claude et le diagnostic de `review_edit` pour chaque format. Distinguer les limites mesurables des exemples de réalisation.

### P1 — Garantir la lisibilité des scènes

**B3. Dimensionner les sous-titres sans sacrifier la lecture.**

Mesurer la largeur réelle, chercher une coupure de ligne naturelle, puis répartir le texte dans le temps si nécessaire. Réduire la taille seulement jusqu’au minimum lisible. Si aucune solution ne respecte les contraintes, signaler le conflit.

*Validation* — Tester des lignes de 20 caractères larges et étroits, des noms longs et les deux orientations. Aucun dépassement silencieux ni réduction sous le seuil.

**C1. Formes ajustées à leur texte.**

Les cartes, pastilles, plaques 3D et cartouches prennent la largeur de leur texte, plus une marge fixe. Au-delà d’une largeur maximale, le texte passe à la ligne et la forme grandit en hauteur. Une largeur donnée explicitement reste respectée.
*Fini quand :* les textes restent entiers à la taille minimale. Si une largeur imposée rend la mise en page impossible, le conflit est explicite.

**C2. Contrôle du débordement réel.**

La revue compare la largeur mesurée du texte, avec sa police, à celle de la forme qui le contient, au lieu de l’estimer.
*Fini quand :* la plaque « initié depuis la maison · reste ouvert » de 640 de large est signalée comme coupée.

**C3. Rangées qui se répartissent.**

Un groupe de pastilles ou de cartouches côte à côte se répartit sur la largeur disponible et passe sur plusieurs lignes s’il manque de place.
*Fini quand :* trois pastilles agrandies ne se chevauchent plus.

### P2 — Automatiser le son sans effacer les gestes

**B1. Prévenir les clics aux coupes.**

Prévoir par bord le mode automatique, désactivé ou manuel. Tester un micro-fondu de 20 ms comme point de départ sur les coupes à risque. Respecter un réglage manuel, y compris un choix explicite de coupe franche. Préserver les attaques utiles et appliquer le traitement au son seul. La revue doit tenir compte du fondu réellement rendu.

*Validation* — Écouter une coupe de voix, une consonne, un impact et un raccord musical avant et après. Vérifier l’absence de clic, la netteté des attaques et la stabilité de l’image. Comparer les versions avant correction des huit projets lorsqu’elles existent.

**B2. Adapter la baisse de musique au mixage.**

Mesurer la marge entre voix et musique. Tester une cible de 12 dB de marge et un maintien pendant les pauses de moins de 1,5 s. Une marge cible de 12 dB ne signifie pas qu’il faut retirer 12 dB à chaque morceau. Respecter les réglages manuels.

*Validation* — Tester une voix faible, une musique déjà discrète, une piste voix vide et une narration entrecoupée. Vérifier avec `analyze_mix` et à l’écoute que la parole reste claire, que le niveau ne pompe pas et que la musique reprend sa place pendant une pause longue.

**D4. Écouter les raccords dans leur contexte.**

Tester un écart de 6 dB comme indice de rupture d’ambiance. Écouter de part et d’autre de la coupe, d’abord sans musique puis dans le mixage complet. Vérifier la perspective sonore, la continuité du bruit de fond et la synchronisation des gestes.

*Validation* — Distinguer une rupture involontaire dans une même pièce, un changement de lieu assumé et deux ambiances de niveau comparable mais de texture différente. Un écart de niveau seul ne bloque pas l’export.

### P2 — Vérifier les séquences en mouvement

**D3. Comparer avec et sans effet, puis organiser une contre-lecture.**

Pour un habillage important ou un raccord incertain, comparer deux courts extraits qui commencent avant et finissent après l’intervention. Garder le même contexte sonore pour juger une modification visuelle. Regarder d’abord à vitesse réelle, puis examiner les images utiles au diagnostic. Pendant les pilotes, une personne peut visionner les exports. Si l’IA ne reçoit que des images fixes, préciser ce qu’elle ne peut pas vérifier.

Confier la contre-lecture à un regard indépendant avec le brief et le rendu, sans les justifications du montage ni le score. Demander jusqu’à trois passages à revoir, leur minutage, le problème perçu et une correction possible. Une deuxième architecture d’agents reste à justifier par les résultats.

*Validation* — Comparer une transition, une animation et un raccord son-image. Pouvoir retenir la version sans effet, justifier une décision par le visionnage et vérifier la correction dans la séquence complète.

### P3 — Investir dans le réalisme sur preuve visuelle

À traiter seulement sur un défaut visible et reproductible, avec un extrait et le résultat attendu :

| Symptôme | Première vérification | Si le problème persiste |
| --- | --- | --- |
| Un objet ajouté semble flotter | Contact, perspective, direction des ombres, occultation | Ombres de contact |
| Le métal ressemble à du plastique | Reflets, rugosité, éclairage | Comparer à un rendu spécialisé sur un même plan |
| Un mouvement paraît artificiel | Trajectoire, accélération, flou en lecture réelle | Courbes et flou de mouvement |

Avant d’envisager Blender/Cycles, comparer le même plan avec le rendu actuel et un rendu spécialisé. Exiger un gain visible sur le support cible et relever le temps de calcul, le matériel nécessaire et la facilité de reprise. Aucune intégration n’est décidée.

## 5. Ordre de réalisation

| Lot | Travaux |
| --- | --- |
| 0 | A3, A1, couverture du banc, D2 |
| 1 | B1, essai B2, C2 puis B3 |
| 2 | A5, A7 puis A6, D1a et comparaison de style D2 |
| 3 | C1, positions calculées puis C3, A2 et A4 |
| 4 | D3 approfondi, D4, D1b et P3 selon les besoins |

### Précisions pour les lots suivants

- A3 et C2 réservent les erreurs aux mesures hors limite et aux défauts avérés. Une taille sous le seuil de confort relatif mérite un avertissement, sans plancher absolu.
- B3 et C2 utilisent `Ink::width`. Le crénage manque à la mesure comme au dessin.
- B2 mesure le masquage sur les fenêtres parlées. La remontée en 400 ms reste une hypothèse à tester.
- Pour un raccord J/L, placer le même média sur une piste audio et rendre la piste vidéo muette.
- Les niveaux et la saturation se règlent déjà par clip dans `look`.
- Avec `update_scene`, la description complète reste facultative sauf pour modifier un élément interne.
