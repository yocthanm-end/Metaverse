# ADR-127 — Le visiteur dans la pièce : `Visitor(at:, avatar:, view:)`

- Statut : ACCEPTÉ (Yocthan a dit « Oui, construis Visitor avec avatar et la leçon 148 » le 2026-12-28)
- Date : 2026-12-28
- Responsable : Yocthan Mabeka
- Discussions sources : la conversation du 2026-12-28 : qui est le visiteur, qui est un personnage, et à qui appartient l'apparence
- Décisions liées : `ADR-126` (`Room`), `ADR-123` (`Model`), `ADR-124` (ce qui est plein le reste)
- Projets affectés : HoloCode, HoloEngine

## Contexte

- Depuis `ADR-126`, on regarde une pièce comme une maison de poupée, du dehors. La suite demandée : y entrer, et y marcher.
- Yocthan a posé la question par un exemple : une pièce reconstitue un crime. La victime est dans la pièce, et moi, j'arrive et je la trouve. Qui suis-je, et qui est elle ?
  - **Le visiteur est la personne devant l'écran.** Ce n'est pas un corps : il n'est ni la victime, ni l'enquêteur.
  - **Un personnage** est quelqu'un que l'auteur a mis dans la pièce. Il viendra plus tard, sous le mot `Character`.
  - **Un avatar** est ce que le visiteur porte.
- Dans un jeu vidéo, un seul studio écrit tous les lieux : l'apparence du joueur lui appartient, et reste dans le jeu. Ici, chaque auteur écrit son monde, et le visiteur passe de l'un à l'autre. Garder son apparence ou en changer doit donc se dire **dans le langage** (demandé par Yocthan).

## Décision

```holo
Room(label: "My living room", width: 5m, depth: 4m, children: [
  Visitor(at: [0m, 1m]),
  Model(source: "sofa.holo3d", label: "A black sofa", at: [0m, -2m]),
])
```

1. **`Visitor`** se met dans une `Room`, parmi ses `Model`, une fois au plus. Sans lui, la pièce se regarde comme avant.
2. **`at:`** est l'endroit du sol où il arrive, avec les mesures des meubles (`ADR-126`). Il est obligatoire. S'il y a un meuble à cet endroit, il se place au plus près.
3. **`avatar:`** est son apparence.
   - Rien, ou **`own`** : chacun vient comme il est. Aujourd'hui, c'est un point lumineux qui éclaire autour de lui.
   - `"detective.holo3d"` : tout le monde porte cet objet, fait par `holo prepare`.
   - `[own, "detective.holo3d"]` : le visiteur choisit, par un bouton. Le premier est celui qu'on porte en arrivant ; six au plus.
4. **`view:`** dit d'où l'on voit : **`behind`**, derrière lui, si on ne dit rien ; **`eyes`**, par ses yeux ; `[behind, eyes]`, les deux, avec un bouton.
5. **Dans la page, rien ne change.** On tourne la pièce, la page défile. Toucher la pièce l'ouvre en grand, et là on marche ; Échap ou la croix rend la page.
6. **Une commande, un bouton** (demandé par Yocthan le 2026-12-28), sur téléphone comme sur ordinateur :
   - le rond de gauche, « Marcher », ne bouge que le visiteur ; au clavier, ↑ et ↓ ;
   - le rond de droite, « Regarder », ne bouge que la vue, avec − et + pour l'éloigner et la rapprocher ; au clavier, ← et → ;
   - glisser dans la pièce tourne la vue ; pincer ou rouler la molette la rapproche. **Un geste dans la pièce ne fait jamais marcher** ;
   - « Aller vers » ouvre la liste des meubles : il va devant celui qu'on choisit, par le plus court chemin, et c'est dit quand il y est.

   La première version mélangeait les deux : un doigt à gauche de l'écran faisait marcher, un doigt à droite tournait la vue, un toucher envoyait le visiteur au sol. Rien ne le montrait, et Yocthan, sur son téléphone : « les deux mouvements, je les fais à un seul endroit, c'est ça qui crée vraiment un problème ».
7. **Il ne traverse ni un mur ni un meuble**, et la caméra non plus.
8. **La taille de l'avatar compte.** Un avatar de quinze centimètres passe sous la table. Il ne reste pas coincé en changeant de taille : il se place au plus près.
9. **Mouvement réduit** : la vue change sans voyage.

## Autres mots, comparés

| Mot | Pourquoi pas |
|---|---|
| `Player` (Roblox, Unity) | on ne joue pas toujours : une boutique, un musée, une maison à vendre |
| `Avatar(…)` pour le bloc | c'est l'apparence, pas la personne : la même personne peut en changer. Le mot est devenu le réglage |
| `Character` | ce sont les autres, ceux que l'auteur met dans la pièce ; le mot leur est gardé |
| `Camera` (three.js, Unity, A-Frame) | oblige l'auteur à régler une machine ; ici il dit qui vient, et d'où il voit |
| `source:` pour l'apparence | se lit mal : le visiteur n'a pas de fichier. `avatar:` se comprend dans toutes les langues |
| `first-person`, `third-person` | des mots de joueurs ; `eyes` et `behind` se comprennent sans avoir joué |

## Limites

- L'avatar est un objet d'un seul bloc : il avance et se tourne, mais ses jambes ne bougent pas. Un corps humain animé demande les squelettes, que `holo prepare` refuse encore.
- `own` est le même point lumineux pour tous. Une apparence que le visiteur garde d'un monde à l'autre reste à construire.
- On est seul dans la pièce : ni personnage (`Character`), ni autres visiteurs.
- Le sol est plat : on ne monte ni sur une marche, ni sur une table.
- Mesuré sur le Flip 5 seulement (2026-12-28) : 59,4 à 59,5 images par seconde en marchant.

## Preuves

| Règle | Essai |
|---|---|
| Où l'on tient debout, le chemin autour de la table, le petit avatar qui passe dessous | `visitor::tests::the_ground_knows_the_walls_and_the_furniture`, `the_path_goes_around_the_table_and_a_tiny_visitor_goes_under` |
| Ni lui ni la caméra n'entrent dans un mur ou un meuble, dans huit directions | `visitor::tests::walking_never_enters_the_furniture_nor_the_walls` |
| Aller devant un meuble, s'arrêter et le regarder | `visitor::tests::he_goes_where_he_is_sent` |
| « Devant » est ce que montre l'écran, dans huit directions | `visitor::tests::forward_is_where_the_camera_looks` |
| Quitter la pièce ; changer de taille | `visitor::tests::leaving_shows_the_whole_room_again` |
| Ce que la page reçoit, et chaque refus avec sa raison | `room::tests::a_room_with_a_visitor_says_how_to_walk_in`, `a_room_refuses_with_its_reason` |
| Chaque rond ne bouge que sa part, au doigt, à la souris et au clavier, les deux pouces à la fois aussi ; un geste dans la pièce ne fait pas marcher ; les boutons ; « Aller vers » ; axe ; le repos ; le mouvement réduit | dans Chrome : « entrer dans une pièce (Visitor) » |
