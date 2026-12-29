# Reprendre ici

Pour la session qui prend la suite (le PC de Yocthan peut s'éteindre, faute de courant). Cette note est tenue à jour sur la dernière branche de la chaîne. Le détail est dans le [journal](JOURNAL.md).

**Au 2026-12-28 : la pièce meublée est dans `main` (PR 11 et 12)** ; le visiteur qui y entre et y marche est dans la branche `langage/le-visiteur` (PR 13). Dépôt `yocthanm-end/Metaverse`.

## Où on en est

- Dans `main` : le mot de passe (`ADR-114`), la zone de dessin (`ADR-115`), prévenir page fermée (`ADR-119`), `keep` avec `holo serve`, l'objet en 3D (`ADR-123`) et la matière qu'on traverse (`ADR-124`, leçon 146).
- Les leçons 138, 137, 17 et 142 sont essayées sur son téléphone et validées par Yocthan le même jour (« J'ai déjà tout essayé »). Une correction, s'il en trouve une, se fait dans une petite PR à part.
- **Plus d'essais demandés sur d'autres téléphones** que le Flip 5 (« c'est un peu compliqué ») : on part des validations actuelles.

## La prochaine étape

Décidé par Yocthan le 2026-12-27 : finir ce qui est validé, puis avancer **petit à petit**, un point à la fois, dans cet ordre.

1. **Le panier suit le visiteur** : fait (`ADR-125`), dans `main` (PR 10).
2. **Du simple objet au monde** : **la pièce meublée** est faite. Le moteur et les mots, `Room` et `at:`, `turn:`, `on:` dans ses `Model`, sont dans `main` (`ADR-126`, leçon 147).
   - **On y entre et on y marche** : `Visitor(at:, avatar:, view:)` (« Oui, construis Visitor avec avatar et la leçon 148 », `ADR-127`), branche `langage/le-visiteur`. Le visiteur est un point lumineux, ou porte un objet d'un seul bloc.
   - Mesurées sur le Flip 5 le 2026-12-28 : 59,5 images par seconde en tournant et en marchant (tableau dans `moteur/README.md`). Ses deux remarques, corrigées le jour même : « les murs » (gris à l'ombre, reflet brûlé), puis les commandes mélangées (deux ronds visibles, « Marcher » et « Regarder » ; **une commande, un bouton**). La PR 13 attend son accord avant d'être fusionnée. Si les ronds lui conviennent, les étendre à la pièce sans visiteur et à l'objet seul (leçons 145 à 147).
   - Ensuite, à discuter avec lui avant de construire, un point à la fois : un corps humain qui marche (lui montrer des images d'abord ; `holo prepare` refuse encore les squelettes, `src/prepare.rs`) ; les personnages de l'auteur (`Character`, mot gardé) ; des blocs à assembler ; plusieurs visiteurs ensemble.
3. **L'IA dans le langage** : la piste est dans [`PLAN-3D.md`](../04-roadmap/PLAN-3D.md), « Après la chaise ».
4. **Le paiement, en dernier** (« on va faire le paiement en dernier » ; #252 de l'ancien dépôt, `yocthanmabeka/Oyo-Oyo` ; `ADR-120`, leçon 143). « Comme un vrai paiement » : une **phase d'essai** et une **phase en ligne**. Une prise universelle, aucun prestataire imposé, jamais un numéro de carte sur la page ni chez l'auteur. Le montant se calcule sur le serveur, jamais d'après une valeur gardée (`ADR-125`).

## Ce qu'il faut savoir sur la 3D

- Fait sur le Flip 5, par le câble : 59,7 images par seconde partout, tableau dans `moteur/README.md`. Compter avec `frames_drawn`, jamais les images de la page, et sans toucher l'écran.
- Fait aussi : 15 minutes débranché, aucune image en retard, 4 % de batterie, pas de chauffe.
- Fait aussi : de tout près, avec les bords lisses et les points, 59,7 images par seconde jusqu'au bout, et pendant 15 minutes débranché.
- Fait aussi : traverser la matière (leçon 146), 59,5 à 59,7 images par seconde en WebGPU, 58,8 à 59,7 en WebGL 2, avec jusqu'à 110 000 points par image (`BEADS`, dans `src/detail.rs`).
- Jamais mesuré : un téléphone modeste. Pour le faire : `/mondes/big-bang.holo?solid=chair&measures=1`, puis avec `&webgl` ; `&tier=high`, `normal` ou `light` fixe le palier.
- À régler d'après ces mesures : les seuils du garde (`WINDOW`, `CALM`, dans `src/detail.rs`), qui sont des paris. `outils/mesures/duree.js` fait zoomer sans arrêt : il convient aussi à la chaise.
- À mesurer aussi : le calcul du ciel (0,11 s en natif dans le nuage), le décodage des images, la mémoire de l'onglet par le câble.
- WebGPU se vérifie dans le nuage : les réglages de Chrome sont dans le journal, à l'étape 7.
- Refaire la chaise : télécharger le glTF de Poly Haven avec ses images, puis `holo prepare Rockingchair_01_1k.gltf chaise.holo3d --rights "…"` ; la légère, la fine (si les images font 2 048 points ou plus) et la photo s'écrivent avec elle. La chaise actuelle vient de l'original en 2K. Les images du modèle vont dans `textures/`, à côté.
- Fait au retour du PC : tout se construit sous Windows, et les quatre essais Chrome de la 3D y passent en vrai WebGPU (Intel UHD), à 60 images par seconde. Le détail est dans le journal.

## Les règles de Yocthan

- **Chirurgical** : le plus petit changement juste, vérifié avant d'être annoncé. Pas de correction en cascade.
- **On code tout, on essaie quand il dit « test »**, téléphone compris. Ne jamais lui demander un essai entre-temps ; une capture aux étapes 3 (faite) et 6.
- Enregistrer et envoyer souvent, même inachevé, et tenir cette note à jour.

## Fusionner

- `bash outils/fusionner.sh <numéro>`, toujours. Depuis le 2026-12-27, il écrit la fusion par Git, avec l'adresse anonyme : `gh pr merge` signerait avec l'e-mail personnel du compte `yocthanm-end`, et le dépôt est public.
- Une pile de PR : après chaque fusion, `gh pr edit <suivante> --base main`. Les commits ne changent pas, leurs tests verts restent valables.
