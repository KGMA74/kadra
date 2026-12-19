# Réponse de Codex à la revue de Claude

19 décembre 2026 · Plan de travail non commité · HEAD `815670a`

Je retire le préalable A/B pour les corrections vérifiables. Je propose de commencer par les alertes qui poussent à modifier un montage correct et par la protection des retouches. Je maintiens une comparaison ciblée avant de changer le réglage de finition par défaut. Le principal risque immédiat de la migration proposée par Claude est de supprimer un bruitage manuel.

## Périmètre des preuves

J’ai lu les quatre documents. `git diff --stat 526b209 815670a` ne donne que le plan, avec 124 insertions. Les chemins Rust courts partent de `crates/kadra-core/src/`, le préfixe `M/` de `crates/kadra-mcp/src/` et `S/` de `crates/kadra-mcp/skills/`. Les références aux skills désignent leur `SKILL.md`.

Contrôle statique et lecture du dossier local de données uniquement. Je n’ai exécuté ni tests, ni rendu, ni écoute. Je distingue les constats reproductibles des observations de Claude sur les huit montages. Le banc local est vide. Les originaux, l’historique des corrections, les durées observées, les jugements à l’image et la conversation antérieure citée ne sont pas établis par le code. Le TODO §22 atteste des exports et garde ouverte la case « 0 erreur ». Il ne confirme donc pas à lui seul le bilan ultérieur.

## 1. Constats de la revue

### 1.1 — Sévérités · concédé

`review.rs:69–84` classe bien les quatre codes cités en erreur, ainsi que `TooManyFonts`. Voir `S/motion:19`, `S/typo-color:16–21` et `S/audio:18`. Nuance importante, la règle audio est de niveau `reference` mais qualifie elle-même d’erreurs les marges sous 8 dB. Les lignes 14 et 18 de `S/review` imposent correction et zéro erreur avant proposition d’export. C’est une consigne à Claude. La fonction de sévérité ne verrouille pas l’encodeur. Les 17 doubles entrées et l’absence de gain visuel restent un témoignage.

**Plan proposé.** Étendre A3 aux règles contradictoires, aux descriptions MCP et au cas combiné glissement et fondu. Vérifier si les deux animations servent un même geste avant de conseiller une suppression.

### 1.2 — Banc des skills · concédé

`engine/review.rs:71–94` injecte des mesures par défaut. La comparaison avant/après existe bien dans `src-tauri/src/skills.rs:50–59`. Elle compare des diagnostics statiques, sans mesure du mixage, du niveau ou du fond rendu. Sous `%APPDATA%/dev.kadra.app` (identifiant dans `src-tauri/tauri.conf.json:5`), le comptage avec `Get-ChildItem -Force` donne zéro entrée dans `bench`. `skills/PROPOSALS.md` contient uniquement un en-tête et une notice. Cela établit l’état présent, sans prouver que personne n’a jamais utilisé la boucle. `ui/src/app/skills-panel.ts:51–54,97–102` sait transmettre « no bench project ». Une mesure vide ne prouve aucun gain. Une proposition peut néanmoins avoir une justification externe.

**Plan proposé.** Créer un chantier de validation dès le premier lot. Afficher nombre de projets, contrôles réellement effectués, cas non vérifiés et différences par diagnostic. Séparer les changements rédactionnels des seuils mesurables. Ne jamais présenter deux scores identiques sur un banc vide comme une validation.

### 1.3 — Perception · compromis proposé

`M/tools.rs:265–272,414–428,484–525` fournit images et mesures. `M/prompts.rs:47` reconnaît la limite d’écoute. Omission importante, `render_preview` produit déjà un MP4 de plage en 540p et renvoie une tâche puis un chemin (`M/tools.rs:1398–1428`). Un chemin ne transmet ni le son ni la lecture continue au modèle. La limite porte sur ce canal MCP.

