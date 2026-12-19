# Kadra — Plan d’amélioration des montages

**Proposition à débattre avant tout développement** · 19 décembre 2026
Révision du plan `815670a` · Code examiné au commit `526b209`

**Objectif** — Obtenir des montages crédibles qui portent la signature du sujet et du réalisateur. Une interview peut tenir sur un regard, une publicité sur le son d’un mécanisme, un tutoriel sur la lisibilité d’un geste. Kadra doit aussi savoir tenir un rythme intense quand le brief le demande.

**Première décision** — Choisir un film pilote et définir ce que son public doit comprendre ou ressentir. Comparer deux montages avec les outils actuels avant de changer les réglages par défaut.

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

## 3. P0 — Définir la qualité avant de modifier le moteur

### Deux ensembles de projets, deux décisions

- **Les huit projets existants** servent à vérifier la non-régression. Conserver les versions avant correction si elles existent, les rendus validés, les défauts connus et les interventions humaines. Un projet déjà corrigé à la main ne permet pas de prouver qu’une automatisation aurait suffi. Si l’original manque, recréer le problème dans une copie et le signaler.
- **Des rushes inédits** servent à évaluer les choix de réalisation. Pour chaque film, sélectionner une référence professionnelle et décrire deux qualités observables à étudier. Réserver un autre lot, jamais utilisé pour régler Kadra, pour confirmer les résultats avant de généraliser une règle.

### Trois films pilotes proposés

| Film | Question posée au public | Décision de montage à éprouver | Signe d’échec |
| --- | --- | --- | --- |
| Publicité horlogère, 15 à 20 s | Quel détail vous a fait sentir la précision du geste ? | Garder le déclic et l’arrêt des doigts avant de révéler la montre | Un bruitage masque le déclic ou un reflet saute au raccord |
| Portrait documentaire, 35 à 50 s | À quel moment l’émotion change-t-elle ? | Tenir le regard ou raccourcir la respiration avant une réponse | Une coupe change le sens de la réponse ou rompt l’ambiance |
| Démonstration logicielle en 16:9, 2 à 3 min | Pouvez-vous refaire la manipulation ? | Garder le cadre stable pendant une étape complexe | Un titre cache le résultat ou le spectateur perd le curseur |

### Protocole A/B réalisable sans développement

1. Fixer le brief, les rushes, la référence, le format de diffusion, le temps de travail et le budget de corrections avant l’essai.
2. **A** suit le parcours actuel, contrôle visuel compris. **B** repart des mêmes sources dans un projet séparé avec une fiche de réalisation et la liberté de déroger aux habitudes de rythme. La fiche peut rester dans la conversation.
3. Exporter au même format et à un niveau d’écoute comparable. Masquer l’origine des versions et alterner l’ordre de présentation. Commencer à vitesse normale avec le son sur l’appareil de diffusion prévu.
4. Demander séparément à des spectateurs du public visé et à un monteur ce qu’ils ont retenu, puis leur préférence. Accepter « équivalentes » et « aucune ». Recueillir un passage précis qui motive leur réponse avant de montrer les scores.
5. Consigner pour chaque film la compréhension, les instants jugés artificiels, les défauts techniques, les minutes de reprise et les choix humains conservés. Une préférence esthétique ne compense pas une démonstration impossible à suivre ou un propos déformé.

**Exemple de fiche pour B** — Faire ressentir la précision de l’horlogère. Privilégier la prise où le reflet révèle le métal brossé. Conserver l’immobilité des doigts avant le déclic. Essayer le raccord sans musique. Réserver le nom du produit pour la révélation. Si la prise manque, signaler la limite et proposer une autre idée fondée sur les images disponibles.

**Décision après les essais** — Si B est préférée sur au moins deux films pour des raisons liées au brief, sans perte de compréhension et dans le budget convenu, la tester sur le lot réservé. Inclure un brief volontairement énergique pour détecter un biais vers la sobriété. Si A gagne sur un genre, préserver cette approche. Si les avis divergent, isoler un seul facteur au prochain essai, par exemple le choix des prises, le son ou la finition. Trois films donnent une orientation et ne suffisent pas à établir une préférence générale.

## 4. Chantiers proposés après discussion

Les identifiants A à D reprennent le plan précédent pour faciliter la revue. Les modifications du projet passent par `EditCommand` et restent annulables. L’API MCP conserve les noms et les champs existants.

### P0 — Protéger le travail humain et fiabiliser la revue

**A1. Identifier les clips générés par leur provenance.**

La [synchronisation actuelle](../crates/kadra-core/src/engine/finish.rs) reconnaît encore un whoosh par le nom du fichier. Enregistrer l’origine sur le clip. Préserver les clips anciens d’origine incertaine. Une copie, un déplacement ou une retouche manuelle retire au générateur le droit de remplacer le clip.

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

Sur les nouveaux projets, tester une base neutre face à la finition actuelle. Proposer les effets utiles en une phrase et respecter le choix de l’utilisateur. Préserver le rendu des projets déjà enregistrés.

*Validation* — Une interview peut garder un cadre stable sans zoom, grain, vignette ni bruitage ajouté. Une demande de montage énergique reste réalisable. Le changement de défaut dépend du protocole A/B.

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

Tester un micro-fondu de 20 ms comme point de départ sur les coupes à risque. Respecter un réglage manuel, y compris un choix explicite de coupe franche. Préserver les attaques utiles et appliquer le traitement au son seul. La revue doit tenir compte du fondu réellement rendu.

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

## 5. Ordre de réalisation et critères de passage

| Lot | Travaux | Condition pour poursuivre |
| --- | --- | --- |
| Avant codage | Choisir le premier film, sa référence et le budget de reprise. Réaliser la première comparaison A/B | Identifier un problème de réalisation à un instant précis et décider ce qui relève des sources, des consignes ou du moteur |
| P0 | A1 à A4 et constitution des deux ensembles de projets | Les retouches humaines sont conservées et les contrôles manquants sont visibles |
| P1 | D1, D2, A5 à A7, B3, C1 à C3 | Les consignes précèdent les actions, les formats restent lisibles et les choix de style sont évalués sur les trois films |
| P2 | B1, B2, D4 et D3 | Écoute comparative et visionnage en mouvement confirment le gain sans reprise excessive |
| P3 | Réalisme ciblé | Un défaut reproductible justifie l’investissement et un extrait comparatif montre le gain |

À chaque lot, rejouer les huit projets et documenter toute nouvelle erreur ou retouche. Le [banc d’essai actuel](../crates/kadra-core/src/engine/review.rs) travaille sans rendu avec des mesures par défaut. Compléter les contrôles statiques par une revue avec mesures et un véritable export pour les changements touchant le mixage, la crête, la lisibilité ou le mouvement. Comparer au rendu de référence. Mettre à jour [le suivi](TODO.md) et [l’architecture](ARCHITECTURE.md) au moment de l’implémentation.

## 6. Décisions à débattre avant le premier lot

1. Quel film doit convaincre en premier, auprès de quel public et sur quel écran ?
2. Sans brief détaillé, veut-on une base neutre, une proposition argumentée ou deux variantes courtes ?
3. Une intervention humaine doit-elle toujours protéger un clip généré des recalculs ultérieurs ? Comment remettre ce clip sous contrôle automatique ?
4. Quels défauts techniques doivent empêcher Claude de proposer l’export, et qui tranche lorsqu’une mesure est impossible ?
5. Quel budget de calcul et de reprise humaine accepte-t-on par minute livrée, et sur quel matériel ?
