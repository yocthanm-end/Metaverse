# Reprendre ici

Pour la session qui prend la suite (le PC de Yocthan peut s'éteindre, faute de courant). Cette note est tenue à jour sur la dernière branche de la chaîne. Le détail est dans le [journal](JOURNAL.md).

**Au 2026-12-26, au soir : le PC est éteint, la session du nuage (téléphone de Yocthan) a repris la 3D. Le PC, à son retour, ne reprend pas la 3D sans que Yocthan la lui rende** — dépôt `yocthanm-end/Metaverse`.

## Où on en est

Une seule chaîne de PR, chacune posée sur la précédente. **Rien n'est fusionné**, et rien ne l'est avant que Yocthan dise « test ».

| PR | Branche | Contenu | État |
|---|---|---|---|
| 1 | `rangement/textes-retrouves-sur-le-pc` | textes retrouvés sur le PC | rouge : les deux essais que la PR 2 répare |
| 2 | `essais/navigateur-github` | le dessin sur les appareils modestes | fini |
| 3 | `langage/keep-holo-serve` | `keep` avec `holo serve` | fini |
| 4 | `langage/mot-de-passe` | `ADR-114`, leçon 137 | fini |
| 5 | `langage/zone-de-dessin` | `ADR-115`, leçon 138 | fini |
| 6 | `langage/notifications` | `ADR-119`, leçon 142 | fini |
| 7 | `trois-d/premier-objet-plein` | la 3D, étapes 1 à 3 | fini |
| pas encore ouverte | `claude/laughing-davinci-6f1ly8` | la 3D, étape 4 : `holo prepare`, la chaise en `.holo3d` | fini |

Les PR 2 à 6 sont vertes. La PR 7 est rouge pour un seul essai, « comptes : QR local relu », sans lien avec la 3D et réussi cinq fois sur cinq dans le nuage : **à relancer**.

## La prochaine étape

**L'étape 5 de [`PLAN-3D.md`](../04-roadmap/PLAN-3D.md)** : lire `.holo3d` dans le moteur et poser la chaise grise dans le monde d'essai. Pas encore commencée.

- La lecture vérifiée existe : `holo3d::Model::read`, puis `Model::mesh(niveau)` rend le `Mesh` que `renderer.rs` pose (`place_solid`).
- Il reste à télécharger `moteur/mondes/chaise.holo3d` depuis la page (`?solid=chair`, sans mot nouveau dans le langage) et à écrire l'essai Chrome : de dos, les barreaux arrière sont cachés.
- Refaire la chaise : télécharger le glTF de Poly Haven, puis `holo prepare Rockingchair_01_1k.gltf chaise.holo3d --rights "…"`.
- Au retour du PC : vérifier que `cargo build` passe sous Windows (`meshopt` compile du C++).

Ensuite : étapes 6 à 10, puis le paiement (#252 de l'ancien dépôt, `yocthanmabeka/Oyo-Oyo`).

## Les règles de Yocthan

- **Chirurgical** : le plus petit changement juste, vérifié avant d'être annoncé. Pas de correction en cascade.
- **On code tout, on essaie quand il dit « test »**, téléphone compris. Ne jamais lui demander un essai entre-temps ; une capture aux étapes 3 (faite) et 6.
- Une correction faite plus bas dans la chaîne remonte par fusion dans les branches suivantes.
- Enregistrer et envoyer souvent, même inachevé, et tenir cette note à jour.

## À ne pas oublier au moment de fusionner

- La PR 1 ne sera verte qu'avec la correction de la PR 2.
- Le grand tableau du web (`docs/01-holocode/TABLEAU-WEB.md` et sa page en ligne) : ajouter le mot de passe, le dessin et les notifications.
- À décider avec Yocthan : un panier rempli avec JavaScript ne suit pas le visiteur qui crée ensuite un compte.