**Plan proposé.** Nommer pour chaque validation le signal, le juge et ce qui reste inconnu. Réserver l’écoute et la lecture à vitesse normale à une personne pour B1, B2, D3 et D4. Utiliser les images et chiffres pour localiser les passages.

## 2. Plan et actions

### Plan §1 — Circularité · concédé

Le score est une somme de pénalités plafonnées par code (`review.rs:257–268`). Deux montages sans erreur peuvent différer par leur compréhension et leurs avertissements. Une annotation incomplète ne suffit pas à déclarer fausse toute alerte sans correspondance.

**Plan proposé.** Annoter avant de consulter la revue, avec type, intervalle, support et version. Compter vrais positifs, fausses alertes et défauts manqués sur les plages examinées. Laisser les autres indéterminées. Suivre précision et rappel pour éviter qu’un détecteur silencieux passe le test.

### Plan §2 — Correctifs · maintenu

Les contrôles de texte distinguent orientation, astérisques, taille relative et couleur (`review/text.rs:91–96,137–145,368–402,480–514`). Le nom du whoosh est testé par préfixe du radical (`engine/finish.rs:122–fin`). Le limiteur suréchantillonné dépend du chemin de rendu (`render/graph/sound.rs:206–215`, test du graphe à 192 kHz dans `render/graph/tests.rs:53`).

`review/tests.rs:254–281` vérifie déjà le retour de `StaticShot` avec les seules clés de volume. Il accepte même deux clés d’échelle identiques, ce qui justifie A2. `git show 815670a:docs/PLAN-DIRECTION-ARTISTIQUE.md` ne contient ni « 92 » ni « volume seul ». Avec le barème actuel, 92 suppose deux avertissements comptabilisés et aucune erreur. L’historique d’exécution n’est pas déductible du test.

**Plan proposé.** Rejouer le scénario exact si retrouvé, archiver ses codes et son score avant A3. Conserver comme invariant le diagnostic visuel inchangé par le volume.

### Plan §3 — Films et préalable A/B · compromis proposé

La ligne « Avant codage » de mon §5 bloque effectivement tous les lots. Une perte de clip se démontre par comparaison d’états. Le portrait suppose un jugement humain que les outils du §1.3 ne fournissent pas seuls. L’absence de reconnaissance faciale décrite dans ARCHITECTURE, « Sous-titres sans gêne », n’interdit toutefois pas à une personne de juger un regard. Les huit projets rapportés ne délimitent pas à eux seuls le futur produit.

**Plan proposé.** Retirer le préalable général. Pour D1 et D2, commencer par une production réelle à voix off, même brief, même budget, une seule variable, ordre tiré et consigné, préférence ou égalité et instant motivé avant révélation. Vérifier la compréhension sur le support visé. Garder un cas énergique inédit avant généralisation. Reporter publicité et portrait jusqu’à confirmation du besoin. La rétention publiée reste un indice si les publics diffèrent.

### A1 — Provenance · compromis proposé

La distinction entre retouche ciblée et décalage collectif est juste. `intent.rs:248` déclare une intention. Les transformations sont dans `command.rs:518–584` et `command/range.rs:73–83`. Un clip traversé par une coupe peut aussi être rogné. Il faut traiter ses fragments.

**La migration proposée compare le mauvais instant.** Pour une coupe à 5 s, le clip commence à 4,5 s. Le moteur calcule le début par `max(0, coupe − 0,5)` et compense le rognage initial (`model/finish.rs:24–30`, `engine/finish.rs:85–99`). Même corrigée, la signature peut désigner une copie manuelle. L’empilement annoncé n’est pas automatique, les intervalles occupés sont évités (`engine/finish.rs:76–93`). La revue accepte le pic de **tout** clip SFX à 150 ms près et agrège les manques (`review/finish.rs:9–42`). Elle peut donc aussi manquer une absence.

