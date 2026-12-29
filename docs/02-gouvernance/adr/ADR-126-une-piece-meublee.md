# ADR-126 — Une pièce meublée : `Room(width:, depth:, children: [ Model(…) ])`

- Statut : ACCEPTÉ (Yocthan a dit « Oui, construis `Room` avec sa leçon 147 » le 2026-12-27)
- Date : 2026-12-27
- Responsable : Yocthan Mabeka
- Discussions sources : la conversation du 2026-12-27 (« on part sur une pièce meublée et après on va voir le reste »)
- Décisions liées : `ADR-123` (`Model`), `ADR-049` (objets préparés, paliers), `ADR-016` (un mot connu garde son sens), `ADR-008` (le déterminisme)
- Projets affectés : HoloCode, HoloEngine

## Contexte

- Depuis `ADR-123`, une page montre un objet en 3D. Pour aller vers un monde, il en faut plusieurs dans la même image, avec leurs ombres les uns sur les autres.
- Dans three.js, une pièce s'écrit en JavaScript : une scène, une caméra, des lumières, un chargeur, une boucle, et trois nombres par meuble. La hauteur d'un vase sur une table se mesure à la main. Unity et Godot demandent un éditeur.
- Le piège vécu ici, le même jour : un petit pot flottait à 14 cm au-dessus de sa planche, parce que sa hauteur avait été écrite à la main.

## Décision

```holo
Room(label: "My living room", width: 5m, depth: 4m, height: 2.6m, floor: "oak.holo3d", children: [
  Model(source: "sofa.holo3d", label: "A black sofa", at: [0m, -2m]),
  Model(name: Table, source: "table.holo3d", label: "A coffee table", at: [0m, 0m], turn: 90deg),
  Model(source: "vase.holo3d", label: "A white vase", on: Table),
])
```

1. **`Room`** est une pièce rectangulaire : `width:`, `depth:` et `height:` (2,5 m si on ne dit rien), de 1 m à 50 m. `label:` est obligatoire.
2. **Elle ne contient que des `Model`**, 40 au plus. Aucun mot nouveau pour un meuble.
3. **`at:` pose le meuble sur un plan**, la pièce vue d'en haut : vers la droite, puis vers nous, depuis le milieu de la pièce. C'est l'ordre et le sens de CSS. Une troisième longueur est la hauteur, pour ce qu'on accroche.
   - C'est le milieu du meuble qui se pose là, et son dessous qui touche, où que soit l'origine du modèle.
   - Hors de la pièce : refusé, avec les limites.
4. **Un meuble ne traverse pas un mur** : posé trop loin, il s'arrête contre lui. `at: [0m, -2m]` colle le canapé au fond sans calcul.
5. **`turn:`** le fait tourner sur place, dans le sens des aiguilles d'une montre, comme `rotate` en CSS.
6. **`on:` pose un objet sur un autre**, nommé. Il descend jusqu'à ce qu'il touche ; rien ne flotte.
   - `at:` part alors du milieu de ce qui le porte, et tourne avec lui. Tourner la table tourne le vase.
   - La troisième longueur est la hauteur d'où on le lâche, depuis le pied de ce qui le porte : `at: [0m, 0m, 1.5m]` choisit une planche d'étagère sans la mesurer.
   - S'il n'y a rien dessous, il descend jusqu'au sol.
   - On peut empiler ; en rond, c'est refusé.
7. **`floor:`** est un sol préparé, dont les images se répètent à leur taille réelle, ou une couleur ; **`walls:`** est une couleur.
8. **La pièce se regarde comme une maison de poupée** : un mur ne se voit que du dedans. On tourne, on s'approche, on n'entre jamais dans un meuble. Les gestes, le clavier et « en grand » sont ceux d'`ADR-123`.
9. **Les ombres se font seules**, celle du soleil et celle du ciel, calculées une fois puisque rien ne bouge.
10. **Les photos d'abord.** La page arrive avec la photo de chaque meuble et son nom, rangées dans le cadre. Elles restent sans JavaScript, sans carte graphique, ou si un fichier manque. Une fois la pièce montrée, un lecteur d'écran lit toujours leurs noms.
11. **Un objet posé deux fois** se télécharge une fois.
12. **L'appareil règle la qualité** : fichiers légers sans WebGPU ; images plus petites quand il ralentit ; un plafond de triangles pour toute la pièce. Une pièce compte pour trois des quatre objets qui tournent à la fois.

## Autres façons d'écrire, comparées

| Façon | Pourquoi pas |
|---|---|
| `position: [x, y, z]`, `rotation: [x, y, z]` (three.js, Unity) | trois axes à retenir pour poser une chaise, et la hauteur au milieu ; un meuble tient debout, deux mesures et un angle suffisent |
| `x:`, `y:` comme sur un `Board` | là, ce sont des cases ou des pixels d'un plateau ; ici, des mètres, et une seule place se lit d'un bloc |
| `place:` ou `position:` au lieu de `at:` | `at:` dit « quand » dans `Enter` et « où » ici ; les deux se lisent comme en anglais, et jamais dans le même bloc. Le mot le plus court gagne |
| Des mots : `against: back`, `near: Sofa` | se lit bien, mais ne dit pas où exactement ; le mur qui arrête un meuble en donne déjà l'essentiel |
| Écrire la hauteur du vase | c'est ce qui le fait flotter |
| Ranger le vase dans la table : `Model(…, children: [ … ])` | mélange l'objet et ce qu'il porte ; `on:` se lit comme on le dit |
| `Scene`, `World` | ont déjà un sens ici |

## Limites

- La pièce est rectangulaire, sans porte ni fenêtre, et sans plafond.
- Rien ne bouge dedans : ni meuble animé, ni objet qu'on touche. `through:`, `enter:` et `loop:` y sont refusés.
- Deux meubles peuvent se traverser si on les pose au même endroit.
- Un appareil qui a commencé avec les fichiers légers les garde, même s'il suit bien.
- `Room` ne va pas dans une page hors-ligne (`Offline`), comme `Model`.
- Mesurée sur le Flip 5 seulement (2026-12-28) : 59,5 images par seconde en la tournant.

## Preuves

| Règle | Essai |
|---|---|
| Le milieu, le dessous, les murs, les coins, le sens de rotation | `scene::tests::an_object_stands_where_the_author_says_and_never_in_a_wall` |
| Descendre jusqu'à toucher, choisir une planche, tourner avec ce qui porte, empiler, tomber au sol | `scene::tests::an_object_put_on_another_goes_down_until_it_touches` |
| Ce que la page reçoit : les photos, l'ordre, les valeurs par défaut | `room::tests::a_room_arrives_as_the_photos_of_its_things` |
| Vingt-six refus, chacun avec sa raison | `room::tests::a_room_refuses_with_its_reason` |
| On visite la pièce sans jamais entrer dans un meuble | `scene::tests::the_eye_visits_the_room_without_entering_the_furniture` |
| Les places de la leçon, les ombres, WebGPU et WebGL 2, le repos | dans Chrome : « une pièce meublée : huit meubles (3D) » |
| Les photos, les gestes, « en grand », l'appareil qui ralentit, axe, sans carte graphique, un fichier qui manque | dans Chrome : « une pièce meublée dans une page (Room) » |
