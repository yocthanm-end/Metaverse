# ADR-124 — Traverser la matière : `Model(through: …)`

- Statut : ACCEPTÉ (demandé par Yocthan le 2026-12-27 : « que l'on puisse traverser la matière de partout », « si l'utilisateur le veut », « il devra le programmer »)
- Date : 2026-12-27
- Responsable : Yocthan Mabeka
- Discussions sources : la conversation du 2026-12-27, après l'essai de la leçon 145 sur son téléphone
- Décisions liées : `ADR-123` (`Model`, dont la règle 8 rend la matière pleine), `ADR-016` (un mot connu garde son sens), `ADR-046` (l'éditeur propose les réglages)
- Projets affectés : HoloCode, HoloEngine

## Contexte

- Depuis `ADR-123`, on s'approche d'un objet jusqu'à toucher sa matière, et l'on s'arrête là. C'est le bon départ : un objet est plein.
- Yocthan veut que l'auteur puisse décider du contraire : de haut en bas, de bas en haut, de gauche à droite, de droite à gauche, en biais, ou de partout.
- Dans three.js ou Unity, rien n'arrête la caméra : elle entre dans les objets, et l'on voit une coque vide. Pour l'arrêter, ou pour ne l'arrêter que d'un côté, il faut écrire des collisions à la main.

## Décision

```holo
Model(source: "chair.holo3d", label: "…", through: all)
Model(source: "chair.holo3d", label: "…", through: [top, bottom])
```

1. **Sans `through:`, la matière reste pleine.** Rien ne change pour les pages déjà écrites.
2. **`through: all`** : on la traverse de partout.
3. **Des côtés** : `through: top`, ou une liste, parmi `top`, `bottom`, `left`, `right`, `front`, `back`. Ce sont les côtés par où l'on **entre** ; de haut en bas et de bas en haut s'écrit `[top, bottom]`.
   - Ce sont ceux de l'objet **vu de face** (sa gauche est à gauche de l'écran). Ils tournent avec lui.
   - En biais, c'est le côté le plus proche qui compte : avec `[top, right]`, le coin en haut à droite est ouvert aussi. Les six côtés couvrent toutes les directions ; `all` les dit d'un mot.
4. **On n'est jamais coincé.** On ressort toujours, par n'importe quel côté, et reculer repasse par où l'on est venu.
5. **S'approcher traverse** : le même geste, sans bouton ni mode. Au ras de la surface, l'œil garde un pas minimum : il la passe, voyage dedans, puis ressort. De l'autre côté, il s'écarte un peu et s'arrête s'il n'y a plus rien devant.
6. **Dedans, ce n'est pas vide** : des milliers de points, à la couleur de l'endroit où l'on est entré, chacun à sa place dans l'objet ; au bout, la paroi par où l'on sort.
7. **Le panneau le dit** : « Tu traverses la matière · sortie : 12 mm », puis « Te voilà de l'autre côté ». Un lecteur d'écran l'annonce une fois.
8. Un côté inconnu, écrit deux fois, ou `all` mêlé à d'autres côtés : refusé, avec la raison.

## Autres façons d'écrire, comparées

| Façon | Pourquoi pas |
|---|---|
| `solid: false`, `solid: [left, right]` | dit l'inverse de ce qu'on veut faire ; une liste de côtés fermés oblige à penser à l'envers ; `solid` est déjà un trait de bordure |
| `through: true` | ne dit pas d'où ; `all` et les côtés se lisent dans la même phrase |
| Un style, `Model { through: all; }` | ce qu'on peut faire d'un objet n'est pas son apparence : le piège de `pointer-events` et de `user-select` en CSS |
| Des flèches ou des angles (`from: 45deg`) | six mots connus se lisent sans calcul ; un angle dépend d'un repère qu'il faudrait expliquer |
| Des mots pour les coins (`topRight`) | le coin est déjà ouvert quand ses deux côtés le sont |

## Limites

- Les points de l'intérieur sont inventés : un fichier 3D ne décrit que la surface. Leur couleur vient de l'image, à l'endroit où l'on est entré.
- Un objet dont la surface n'est pas fermée (une feuille, un tissu) n'a pas d'intérieur : on le traverse sans rien voir dedans.
- Entrer dans un point pour y trouver un monde reste à construire (`PLAN-3D.md`).

## Preuves

| Règle | Essai |
|---|---|
| Chaque côté, seul, ouvre son côté et aucun autre ; `all` ouvre tout ; les biais ; l'aller et le retour sans saut | `solid::tests::the_matter_can_be_crossed_only_from_the_sides_the_author_allows` |
| La vraie chaise : 40 départs, on entre et l'on ressort toujours ; le retour à la chaise entière | `solid::tests::the_chair_can_be_crossed_from_everywhere` |
| Sans `through:`, l'œil reste dehors | `solid::tests::the_eye_goes_round_the_matter_and_never_through_it` |
| Ce que la page reçoit, et les refus | `model::tests::a_model_says_from_where_its_matter_can_be_crossed` |
| La traversée, le panneau, l'autre côté, le retour ; le côté fermé reste plein | dans Chrome : « traverser la matière (Model) » |