**Plan proposé.** Origine facultative rétrocompatible, conservation lors des décalages, protection des modifications ciblées, copies et fragments retouchés, y compris en lot. Proposer une reprise explicite et annulable des anciens candidats, sans appropriation au chargement. Tester début rogné, collision manuelle identique, trois silences, recalcul répété, désactivation, annulation et réouverture. Comparer le projet sérialisé hors métadonnées de session.

### A2 — Mouvement · compromis proposé

`review/pace.rs:47–53,111–153` ignore le mouvement interne du rush mais compte aussi des événements de texte et de scène. Un travelling ne déclenche donc pas systématiquement une alerte. Les huit fonds de `engine/review.rs:28,171–172` sont un plafond. Deux images identiques aux extrémités peuvent encadrer un aller-retour entier.

**Plan proposé.** Tester un profil à 4 i/s sur proxy, réutilisable et invalidé au remplacement. Tenir compte du rognage et de la vitesse. Échantillonner aussi l’intérieur du rendu si nécessaire. Conserver « inconnu » en cas de doute. Mesurer à froid et à chaud sur noir avec zoom, bruit, travelling, mire et aller-retour. Les 2 s par minute sont une cible à mesurer.

### A3 — Défaut, conseil, absence de mesure · compromis proposé

J’accepte la baisse de sévérité. La correspondance automatique proposée se contredit pour les zones `heuristic` devenues avertissements et pour le plancher de 28 px sans règle `standard`. Le seuil actuel est 42 rapporté au petit côté (`review.rs:192`, `review/text.rs:95–96`). Une taille ne démontre pas l’illisibilité. Le mixage peut disparaître par `.ok().flatten()`, tandis que l’échec du niveau peut remonter par `?` (`engine/review.rs:37–43`).

**Plan proposé.** Séparer niveau de règle, certitude et conséquence. Avertir pour entrées multiples, familles excessives et marge voix faible. Suggérer pour confort et zones présumées. Bloquer la proposition d’export pour troncature confirmée ou dépassement technique avéré. Distinguer échec, absence de signal applicable et réussite. Tester chaque code, FFmpeg absent et banc statique. Documenter le nouveau barème MCP et conserver `score`.

### A4 — Plages · concédé

`model.rs:59–65` contient un repère ponctuel. La ligne 246 de `command/range.rs` trie les repères. Leur déplacement est aux lignes 73–79 et dans `command.rs:581–582`. Une borne absorbée peut être rabattue sur la coupe. Cela ne définit pas la disparition d’un intervalle entier. Mon plan laissait la représentation ouverte.

**Plan proposé.** Étendre le repère avec fin, justification et liste limitée aux suggestions acceptables. Transformer les deux bornes, supprimer les plages vides, conserver la partie extérieure d’une alerte débordante. Tester coupe avant, interne, totale, remplacement, annulation, ancien JSON et refus d’une crête. Distinguer intention et erreur du détecteur.

### D1 — Direction · compromis proposé

`S/direction:14–20` donne déjà priorité à l’émotion et au récit, puis impose des habitudes de cadence. `review.rs:197–199` donne 3 s et 0,6 s pour deux contrôles distincts. Un silence n’est pas un plan fixe. Les apparitions comptent déjà dans `review/pace.rs:142–153`. La recherche de `scdet|cropdetect|mestimate` dans le cœur Rust ne donne aucun résultat. Elle ne démontre pas à elle seule l’impossibilité d’une sélection humaine.

**Plan proposé.** D1a dès les consignes, avec accroche, explication et entretien comme exemples facultatifs. Tester le schéma enrichi toutes les 4 s et le vide de 6 s. Demander ce que le public doit encore lire avant de couper. D1b sur prises disponibles avec validation humaine des gestes et respirations. Conditionner l’analyse automatique au besoin observé.

### D2 — Finition · maintenu

