# Kadra — Plan d’amélioration des montages

19 décembre 2026 · Établi au commit `526b209`, à partir de la revue du code et de la correction de huit projets réels

## 1. Le constat

Les huit projets ont été corrigés jusqu’à zéro erreur de revue. Le temps s’est réparti ainsi :

1. **Fausses alertes de la revue.** Cinq causes distinctes, toutes dans le contrôle et non dans les montages. Chacune pousse Claude à « corriger » ce qui n’en avait pas besoin.
2. **Réglages répétés à la main.** Les mêmes gestes, projet après projet : fondus de 0,02 s à chaque coupe de voix, taille des sous-titres réduite pour éviter le bord droit, musique creusée pendant les courtes pauses de la voix.
3. **Mise en page des scènes.** Des cartes, pastilles et cartouches élargies une à une pour qu’un texte de 42 px y tienne. Une plaque coupait la fin de son texte.
4. **Règles pensées pour un seul format.** Les consignes décrivent un short vertical d’environ 60 s. Une partie des projets est en 16:9 et dure plus de deux minutes.
5. **Skills peu lus.** Les six skills sont servis comme ressources MCP, mais rien n’oblige Claude à les lire : Claude Code ne charge pas les ressources de lui-même. Pendant la correction des projets, ce sont les seuils codés dans `review_edit` qui ont guidé le travail, pas les skills. Ces seuils sont recopiés en texte dans les skills : deux sources à garder alignées. La boucle d’amélioration (`propose_skill_change`) n’a jamais servi : `PROPOSALS.md` est vide et aucun skill n’est remplacé localement.

Le style n’a jamais été la difficulté. Le plan vise donc d’abord ce qui fait perdre du temps ou fausse les décisions, puis la qualité des choix de montage.

## 2. Déjà corrigé

| Problème | Correction | Commit |
| --- | --- | --- |
| Tailles de scène relatives lues comme des pixels | Conversion par la largeur de l’image | `ddbd35e` |
| Contraste jugé sur le thème, pas sur la couleur du texte | Contraste de chaque texte contre le fond | `ddbd35e` |
| Astérisques de mise en couleur comptés dans la largeur | Ignorés dans l’estimation | `7d9097c` |
| Zones des boutons de TikTok appliquées au 16:9 | Réservées aux vidéos verticales | `7d9097c` |
| Clés de volume prises pour du mouvement | Seules les clés visuelles comptent | `526b209` |
| Bruitages posés à la main retirés par la finition | Seuls les whooshs générés sont refaits | `526b209` |
| Crête de l’export au-dessus de −1 dBTP | Limiteur suréchantillonné | `78015ca` |

## 3. Actions

Chaque action indique où elle se fait et comment savoir qu’elle est terminée. Toute modification passe par `EditCommand`, pour que l’annulation fonctionne. L’API MCP s’enrichit sans rien renommer.

### P0 — Une revue à laquelle on peut se fier

**A1. Marquer la provenance des clips générés.**  
Ajouter au clip une provenance (`generated`, absente par défaut). Les whooshs de la finition la portent. Un clip généré déplacé ou retouché à la main la perd et devient manuel.  
*Fini quand :* activer, recalculer, désactiver puis annuler la finition conserve les clips manuels, leurs positions et leurs réglages, y compris un whoosh réutilisé à la main.

**A2. Ne compter un zoom comme du mouvement que s’il se voit.**  
Dans [le calcul du rythme](../crates/kadra-core/src/review/pace.rs), un recadrage compte seulement si son amplitude par seconde dépasse un seuil visible.  
*Fini quand :* un zoom de 1 % sur 8 s laisse l’alerte de plan fixe, et le push-in de 4 % de la finition la lève.

**A3. Classer chaque remarque de la revue.**  
Trois catégories : défaut mesuré (bloquant), suggestion éditoriale (non bloquante), contrôle non effectué. Le rythme, les temps morts et les accents de couleur deviennent des suggestions. Le champ `score` reste dans l’API, mais l’interface et les consignes ne s’en servent plus.  
*Fini quand :* l’export n’est bloqué que par le niveau sonore, la crête, un texte coupé, illisible ou caché, ou un contraste insuffisant. Une analyse audio impossible apparaît comme « non vérifié ».

**A4. Permettre une pause voulue.**  
Un marqueur nommé `pause` sur la timeline fait taire les alertes de temps mort et de plan fixe sur sa plage.  
*Fini quand :* un silence de 1,2 s couvert par ce marqueur ne produit plus aucune remarque.

**A5. Adapter les règles au format.**  
Taille minimale des textes, cadence attendue des changements et zones sûres dépendent de l’orientation et de la durée. Les consignes du serveur et les skills cessent de présenter Kadra comme un éditeur uniquement vertical : typo-color donne ses tailles pour chaque format et réserve les zones des applications aux vidéos verticales.  
*Fini quand :* un projet 16:9 de 2 min 30 sans défaut réel passe sans erreur ni alerte de rythme sur ses schémas tenus.

