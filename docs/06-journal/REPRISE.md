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
| pas encore ouverte | `claude/laughing-davinci-6f1ly8` | la 3D, étapes 4 à 6 : `holo prepare`, la chaise en `.holo3d`, posée dans le moteur (`?solid=chair`), en bois sous un ciel | suite Chrome entière en cours |

Les PR 2 à 6 sont vertes. La PR 7 est rouge pour un seul essai, « comptes : QR local relu », sans lien avec la 3D et réussi cinq fois sur cinq dans le nuage : **à relancer**.

## La prochaine étape

**L'étape 7 de [`PLAN-3D.md`](../04-roadmap/PLAN-3D.md)** : les textures. Pas commencée, et elle attend le mot de Yocthan : l'étape 6 finit par une capture de la chaise en bois, avec la question « est-ce que ça fait réel ? ».

- Le ciel est calculé (`sky.rs`), pas une photo : le choix est à confirmer par Yocthan.
- `holo prepare` lit déjà les images d'un modèle, mais n'en garde qu'une couleur moyenne : il faudra écrire les coordonnées de texture et les images dans le `.holo3d`.
- La chaise a besoin de ses trois images (couleur, relief, `arm`), dans `textures/` à côté du glTF.
- Le calcul du ciel (0,11 s en natif dans le nuage) est à mesurer sur un téléphone.
- À l'étape 8, l'écart écrit dans le fichier est une estimation : le mesurer avant de choisir un niveau d'après lui.
- Refaire la chaise : télécharger le glTF de Poly Haven avec ses images, puis `holo prepare Rockingchair_01_1k.gltf chaise.holo3d --rights "…"`.
- Au retour du PC : vérifier que `cargo build` passe sous Windows (`meshopt` compile du C++).

Ensuite : étapes 8 à 10, puis le paiement (#252 de l'ancien dépôt, `yocthanmabeka/Oyo-Oyo`).

## Les règles de Yocthan

- **Chirurgical** : le plus petit changement juste, vérifié avant d'être annoncé. Pas de correction en cascade.
- **On code tout, on essaie quand il dit « test »**, téléphone compris. Ne jamais lui demander un essai entre-temps ; une capture aux étapes 3 (faite) et 6.
- Une correction faite plus bas dans la chaîne remonte par fusion dans les branches suivantes.
- Enregistrer et envoyer souvent, même inachevé, et tenir cette note à jour.

## À ne pas oublier au moment de fusionner

- La PR 1 ne sera verte qu'avec la correction de la PR 2.
- Le grand tableau du web (`docs/01-holocode/TABLEAU-WEB.md` et sa page en ligne) : ajouter le mot de passe, le dessin et les notifications.
- À décider avec Yocthan : un panier rempli avec JavaScript ne suit pas le visiteur qui crée ensuite un compte.