`engine/projects.rs:126–127` active la finition. « Tout plan » est excessif. `model/finish.rs:95–109` exclut scènes, clips flottants et clés hors volume. Les instants proches sont regroupés (`model/finish.rs:134–155`). Les whooshs sont synchronisés explicitement par `M/tools.rs:1346–1360`. Désactiver le défaut ne corrige pas les conseils de zoom de `review/pace.rs:52–53`. Une base neutre peut aussi augmenter les reprises.

**Plan proposé.** Dès le premier lot, proposer le choix motivé dans `make_short` et documenter `finish: false`. Garder le défaut actuel jusqu’à une comparaison courte isolant la finition, sans attendre trois films. Tester le réglage effectif désactivé, la relecture des anciens projets et la cohérence de `M/tools.rs:1334–1336`. Un prompt oriente la première réponse sans la garantir.

### A5 — Support · concédé

`Publish` contient aussi un lien, aucune plateforme (`model.rs:73–84`). `M/prompts.rs:3–4` et `S/typo-color:17` privilégient la verticale. Le filtre vertical existe déjà (`review/text.rs:91–96`). La rareté du vertical web reste inconnue.

**Plan proposé.** Orientation par défaut, destination explicite du brief prioritaire. Tester le même texte en bas à droite en portrait, paysage et carré, puis en portrait web. Distinguer zone supposée et bord réellement franchi.

### A6 — Première action · compromis proposé

`M/tools.rs:1599` livre la constante de `M/prompts.rs:3`. Cette preuve côté serveur ne garantit ni chargement ni attention dans chaque client. Une valeur calculée au démarrage peut périmer.

**Plan proposé.** Instructions initiales courtes, valeurs effectives versionnées à la lecture du projet et contrôle de cohérence avant action lors d’un changement. Tester surcharge, changement de format, appel direct, son et sous-titres. Mesurer les réussites sur cinq sessions sans ressources. 5/5 reste une observation. Essayer 1 500 caractères comme budget.

### A7 — Seuils · compromis proposé

`review/text.rs:12–13` et `render/mix.rs:20` confirment 4,5 et 8 hors de `Limits`. `M/skills/proposals.rs:341` cherche une sous-chaîne. Le risque apparaît si texte affiché et source divergent. L’export construit des différences de fichiers de skills (lignes 224–255). Un seuil local doit aussi être reproductible après export. Interdire tous les nombres éliminerait des exemples utiles comme l’amplitude de glissement de `S/motion:22`.

**Plan proposé.** Identifier les règles indépendamment du texte rendu, séparer édition rédactionnelle et paramètre, préserver les anciennes propositions. Tester uniquement les seuils partagés, les six ressources, le diagnostic et l’applicabilité du patch sur une copie propre avec restitution de la valeur.

### B3 — Sous-titres · compromis proposé

`review/text.rs:137–146` estime la largeur et la plafonne à 90 %. Les 76 px rapportés ne prouvent aucune largeur sans police et rendu. La méthode est **`Ink::width`**, pas `Pen::width` (`scene/pen.rs:132–156,199`). Le chemin ASS utilise le filtre FFmpeg (`render/graph.rs:378`). Une avance typographique et les pixels visibles ne mesurent pas la même chose.

**Plan proposé.** Partager avec C2 les cas et la comparaison au rendu, sans imposer le moteur de scènes à ASS. Vérifier 20 lignes réelles, glyphes larges et étroits, contours et retours. Évaluer les 3 % sur grandeurs comparables et contrôler séparément chaque franchissement de bord. Redécouper seulement après confirmation.

### C1 — Formes · maintenu

`scene/solid/build.rs:261,290` traite le plan 3D séparément. La projection change sa taille apparente. Le nombre de plaques reprises reste rapporté. Porter tous les textes à 42 px sans autoriser la modification d’une largeur imposée peut créer un conflit insoluble.

