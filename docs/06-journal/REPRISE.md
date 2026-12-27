# Reprendre ici

Pour la session qui prend la suite (le PC de Yocthan peut s'éteindre, faute de courant). Cette note est tenue à jour sur la dernière branche de la chaîne. Le détail est dans le [journal](JOURNAL.md).

**Au 2026-12-27, au matin : le PC a repris la main, avec l'accord de Yocthan (« On commence la 3D et les tests sur PC »). La phase d'essais est ouverte.** — dépôt `yocthanm-end/Metaverse`.

## Où on en est

Une seule chaîne de PR, chacune posée sur la précédente. **Rien n'est fusionné**, et rien ne l'est avant la fin de ses essais (ouverts le 2026-12-27).

| PR | Branche | Contenu | État |
|---|---|---|---|
| 1 | `rangement/textes-retrouves-sur-le-pc` | textes retrouvés sur le PC | rouge : les deux essais que la PR 2 répare |
| 2 | `essais/navigateur-github` | le dessin sur les appareils modestes | fini |
| 3 | `langage/keep-holo-serve` | `keep` avec `holo serve` | fini |
| 4 | `langage/mot-de-passe` | `ADR-114`, leçon 137 | fini |
| 5 | `langage/zone-de-dessin` | `ADR-115`, leçon 138 | fini |
| 6 | `langage/notifications` | `ADR-119`, leçon 142 | fini |
| 7 | `trois-d/premier-objet-plein` | la 3D, étapes 1 à 3 | fini |
| 8 | `claude/laughing-davinci-6f1ly8` | la 3D, étapes 4 à 9 et 11 : `Model` (`ADR-123`, leçon 145), `holo prepare`, la chaise en `.holo3d`, posée dans le moteur (`?solid=chair`), en bois sous un ciel, avec ses images ; le lointain en points et les paliers ; en grand au toucher, bords lisses, images fines de près, la matière en points et le panneau « Dans la matière » ; traverser la matière, `through: all` ou certains côtés (`ADR-124`, leçon 146) | mesuré sur le Flip 5 ; en attente de l'avis de Yocthan |

Les PR 2 à 7 sont vertes. La 8 est verte jusqu'au commit `872f17a` (la leçon 146) ; lire le résultat de l'envoi suivant (le panneau sur un écran étroit). Sur le PC, les sept essais Chrome de la 3D passent.

## La prochaine étape

**L'étape 10 de [`PLAN-3D.md`](../04-roadmap/PLAN-3D.md)** : les mesures, avec Yocthan et ses téléphones, quand il dira « test ». L'étape 11 est faite : `Model(source:, label:)`.

- À essayer aussi, sur le téléphone : la leçon 145 (tourner, pincer, défiler par-dessus la chaise).
- Fait sur le Flip 5, par le câble : 59,7 images par seconde partout, tableau dans `moteur/README.md`. Compter avec `frames_drawn`, jamais les images de la page, et sans toucher l'écran.
- Fait aussi : 15 minutes débranché, aucune image en retard, 4 % de batterie, pas de chauffe.
- Fait aussi : de tout près, avec les bords lisses et les points, 59,7 images par seconde jusqu'au bout, et pendant 15 minutes débranché.
- Fait aussi : traverser la matière (leçon 146), 59,5 à 59,7 images par seconde en WebGPU, 58,8 à 59,7 en WebGL 2, avec jusqu'à 110 000 points par image (`BEADS`, dans `src/detail.rs`).
- À mesurer encore : le Flip 3 ; un téléphone modeste. `/mondes/big-bang.holo?solid=chair&measures=1`, puis avec `&webgl` ; `&tier=high`, `normal` ou `light` fixe le palier.
- À régler d'après ces mesures : les seuils du garde (`WINDOW`, `CALM`, dans `src/detail.rs`), qui sont des paris. `outils/mesures/duree.js` fait zoomer sans arrêt : il convient aussi à la chaise.
- À mesurer aussi : le calcul du ciel (0,11 s en natif dans le nuage), le décodage des images, la mémoire de l'onglet par le câble.
- WebGPU se vérifie dans le nuage : les réglages de Chrome sont dans le journal, à l'étape 7.
- Refaire la chaise : télécharger le glTF de Poly Haven avec ses images, puis `holo prepare Rockingchair_01_1k.gltf chaise.holo3d --rights "…"` ; la légère, la fine (si les images font 2 048 points ou plus) et la photo s'écrivent avec elle. La chaise actuelle vient de l'original en 2K. Les images du modèle vont dans `textures/`, à côté.
- Fait au retour du PC : tout se construit sous Windows, et les quatre essais Chrome de la 3D y passent en vrai WebGPU (Intel UHD), à 60 images par seconde. Le détail est dans le journal.

Ensuite : le paiement (#252 de l'ancien dépôt, `yocthanmabeka/Oyo-Oyo`).

## Les règles de Yocthan

- **Chirurgical** : le plus petit changement juste, vérifié avant d'être annoncé. Pas de correction en cascade.
- **On code tout, on essaie quand il dit « test »**, téléphone compris. Ne jamais lui demander un essai entre-temps ; une capture aux étapes 3 (faite) et 6.
- Une correction faite plus bas dans la chaîne remonte par fusion dans les branches suivantes.
- Enregistrer et envoyer souvent, même inachevé, et tenir cette note à jour.

## À ne pas oublier au moment de fusionner

- La PR 1 ne sera verte qu'avec la correction de la PR 2.
- Le grand tableau du web (`docs/01-holocode/TABLEAU-WEB.md` et sa page en ligne) : ajouter le mot de passe, le dessin, les notifications, `Model` et `through:`.
- À décider avec Yocthan : un panier rempli avec JavaScript ne suit pas le visiteur qui crée ensuite un compte.
