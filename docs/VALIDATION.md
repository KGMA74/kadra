# Validation

## Lot 1 — son à 48 kHz

Le test automatic_fade_removes_the_first_sample_jump utilise le ffmpeg du dépôt.
En flottants, à 100 ms, le saut absolu entre les échantillons
4 799 et 4 800 du cosinus à 440 Hz passe de **0,5** à **0** avec afade de 20 ms.

Voix synthétique harmonique (150 et 300 Hz), pause de 1 à 4 s, accord continu (440 et
660 Hz). Niveau RMS de la musique seule en dBFS après compression, attaque de 20 ms.
Les colonnes donnent les fenêtres relatives au début de la pause puis à la reprise.

| Relâchement | Avant −100 à 0 ms | +200–300 ms | +500–600 ms | +2900–3000 ms | Reprise 0–20 ms | 20–100 ms |
| --- | --- | --- | --- | --- | --- | --- |
| 400 ms | −35,99 | −26,35 | −19,84 | −19,83 | −29,58 | −35,79 |
| 1 200 ms | −36,36 | −33,17 | −29,37 | −19,83 | −29,61 | −36,02 |
| 1 500 ms | −36,40 | −33,86 | −30,82 | −19,83 | −29,62 | −36,04 |

À 1 200 ms, la musique reste 9,53 dB plus basse entre 500 et 600 ms qu’à 400 ms.
Elle revient entièrement avant la reprise. Passer à 1 500 ms ne gagne que 0,01 dB sur
les 20 premières ms de reprise et retarde encore le retour. Choix de 1 200 ms sur les
nouveaux projets, 400 ms sur les anciens. Cet essai ne démontre pas une amélioration
de l’intelligibilité sur une voix réelle. Aucune clé de volume générée.

Pour reproduire B2, utiliser deux sources aevalsrc de cinq secondes. La musique
additionne deux sinus d’amplitudes 0,12 et 0,08. La voix additionne deux sinus
d’amplitudes 0,22 et 0,10, mis à zéro pendant la pause. Injecter la voix en entrée
latérale de sidechaincompress (threshold=0.03, ratio=8, attack=20). Pour chaque
fenêtre du tableau, calculer 10 log10 de la moyenne des carrés en sortie flottante.

## Lot 1 — texte

### C2 — face avant de la plaque 3D

Le test 2D à 40 px sert uniquement de contrôle du dessin à plat. Pour le cas signalé,
plane_texture_matches_review reprend le plane fourni, seul dans scene3d à 1 920 × 1 080.
À 15 s, swing_in est terminé. La couleur vert est définie à #00ff00 pour compter les
lettres. La police par défaut est Poppins Bold, taille 42. La largeur des avances vaut
778,68 unités. Le dessin de Board utilise 42 directement. Le facteur FACE_DETAIL de
la face ne multiplie pas la taille des caractères dans Canvas::texture.

Le zoom de 1 donne 1,25 pixel par unité. Les 12 unités de marge de texture et les deux
pixels de garde s’ajoutent à l’extérieur. La tranche verte de profondeur 10 donne un
biseau de 2,5 de chaque côté. Le rayon de 12 arrondit uniquement les coins.
Voici les centres extrêmes des pixels verts dans le repère de la face, origine au centre.

| Plaque | Face plane | X | Y | SceneTextOverflow |
| --- | --- | --- | --- | --- |
| 640 × 62 | 635 × 57 | −333,2 à 333,2 | −20,4 à 26,0 | Oui |
| 820 × 62 | 815 × 57 | −387,2 à 388,0 | −20,4 à 26,0 | Non |
| 560 × 116, deux lignes | 555 × 111 | −241,2 à 241,2 | −46,4 à 41,6 | Non |

À 640, la texture elle-même tronque les extrémités. À 820, il reste 19,5 unités à
droite et 2,5 en bas de la face utile. Un témoin de 820 × 50 provoque bien une
erreur verticale. La plaque isolée de 820 × 62 ne reproduit pas la coupe.

Le test projected_letters_match_a_larger_face compare aussi le rendu GPU à la même
plaque agrandie à 980 × 150, caméra par défaut. Dans la zone du texte, 11 906 des
11 939 pixels verts de référence franchissent le même seuil au même emplacement.
Pour les 33 autres pixels, un pixel vert est présent à une unité au plus par axe.
Ce contrôle ne couvre ni les objets voisins du projet ni sa caméra réelle.

#### C2 — masquage par le VPS confirmé dans la scène complète

Rendu GPU de `v1-04-wireguard-820.json` à 1 920 × 1 080, plaque 820 × 62 sur une
ligne. Pour chaque instant, seul l’objet VPS en [600, 122, 0] est retiré du témoin.
Son étiquette, la caméra animée et tous les autres éléments restent en place. Le JSON
ne contient pas la palette nommée. Les rendus utilisent les mêmes couleurs de test
(vert #69DB7C, bleu #3570BE) et la police de scène par défaut, Poppins Bold 42.

Pour chaque lettre de « ouvert », un rendu supplémentaire omet son tracé en conservant
son avance. Un pixel est compté si cette omission change le canal vert d’au moins
32 niveaux sur 255. Cette comparaison isole la lettre même quand le fond change.
Les colonnes donnent les pixels visibles sans VPS puis avec VPS.

| Instant | o | u | v | e | r | t | Total | Perte |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 11,5 s | 388 → 388 | 394 → 393 | 337 → 333 | 409 → 165 | 231 → 0 | 297 → 0 | 2 056 → 1 279 | 37,8 % |
| 15 s | 337 → 337 | 343 → 343 | 292 → 290 | 346 → 138 | 206 → 0 | 251 → 0 | 1 775 → 1 108 | 37,6 % |

Le VPS masque environ 60 % du « e » et la totalité du « r » et du « t » aux deux
instants, avant et après le panoramique et le recul de caméra. Retirer cet objet
rétablit les lettres sans changer la plaque. Ce masquage explique la coupe à 820.
Le débordement à 640 reste un défaut distinct.

### B3 — sous-titres

À 40 px en Poppins, sur vingt phrases, l’écart entre largeur mesurée et
  estimation varie de −117,3 px (« Le 11/11 à 11 h 11 ») à +73,5 px (« W comme wagon »).
  L’instantané caption_metrics_against_estimate indique largeur et écart signé.
  Les astérisques sont exclus du calcul dans les deux cas.