**A6. Livrer les règles avec l’outil qui les applique.**  
La première réponse d’une session à `create_scene`, `update_scene`, `add_captions`, `set_audio` et `review_edit` contient les règles du skill concerné, version comprise. Les appels suivants n’y renvoient que si le skill a changé. La lecture ne dépend plus de la bonne volonté du modèle. Les ressources `skill://kadra/…` restent servies.  
*Fini quand :* une session qui n’a lu aucune ressource reçoit les règles de typo-color et de motion avant de dessiner sa première scène, et une seule fois.

**A7. Une seule source pour les seuils chiffrés.**  
Les valeurs chiffrées des skills (taille minimale, zones sûres, contraste, marge voix et musique, cadence) viennent de `Limits` dans [la revue](../crates/kadra-core/src/review.rs), surchargé par `limits.json`. Le texte servi les insère au lieu de les recopier. Un changement accepté par `propose_skill_change` modifie la valeur à un seul endroit.  
*Fini quand :* changer la taille minimale dans `limits.json` modifie à la fois la règle lue par Claude et le seuil de `review_edit`, et un test vérifie qu’aucun skill ne contient un seuil en dur.

### P1 — Faire le geste répété à la place de l’utilisateur

**B1. Micro-fondus automatiques aux coupes.**  
Toute coupe qui tombe au milieu d’un fichier son reçoit un fondu de 0,02 s au rendu, sans clip modifié. Un fondu réglé à la main l’emporte.  
*Fini quand :* l’alerte de coupe abrupte disparaît des huit projets sans aucune action manuelle, et un clip vidéo ne s’assombrit pas.

**B2. Ducking qui tient pendant les courtes pauses.**  
Le ducking de la musique reste baissé pendant les pauses de voix de moins de 1,5 s, au lieu de remonter entre deux phrases. Valeur par défaut : 12 dB dès qu’une piste voix existe.  
*Fini quand :* sur les projets examinés, `analyze_mix` ne signale aucun passage masqué sans clé de volume posée à la main.

**B3. Sous-titres dimensionnés pour tenir.**  
La taille du style de sous-titres est plafonnée pour que la plus longue ligne reste dans la zone sûre du format.  
*Fini quand :* `add_captions` ne produit jamais de sous-titre hors zone, même sur une ligne de 20 caractères.

### P2 — Des scènes qui se mettent en page seules

**C1. Formes ajustées à leur texte.**  
Les cartes, pastilles, plaques 3D et cartouches prennent la largeur de leur texte, plus une marge fixe. Au-delà d’une largeur maximale, le texte passe à la ligne et la forme grandit en hauteur. Une largeur donnée explicitement reste respectée.  
*Fini quand :* porter tous les textes d’une scène existante à la taille minimale ne coupe ni ne déborde aucun texte, sans retouche.

**C2. Contrôle du débordement réel.**  
La revue compare la largeur mesurée du texte, avec sa police, à celle de la forme qui le contient, au lieu de l’estimer.  
*Fini quand :* la plaque « initié depuis la maison · reste ouvert » de 640 de large est signalée comme coupée.

**C3. Rangées qui se répartissent.**  
Un groupe de pastilles ou de cartouches côte à côte se répartit sur la largeur disponible et passe sur plusieurs lignes s’il manque de place.  
*Fini quand :* trois pastilles agrandies ne se chevauchent plus.

### P3 — De meilleures décisions de montage

**D1. Consignes de rythme selon le genre.**  
Dans les [consignes de direction](../crates/kadra-mcp/skills/direction/SKILL.md), remplacer la cadence fixe de 1,5 à 3 s par une règle par genre. Un schéma explicatif reste tant qu’un élément nouveau y apparaît. Un short d’accroche garde la cadence courte.

**D2. Finition proposée, pas imposée.**  
Les nouveaux projets ne reçoivent plus la finition d’office. Claude la propose en une phrase au début du montage, avec la raison, et l’applique si l’utilisateur l’accepte.

**D3. Contrôle avec et sans effet.**  
La consigne de revue demande, pour chaque habillage important, deux images : avec et sans l’effet. Claude garde celui qui guide le regard ou clarifie l’information.

**D4. Écoute des raccords.**  
`analyze_mix` signale les ruptures d’ambiance de plus de 6 dB au passage d’une coupe, quand la voix ne les couvre pas.

### P4 — Réalisme, au cas par cas

À traiter seulement sur un défaut visible et reproductible, avec un extrait et le résultat attendu :

| Symptôme | Première vérification | Si le problème persiste |
| --- | --- | --- |
| Un objet ajouté semble flotter | Contact, perspective, direction des ombres | Ombres de contact |
| Le métal ressemble à du plastique | Reflets, rugosité, éclairage | Comparer à un rendu spécialisé sur un même plan |
| Un mouvement paraît artificiel | Trajectoire, accélération, flou en lecture réelle | Courbes et flou de mouvement |

Une intégration de Blender/Cycles n’est pas prévue.

## 4. Ordre de réalisation

1. A1 à A7 : la revue cesse de fausser les décisions, et ses règles arrivent jusqu’à Claude.
2. B1 à B3 : les gestes répétés disparaissent.
3. C1 à C3 : les scènes tiennent seules à la taille minimale.
4. D1 à D4 : les consignes laissent plus de place au sujet.

Chaque lot se termine par la revue des huit projets de référence, sans erreur ni retouche manuelle nouvelle, et par la mise à jour de `docs/TODO.md` et de `docs/ARCHITECTURE.md`.
