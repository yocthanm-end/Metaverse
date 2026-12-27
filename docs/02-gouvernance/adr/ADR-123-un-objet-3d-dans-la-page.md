# ADR-123 — Un objet 3D dans la page : `Model(source:, label:)`

- Statut : ACCEPTÉ (Yocthan a dit « Oui, construis `Model` comme ça » le 2026-12-26 ; essayé par lui sur son Flip 5 le 2026-12-27, d'où les règles 5 et 8)
- Date : 2026-12-27
- Responsable : Yocthan Mabeka
- Discussions sources : `docs/04-roadmap/PLAN-3D.md`, étape 11 ; la conversation du 2026-12-26 sur la façon d'écrire un modèle 3D en C, en C++ et dans Unreal
- Décisions liées : `ADR-016` (un mot connu garde son sens), `ADR-048` (une qualité, jamais une technique), `ADR-049` (objets préparés, `.holo3d`, paliers)
- Projets affectés : HoloCode, HoloEngine

## Contexte

- Le moteur savait montrer une chaise (étapes 4 à 9), par une adresse d'essai. Aucun mot du langage n'y menait.
- Ailleurs : raylib, Unity et `<model-viewer>` disent « model ». `Object` est trop vague ; `Shape` et `Scene` ont déjà un sens ici.

## Décision

```holo
Model(source: "chair.holo3d", label: "A dark wooden rocking chair")
```

1. **Un seul mot nouveau**, qui s'écrit comme `Image` et `Video`. `label:` est obligatoire : c'est ce qu'entend une personne qui ne voit pas l'objet.
2. **Rien d'autre à écrire** : la lumière, la qualité, la caméra et les gestes viennent du moteur. Un style change le cadre (`aspect-ratio`, 4/3 au départ).
3. **`holo prepare` écrit trois fichiers, ou quatre**, à garder ensemble :
   - `chair.holo3d`, l'objet ;
   - `chair.light.holo3d`, le même pour un appareil modeste (images de 512 points, 2 000 triangles au plus) ;
   - `chair.fine.holo3d`, seulement si le modèle a des images d'au moins 2 048 points : le même, avec des images de 2 048 points. Il ne se télécharge que lorsqu'on s'approche assez pour les voir, et jamais sur un appareil modeste ;
   - `chair.jpg`, sa photo, prise avec la caméra, le soleil et le ciel du moteur (`src/photo.rs`).
4. **La photo d'abord.** La page arrive avec elle : le visiteur voit l'objet tout de suite, et la 3D prend sa place sans que rien ne saute. Sans JavaScript, sans carte graphique ou si le fichier manque, la photo reste. Sur papier aussi.
5. **Un toucher l'ouvre en grand** (demandé par Yocthan le 2026-12-27) :
   - un toucher, un clic, Entrée ou le bouton du coin : l'objet grandit depuis sa place et remplit l'écran ; tous les gestes sont alors pour lui ;
   - il tourne dans tous les sens, par-dessus et par-dessous, sans jamais se bloquer ;
   - deux doigts, ou la molette, approchent **ce qu'ils montrent**, qui reste sous eux, jusqu'à deux millièmes du rayon de l'objet : un peu plus d'un millimètre pour la chaise ; dans le vide, ils approchent la matière visible la plus proche d'eux ;
   - ✕, Échap ou le retour du téléphone le remettent dans la page, vu en entier.
6. **Dans la page, les gestes la laissent défiler** :
   - un doigt de côté tourne l'objet ; de haut en bas, il fait défiler la page ; deux doigts approchent l'objet, pas la page ;
   - la molette fait défiler la page ; avec Ctrl (ou un pincement sur un pavé tactile), elle approche l'objet ;
   - au clavier : les flèches, + et −. Tab s'en va.
   - Un mode d'emploi d'une phrase se montre, puis s'efface au premier geste.
7. **Seulement ce qui sert.** Le moteur et l'objet ne se téléchargent que lorsqu'un `Model` approche de l'écran. Immobile, rien ne se dessine. **Quatre objets tournent à la fois** ; au-delà, un objet sorti de l'écran redevient sa photo et laisse sa place.
8. **La matière est pleine, et faite de points** (demandé par Yocthan le 2026-12-27) :
   - **L'œil ne traverse jamais la matière**, sauf si l'auteur le permet (`through:`, `ADR-124`). Quand on tourne tout près, il recule pour en faire le tour, comme une main posée sur l'objet.
   - **De tout près, la surface se fragmente** : chaque point de ses images devient une bille dès qu'il mesure cinq pixels ; en approchant encore, elle se divise en quatre, et ainsi de suite.
   - **Un petit panneau le dit** : « Dans la matière · un point : 0,3 mm ». Il s'en va quand on recule. Un lecteur d'écran l'annonce une fois.
   - **De loin, l'objet reste entier** tant que l'œil le distingue : les points du lointain (`PLAN-3D.md`, étape 8) ne commencent que sous 26 pixels, la taille d'une icône.
   - Les bords sont lisses : quatre échantillons par pixel, à tous les paliers.

## Conséquences

- Chaque objet a son moteur et sa place sur la carte graphique. Plusieurs objets dans une même scène demanderont autre chose.
- Si plus de quatre `Model` sont à l'écran en même temps, les autres gardent leur photo.
- `Model` ne va pas dans une page hors-ligne (`Offline`), comme `Video`.

## Gardé pour plus tard, seulement si une page en a besoin

- `turn: true` : l'objet tourne tout seul.
- Plusieurs objets, leurs places et leurs rencontres : étendre `Board` et `When(A, meets: B)`, sans mot nouveau.
- Laissés de côté : des mots pour la lumière, la caméra et les matières.

## Limites

- Un objet sans images (une couleur unie) reste lisse de tout près : il n'a pas de points à montrer.
- Les points plus petits que ceux des images sont inventés : la couleur de l'image, un peu variée. Entrer dans un point pour y trouver un monde reste à construire.
- En tournant de tout près, l'œil saute par-dessus un barreau qui passe devant lui, au lieu de glisser.
- En WebGPU, si la carte graphique lâche en route, la photo ne revient pas (en WebGL 2, elle revient).
- La photo est prise en 4/3 : dans un cadre d'une autre forme, elle est recadrée, et l'objet peut sauter un peu quand il arrive.

## Preuves

| Règle | Essai |
|---|---|
| Les refus, chacun avec sa raison (un `.glb` renvoie à `holo prepare`) | `model::tests::a_model_refuses_with_its_reason` |
| La photo suit les règles du moteur : la profondeur, les faces, le relief | `photo::tests` |
| L'œil reste hors de la chaise : 24 départs, 80 pas chacun, à plus d'un demi-millimètre ; l'écart et la sortie de la matière | `solid::tests::the_eye_goes_round_the_matter_and_never_through_it`, `the_matter_is_measured_from_outside_and_from_inside` |
| L'approche arrive toujours à la matière : 120 départs au hasard, dans le vide compris | `solid::tests::approaching_never_stops_half_way` |
| Un point devient quatre ; le lointain commence sous 26 pixels | `detail::tests` |
| Les points, le panneau, le tour de tout près, les images fines seulement de près | dans Chrome : « dans la matière (Model) » |
| Le tour complet sans arrêt ni saut ; ce qui est sous les doigts y reste jusqu'à la surface ; le retour à l'objet entier | `solid::tests` |
| En grand : toucher, clic, Entrée, ✕, Échap, onze gestes de tour, l'approche | dans Chrome : « un objet 3D en grand (Model) » |
| Rien ne saute de la photo à l'objet | dans Chrome : écart moyen de 1,7 sur 255 ; 123,5 quand on retire le fond noir (contre-épreuve) |
| Les gestes, le défilement, quatre à la fois, la photo sans JavaScript et sans carte graphique, axe | dans Chrome : « un objet 3D dans une page (Model) » |
| WebGPU | dans le nuage : six objets à la suite, quatre à la fois, aucune erreur |