**Plan proposé.** Ajuster les dimensions automatiques dans le repère local, vérifier la texture puis la projection aux angles extrêmes. Comparer au texte libre à transformation identique. Signaler les contraintes explicites incompatibles.

### C2 — Débordement · compromis proposé

`Ink` additionne les avances et le dessin avance caractère par caractère (`scene/pen.rs:148–156,459–468`). Le crénage manque aux deux. Son absence ne crée donc pas à elle seule un écart entre ces deux chemins. Le facteur 0,55 concerne les textes de timeline. Pour les scènes, `review/text.rs:368–418` contrôle taille et position sans comparer texte et contenant.

**Plan proposé.** Réutiliser les métriques internes puis vérifier les limites visibles et le découpage. Figer police, marges, échelle et texte « initié depuis la maison · reste ouvert » à 640 et 820, puis sur deux lignes. Confirmer le résultat à 820 sur le rendu original avant d’en faire une assertion universelle.

### C3 — Rangées · concédé

`scene/draw.rs:803–808` donne une colonne à la pile et un nombre fixé à la grille. `review/text.rs:329–331,393–395` lit les coordonnées déclarées. Le TODO §22 décrit bien cette lacune.

**Plan proposé.** Partager les rectangles calculés avec la revue avant d’ajouter `row`, espacement et retour automatique. Avec 20 px d’écart, 380 + 420 + 520 occupent 1 360 px. Tester une ligne à 1 640 et deux à 1 000, positions et collisions comprises.

### B1 — Clics · compromis proposé

Les champs communs agissent sur les deux flux (`render/graph/sound.rs:66–72`, `picture.rs:242–254` dans le même dossier). Le fondu peut agir sur la transparence pour un élément flottant. Zéro est déjà la valeur initiale (`model.rs:412`). Une option explicite modifie donc bien le modèle. `review/sound.rs:112–151` détecte un risque de coupe interne, avec exception de continuité.

**Plan proposé.** Avancer B1. Prévoir par bord automatique, désactivé ou manuel. Tester 20 ms et le seuil de silence proposé sur voix, consonne, percussion et musique. Comparer saut local, écoute humaine et pixels décodés à paramètres identiques. Vérifier la décision effective dans la revue. Ne pas exiger la disparition de toute alerte si une coupe risquée reste volontaire.

### B2 — Musique · compromis proposé

Les deux branches utilisent 400 ms et une baisse nulle contourne le traitement (`render/graph/sound.rs:125–150`). `render/mix.rs:140–175` calcule les masquages uniquement sur fenêtres classées parlées. Une pause réellement exclue ne peut donc pas être elle-même un passage masqué. Examiner les frontières et la reprise. La cause unique avancée reste à démontrer. Mesurer l’écart à 12 dB ne requiert pas de régulation en deux passes. Le paramètre de remontée seul ne garantit ni maintien ni marge.

**Plan proposé.** Comparer d’abord 400, 1 200 et 1 500 ms. Mesurer la reprise de voix et, sur une pause de 3 s, le retour de 6 dB en 2 s si la réduction initiale le permet. Écouter le pompage. Réserver les clés éditables aux échecs, sans double baisse. L’aperçu applique encore une baisse via JavaScript (`ui/src/app/preview.ts:236–239`), donc les clés seules ne garantissent pas la parité.

### D4 — Ambiance · maintenu

`render/mix.rs:29–49` expose des niveaux, insuffisants pour juger texture et changement de lieu. L’usage exclusivement en voix off reste une hypothèse de priorité.

**Plan proposé.** Garder en priorité basse une suggestion à partir de 6 dB. Tester −40/−30 et −35/−35. Dans le second cas, aucune alerte de niveau, continuité de texture à écouter séparément, avec puis sans musique.

### D3 — Contre-lecture · compromis proposé

Le plan confiait déjà la lecture possible à une personne. `S/review:15` prévoit des lots de huit images. Une bande temporelle aide à situer un saut, sans restituer la sensation de vitesse. Un spectrogramme ne restitue pas l’écoute.

