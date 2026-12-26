# Reprendre ici

Pour la session qui prend la suite (le PC de Yocthan peut s'éteindre, faute de courant). Cette note est tenue à jour sur la dernière branche de la chaîne. Le détail est dans le [journal](JOURNAL.md).

**Au 2026-12-26, 18 h : Yocthan continue sur son téléphone, la session du PC ne touche plus à rien** — dépôt `yocthanm-end/Metaverse`.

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

Les PR 2, 3 et 4 sont vertes. Sur les PR 5 et 6, la suite complète avait trouvé deux essais ratés, une seule cause : la copie hors-ligne refusait `sketch.js` (« Ressource hors du contrat »). Corrigé dans la PR 5 et remonté dans les 6 et 7. **À faire en arrivant : regarder que la suite complète des PR 5, 6 et 7 est verte.**

## La prochaine étape

**L'étape 4 de [`PLAN-3D.md`](../04-roadmap/PLAN-3D.md)** : `holo prepare chaise.gltf` écrit `chaise.holo3d`. Pas encore commencée. Une nouvelle branche, posée sur `trois-d/premier-objet-plein`.

- Les règles du fichier : `ADR-049`, § 2 (des données, jamais du code ; versionné ; toutes les tailles vérifiées avant d'allouer).
- La géométrie seule d'abord, avec plusieurs niveaux de détail. La matière et les textures viennent aux étapes 6 et 7.
- `solid.rs` a déjà les conventions, la caméra et `Mesh` ; `renderer.rs` sait poser un `Mesh` (`place_solid`).
- La chaise : « Rockingchair 01 », Jorge Camacho, Poly Haven, CC0 ; 11 866 triangles ; 1,7 Mo en 2K. Ses fichiers : `https://api.polyhaven.com/files/Rockingchair_01`.

Ensuite : étapes 5 à 10, puis le paiement (#252 de l'ancien dépôt, `yocthanmabeka/Oyo-Oyo`).

## Les règles de Yocthan

- **Chirurgical** : le plus petit changement juste, vérifié avant d'être annoncé. Pas de correction en cascade.
- **On code tout, on essaie quand il dit « test »**, téléphone compris. Ne jamais lui demander un essai entre-temps ; une capture aux étapes 3 (faite) et 6.
- Une correction faite plus bas dans la chaîne remonte par fusion dans les branches suivantes.
- Enregistrer et envoyer souvent, même inachevé, et tenir cette note à jour.

## À ne pas oublier au moment de fusionner

- La PR 1 ne sera verte qu'avec la correction de la PR 2.
- Le grand tableau du web (`docs/01-holocode/TABLEAU-WEB.md` et sa page en ligne) : ajouter le mot de passe, le dessin et les notifications.
- À décider avec Yocthan : un panier rempli avec JavaScript ne suit pas le visiteur qui crée ensuite un compte.
