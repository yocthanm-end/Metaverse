# ADR-115 — La zone de dessin du visiteur : `Sketch(value:, label:)`

- Statut : ACCEPTÉ (Yocthan a dit « Oui » le 2026-10-09 à l'ouverture sous ces conditions)
- Date : 2026-10-10 (le moteur et la leçon) ; 2026-12-26 (la décision écrite, la reprise)
- Responsable : Yocthan Mabeka
- Discussions sources : l'issue #247 (« dessiner librement »), l'une des huit fonctions ouvertes sous conditions (issues 246 à 253) ; les deux avis, avec leurs sources : `proposals/Claude/contraintes-2026-10-09/README.md` (fonction 6) et `proposals/Gemini/contraintes-2026-10-09/README.md` (fonction 6)
- Validation : Yocthan, le 2026-10-09, « Oui », à l'ouverture des huit fonctions, sous les conditions de l'issue.
- Projets affectés : HoloCode, HoloEngine, le serveur (`holo serve`)

## Contexte

- Une page montrait déjà un dessin écrit par l'auteur (`Drawing`, `ADR-072`), mais le visiteur, lui, ne pouvait rien dessiner : ni signer, ni annoter, ni faire un dessin d'enfant.
- Le web, par défaut : `<canvas>` est une surface muette. L'auteur écrit tout en JavaScript : suivre le doigt, lisser, annuler, garder, envoyer. Il oublie souvent `touch-action` (la page défile sous le doigt au lieu de dessiner), le clavier, et le lecteur d'écran, pour qui un `canvas` est un rectangle vide. Le dessin est une image lourde, qu'on ne peut ni corriger ni vérifier.
- Les deux avis concluent : ouvrir la zone de dessin du **visiteur**, tenue par le moteur ; l'auteur n'écrit jamais de code de dessin.

## Décision

```holo
Page(
  title: "Dessine un chat",
  state: State(drawing: ""),
  keep: [drawing],
  children: [
    Sketch(value: drawing, label: "Ton dessin : un chat", export: [svg, png]),
  ],
)
```

1. **`Sketch(value: drawing, label: "…")`** : une feuille où le visiteur dessine, au doigt, à la souris, au stylet ou au clavier. `value:` nomme un texte de la page, déclaré vide ; `label:` est obligatoire.
2. **Les outils sont là d'office** : la couleur, l'épaisseur, « Annuler », « Effacer ». L'auteur ne règle que ce qui est proposé : `colors: ["navy", "#1a1a1a"]` (12 au plus), `thickness: [2, 6, 12]` (5 au plus), la feuille (`width:` et `height:` ensemble, 400 sur 300 par défaut) et `export: [svg, png]`. L'apparence du bloc reste dans les styles (`ADR-017`).
3. **Chaque trait est une donnée**, pas une image : sa couleur, son épaisseur et ses points, en nombres entiers, dans l'unité de la feuille (`#c62828 5 120,30 140,35`). La page recueille les points ; **le moteur** les range dans la feuille, les lisse, les simplifie (Ramer-Douglas-Peucker) et les borne. Le même geste donne le même dessin partout.
4. **Des bornes tenues par le moteur** : 200 traits, 500 points par trait, 12 000 octets par dessin, 4 zones par page. Un trait de trop n'est pas gardé, et la page dit pourquoi.
5. **Un dessin est une valeur comme une autre, là où c'est sûr** : `keep:` et `visit:` le gardent, `Form` l'envoie (`required: true` : un trait au moins), `Shared` le partage par un toucher (`wall.set(drawing)`), `If(drawing, not: "")` le teste. On ne dessine pas directement sur un dessin partagé.
6. **Un dessin qui vient d'ailleurs est relu strictement** (le navigateur, un formulaire reçu, une valeur partagée, des données) : une couleur ou une épaisseur que la feuille ne propose pas, un point hors de la feuille, un nombre mal écrit, un dessin trop lourd, et il est refusé tout entier.
7. **L'image enregistrée est fabriquée par le moteur**, d'après ces nombres seuls : aucun texte du visiteur n'entre dans le SVG, rien ne s'y exécute. Le PNG est cette image, dessinée par le navigateur.
8. **Le téléphone** : la feuille seule prend le geste (`touch-action: none`) ; à côté, la page défile ; à deux doigts sur la feuille, elle défile aussi.
9. **Le clavier dessine** : les flèches déplacent la pointe, Entrée ou Espace pose puis lève le crayon, Échap oublie le trait en cours, Ctrl+Z annule. Les outils sont de vrais boutons.
10. **Le lecteur d'écran sait ce qui est dessiné** : « 3 traits (2 en noir, 1 en rouge), en haut à gauche. », dit par le moteur à chaque changement.
11. **Sans JavaScript**, le dessin gardé se voit ; dessiner demande JavaScript, et la page le dit.

## Comparaison faite avant de choisir

| Question | Options | Choix, et pourquoi |
|---|---|---|
| Le nom | `CanvasInput` (avis Gemini) ; `DrawingCanvas` ; `Drawing(input: true)` ; **`Sketch`** | un seul mot, connu, qui dit que c'est le visiteur qui trace ; `Drawing` est déjà le dessin de l'auteur ; `Canvas` promettrait le `<canvas>` du web, et son code |
| Ce qu'on garde | une image PNG ; les points bruts ; **des traits lissés, simplifiés et bornés** | une image pèse lourd et ne s'annule pas ; des points bruts font des milliers de nombres par trait ; un trait simplifié se vérifie, s'annule et voyage dans un formulaire |
| Qui lisse | la page (JavaScript) ; **le moteur** | le même calcul partout, et le serveur peut relire ce qui arrive |
| Les couleurs libres | un sélecteur complet ; **une courte liste, vérifiée** | une couleur trop claire ne se verrait pas sur la feuille blanche : le moteur demande un contraste de 3 pour 1 (WCAG 1.4.11) |
| Dessiner à plusieurs sur la même feuille | en direct, trait par trait ; **par un toucher, le dessin entier** | un trait par message ferait des centaines d'envois ; le toucher passe déjà par l'arbitre du serveur et son frein (`ADR-079`, `ADR-080`) |

## Ce qui est refusé, et pourquoi

- `label:` absent ou vide ; `value:` absent, qui n'est pas un texte de la page, qui ne commence pas vide, ou déjà pris par une autre zone.
- Une couleur trop claire, transparente, proposée deux fois ; une épaisseur hors de 1 à 64 ; `width:` sans `height:`.
- `required: true` hors d'un `Form` : il se vérifie à l'envoi.
- Écrire dans un dessin autrement qu'en dessinant : un champ (`Input`), un appareil (`Device`), un module, `Split`, un import (`Transfer`). `signature.set("")` l'efface, et un dessin se copie dans un autre de la même feuille.

## Les défauts du web évités

- **La page qui défile sous le doigt** : seulement hors de la feuille, ou à deux doigts.
- **Le `canvas` muet** : un nom obligatoire, une description tenue à jour, le clavier.
- **Un SVG venu du visiteur, qui porte un script** : aucun SVG n'entre jamais ; celui qui sort est fait de nombres.
- **Le dessin perdu au rechargement** : `keep: [drawing]`, un mot.

## Limites, honnêtement

- Pas de calques, de gomme, de remplissage, d'image de fond ni de pression du stylet : c'est une feuille et des crayons, pas un logiciel de dessin.
- **La modération est à l'auteur** : un mur partagé montre ce que chacun y met. Le moteur borne le poids et la vitesse, pas le sujet.
- Dessiner au clavier est possible, mais lent.
- Pas encore essayé avec un vrai stylet ni sur un vrai téléphone : le doigt et le stylet sont simulés dans Chrome.

## Critères de validation

- Tests du moteur, `sketch::tests` : `a_sketch_is_a_drawing_area_with_its_tools`, `a_stroke_is_smoothed_simplified_and_kept_as_data`, `a_stroke_out_of_bounds_is_refused_from_the_page`, `a_drawing_from_elsewhere_is_read_strictly_wherever_it_enters`, `the_saved_image_is_made_by_the_engine_only`, `the_checks_refuse_what_would_misuse_a_drawing`, `a_shared_drawing_changes_only_by_a_tap`, `a_drawing_travels_in_a_form`, `the_colours_are_named_and_readable`.
- Dans Chrome : « une zone de dessin : au doigt, à la souris, au stylet et au clavier ; […] sans JavaScript, le dessin se voit (leçon 138, serve) ».
- La leçon `138-une-zone-de-dessin.holo`.