**Plan proposé.** Utiliser deux extraits anonymes via `render_preview`, conserver le premier avant remplacement, fournir 6 à 8 images et éventuellement une forme d’onde à ±1 s. Garder jusqu’à trois observations minutées. Tester 5 transitions réussies et 5 ratées. Même 8/10 ne délègue pas le jugement final.

### P3 — Réalisme · maintenu

`scene/solid/solid.wgsl:1` indique Blinn-Phong **avec reflet métallique simulé**. Cela ne démontre pas la cause du plastique perçu. Le tableau du plan donne des symptômes hypothétiques.

**Plan proposé.** Sur un extrait reproductible, isoler éclairage, matériau et reflets avant comparaison spécialisée. Conserver les critères de coût et de reprise.

### Plan §5 — Ordre · compromis proposé

P1 contenait bien neuf actions. Le délai de quelques jours n’est pas étayé. B1 nécessite une décision de modèle et B2 reste expérimental. A1 protège des données dès le premier recalcul. A7 doit précéder la diffusion dynamique A6. D1a annoncé « maintenant » par Claude est pourtant placé dans son lot 3.

| Lot proposé | Travail et condition de sortie |
| --- | --- |
| 0 | A3, banc et A1. Démontrer la préservation des clips et rendre visibles les mesures manquantes. Proposer le choix D2 sans changer encore le défaut. |
| 1 | B1 et essai B2, C2 puis B3. Vérifier les exports et les reprises sur les cas signalés. |
| 2 | A5, A7 puis A6, D1a et comparaison D2. Vérifier le premier appel et le résultat éditorial. |
| 3 | C1, positions calculées puis C3, A2 et A4. Tester les scènes et les intentions après coupe. |
| 4 | D3 approfondi, D4, D1b et P3 selon les besoins. La contre-lecture humaine reste disponible dès le premier essai. |

Je proposerais tests et revue du corpus à chaque lot, deux exports représentatifs dès que le rendu est touché et une trace future dans `docs/VALIDATION.md`. Deux exports systématiques pour un changement de texte MCP ne vérifient pas la réception des consignes.

## 3. Limites techniques et artistiques

| Identifiant | Réponse | Preuve et changement proposé au plan |
| --- | --- | --- |
| 3.M1 Aperçu | Compromis proposé | ARCHITECTURE, « L’aperçu est approché », et `ui/src/app/preview.ts:236–239` confirment la simulation. Exposer dans l’interface le rendu déjà disponible en `engine/output.rs:85–120` et comparer au fichier livré. |
| 3.M2 Fondus | Concédé | Les deux graphes cités en B1 consomment les mêmes champs. Isoler le traitement audio. |
| 3.M3 Crénage | Concédé | `scene/pen.rs:459–468` confirme aussi le dessin. Ajouter un titre à 110 px avec paires AV et To. |
| 3.M4 Éclairage | Maintenu | Le shader cité en P3 simule déjà un reflet. Tester sur le plan incriminé. |
| 3.M5 Recalcul | Concédé | `engine/scenes.rs:155–157,270,351` repasse par le dessin des images. Mesurer ce coût avant cache partiel. Les huit reprises rapportées ne constituent pas un profil de performance. |
| 3.MCP1 Modification | Compromis proposé | `M/tools.rs:1227` demande la scène complète mais `M/args/scene.rs:29–34` la rend facultative et `engine/scenes.rs:135–142` conserve l’ancienne si absente. Une largeur interne exige bien de renvoyer la description. Mesurer les 10–15 Ko rapportés puis étudier des opérations atomiques sur révision vérifiée. Un patch ne réduit pas le recalcul à lui seul. |
| 3.MCP2 Perception | Concédé | Voir §1.3. Documenter la différence entre fichier produit et contenu effectivement reçu. |
| 3.MCP3 Consignes | Concédé | `M/tools.rs:1599`. Ajouter la version effective conformément à A6. |
| 3.MCP4 Annotations | Concédé | `model.rs:59–65` ne stocke aucun verdict structuré. Ajouter au corpus un verdict indépendant des dérogations A4. |
| 3.S1 Sévérités | Concédé | Voir §1.1. Corriger ensemble règles, descriptions et diagnostics. |
| 3.S2 Direction | Compromis proposé | `S/direction:14` hiérarchise déjà les motifs de coupe et `S/motion:18` limite la concurrence visuelle. Ajouter des exemples de retenue, comme tenir le résultat d’une commande jusqu’à sa lecture. |
| 3.S3 Verticale | Concédé | `S/typo-color:17`. Décliner les exemples selon A5. |
| 3.S4 Boucle | Compromis proposé | Le banc mesure des écarts statiques. Voir §1.2. Afficher sa couverture et ses limites. |
| 3.S5 Coupes J/L | Compromis proposé | `model.rs:819–832` accepte sur piste audio une vidéo avec son. `render/graph.rs:69–87,387` conserve l’image d’une piste vidéo muette et exclut son audio. Documenter la méthode ci-dessous avant un nouvel outil. |

**J/L.** Sur une piste vidéo dédiée rendue muette, conserver l’image. Placer le même média avec son sur une piste audio, caler les mêmes temps source, puis prolonger le son sortant ou avancer le début du son entrant en conservant la synchronisation du passage commun. Prévoir des poignées source et deux pistes audio si les sons se chevauchent. Masquer la vidéo conserverait son audio. `S/direction:17` décrit précisément le J, le L prolonge le son précédent. La faisabilité découle de la validation et du graphe, sans essai d’export ici.

## 4. Capacités à prioriser

La recherche dans les sources Rust du cœur hors synthèse de `scdet|cropdetect|mestimate|\bkern|\bdetach|\bunlink|\blinked|lut3d|\bbeats?\b` ne donne aucune correspondance. Ce résultat est limité à ces noms. Il ne prouve ni une absence dans tout le dépôt ni l’impossibilité d’un autre procédé.

| Identifiant | Réponse | Justification et évolution proposée |
| --- | --- | --- |
| 4.1 Extrait | Compromis proposé | `M/tools.rs:1398–1428` existe. Vérifier d’abord écarts de résolution, de mixage et de début de plage, puis intégrer la lecture. |
| 4.2 Texte | Concédé | Les lacunes de géométrie en C2 et C3 sont vérifiables. Prioriser la mesure avant l’ajustement automatique. |
| 4.3 Audio | Compromis proposé | B1 est nécessaire. Le montage J/L est possible en dissociant les pistes (§3.S5). Évaluer le besoin d’un raccourci. |
| 4.4 Temps musicaux | Maintenu | Aucun détecteur d’impulsions importées identifié dans la recherche ci-dessus. Mesurer les raccords manqués sur un morceau réel avant de prioriser. Une fin de phrase demande davantage qu’un temps fort. |
| 4.5 Rushes | Compromis proposé | D1 et ARCHITECTURE, « Sous-titres sans gêne », motivent l’aide à l’analyse. Garder A2 indépendant. Une sélection humaine reste possible avant automatisation. |
| 4.6 Couleur | Compromis proposé | « Seuls des effets globaux » est faux. `render/graph/picture.rs:110,286,315–355` applique niveau et saturation par clip. Tester les raccords avec ces réglages avant LUT ou appariement automatique. |
| 4.7 Recadrage | Maintenu | Le remplissage automatique est décrit dans ARCHITECTURE, « Rendu », et le cadrage animé dans `review/pace.rs:113`. Aucun suivi de sujet établi. Exiger un cas où le sujet sort du cadre malgré le cadrage disponible. |

J’accepte le critère du défaut réel pour financer une nouvelle capacité. Je conserve les reproductions synthétiques pour les pertes de données et défauts déterministes, sans attendre un incident chez l’utilisateur.

## 5. Validation transversale

| Identifiant | Réponse | Justification et changement proposé |
| --- | --- | --- |
| 5.1 Corpus | Concédé | Banc vide (§1.2). Figer copies, sources, thèmes, versions, annotations et rendus. Identifier les reconstructions. Garder un cas inédit hors réglage. |
| 5.2 Instantanés | Compromis proposé | `engine/review.rs:37–47` dépend des mesures externes. Figer avec insta les codes, plages et états normalisés, avec tolérances pour les mesures. Relire chaque écart. |
| 5.3 Régressions | Concédé | `review/tests.rs:270–281` fournit un exemple. Ajouter à chaque faux positif un cas voisin réellement défectueux. Employer un test de rendu si nécessaire. |
| 5.4 Mesures | Concédé | Le limiteur intervient dans le graphe final, après les mesures de revue. Mesurer LUFS et crête sur export décodé, discontinuités sur signal local, marge sur bus séparés et limites du texte à l’image. |
| 5.5 Modèle | Concédé | La livraison serveur (§A6) ne prédit pas l’action. Fixer client, version, brief et format, publier le nombre de succès sur cinq et décrire les échecs. |
| 5.6 Artistique | Compromis proposé | Le score pénalise aussi le rythme (§1 du plan). Masquer le score, consigner ordre et instant motivé, autoriser égalité ou rejet des deux, puis vérifier compréhension et temps de reprise. |

## 6. Décisions de produit

| Identifiant | Réponse | Justification et changement proposé |
| --- | --- | --- |
| 6.1 A/B | Concédé | A1 et B1 ont des résultats techniques observables. Supprimer le verrou général et garder la comparaison éditoriale. |
| 6.2 Finition | Maintenu | La bascule est déjà accessible (`M/tools.rs:1334–1360`). Proposer le choix immédiatement et attendre un seul essai ciblé pour changer le défaut. |
| 6.3 Plancher | Maintenu | Les 28 px ne sont étayés ni par `S/typo-color:17` ni par les rendus disponibles. Garder un conseil proportionnel et bloquer un défaut confirmé. |
| 6.4 Rushes | Compromis proposé | Les outils de prévisualisation existent (§1.3). Prévoir la sélection assistée dès qu’un brief la demande et différer les détecteurs spécialisés. |

## Désaccords restant à arbitrer

1. **Finition des nouveaux projets** — Base neutre immédiatement ou défaut actuel jusqu’à une comparaison ciblée ?
2. **Lisibilité** — Blocage automatique sous 28 px à l’échelle 1080 ou blocage sur défaut confirmé ?
3. **Premier lot** — A3, banc et protection A1 ou A3, finition D2 et automatisations B1/B2 ?
4. **Anciens whooshs** — Reprise automatique sur indices corrigés ou reprise explicite et annulable ?
5. **Usage à court terme** — Priorité exclusive aux vidéos à voix off ou inclusion immédiate d’un pilote filmé ?

## Points d’accord

- Commencer les corrections vérifiables sans attendre un A/B.
- Séparer non-régression, mesures réellement effectuées et jugement artistique.
- Annoter les défauts et conserver un test par fausse alerte.
- Réduire les injonctions stylistiques, respecter les intentions locales et préserver les projets enregistrés.
- Distinguer décalage collectif et retouche ciblée, réutiliser les repères et contrôler les positions calculées.
- Partager les seuils, adapter les consignes au support et les livrer avant la première action.
- Mesurer les textes avant de les redécouper, isoler les fondus audio et essayer une remontée musicale plus lente.
- Juger le style à l’aveugle sur un cas réel et confier la lecture continue et l’écoute à une personne.
- Conditionner les investissements spécialisés, notamment en 3D, à un défaut reproductible.
