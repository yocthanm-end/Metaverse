# Moteur HoloCode — sprint Big Bang

- L'éditeur (`ADR-046`) : `http://localhost:8080/editor?key=…`, l'adresse exacte affichée au démarrage du serveur.
- **Les essais dans un navigateur** : `node outils/browser-tests.mjs` (depuis `moteur/`, une fois le moteur construit). Chrome sans fenêtre ouvre toutes les leçons et joue les gestes : doigts, clavier, fenêtre, listes, données, formulaire, son, apparition, tailles, lecteur d'écran. Les mêmes essais tournent dans GitHub à chaque pull request. Avec un mot, seulement les essais qui le contiennent : `node outils/browser-tests.mjs pinch`.
- **La pile** : `http://localhost:8080/stack` — tout ce qui a été créé, le plus récent en haut, dans un seul onglet ; la page choisie s'ouvre à côté de la liste (sur un téléphone, à sa place). Pour montrer une page sans ouvrir de nouvel onglet : `node outils/show.mjs /exemples/lecons/09-zoom-et-points.holo` (la pile ouverte l'affiche ; s'il n'y en a pas, Chrome s'ouvre une fois, sur la pile).
- Statut : `ACCEPTÉ` — mesuré sur deux téléphones (environ 60 images par seconde) ; « valide tout ce qui est à laisser [à l'essai] si tu n'as pas encore validé » (Yocthan, 2026-10-06)
- Décisions mises à l'épreuve : `ADR-005` (téléphone, navigateur, 1 Go), `ADR-007` (vue en profondeur), `ADR-008` (même fichier, même résultat), `ADR-009` (format `.holo`), `ADR-010` (moteur Rust, WebAssembly, `wgpu`)
- Auteur : Claude, à la demande de Yocthan, le 2026-10-03

## Ce que c'est

La première preuve exécutable de la vision de Yocthan : un point lumineux qui se morcelle en points quand on zoome, et dans chaque point un monde, qui contient lui-même des points, sans fin. Tout est piloté par un fichier de huit lignes, [`mondes/big-bang.holo`](mondes/big-bang.holo) :

```holo
Point(
  name: Origin,
  seed: 1,
  brightness: 1.0,
  fragments: 12,
)
```

Le vocabulaire est en anglais depuis `ADR-016` ; le moteur refuse les anciens mots français en indiquant le mot à écrire.

Le décor n'est pas stocké, il est régénérable : chaque monde se calcule à partir de sa graine, et chaque point enfant reçoit une graine dérivée de celle de son parent. Descendre de mille niveaux coûte mille fois 16 octets (la graine du monde quitté et l'index du point traversé) ; le monde actif et l'aperçu du point visé sont en mémoire, le reste non. Ce qu'un humain ajoutera un jour (une commande, un objet déposé) devra être enregistré : une graine ne recrée pas les achats. Le même fichier donne le même univers sur toutes les machines, à la version du générateur près : si l'algorithme change, les mondes changent ; le test `les_valeurs_sont_figees` sert de garde-fou.

Le moteur est écrit en Rust, compilé en WebAssembly, et dessine avec `wgpu` : WebGPU quand le navigateur l'offre, WebGL 2 sinon. Le même code pourra plus tard tourner en natif, dans le navigateur propre au projet.

## Comment on s'en sert

- **Pincer** (ou la molette) : zoomer. Le point se morcelle, puis on s'approche du point visé, on aperçoit le monde qu'il contient, et on y entre.
- **Toucher** un point : il devient le point visé, signalé par un halo blanc qui respire ; c'est dans lui que l'on entre en zoomant. Tant qu'on n'a touché aucun point, la cible est celui qui est au centre.
- **Glisser** avec un doigt : tourner le monde.
- **Pincer dans l'autre sens** : dézoomer jusqu'à ressortir dans le monde parent.
- **Pause** : le bouton « pause », en bas à droite, arrête tout calcul et tout dessin ; « reprendre » relance. Le monde se met aussi en pause tout seul quand l'onglet est caché.
- Les mesures sont cachées : le petit bouton « mesures », en bas à droite, les affiche avec le bouton « Copier le rapport » (ou `?measures=1` dans l'adresse).

## Construire et lancer

Il faut Rust (avec la cible `wasm32-unknown-unknown`) et Node.

```powershell
cd moteur
.\outils\build.ps1        # cargo test, cargo build (wasm), wasm-bindgen → web/pkg
node outils/server.mjs        # http://localhost:8080
```

Le script construit deux paquets : `web/pkg` (le moteur entier, avec le dessin) et `web/pkg-light` (le moteur léger, sans le dessin, `ADR-053`) ; une page prend le léger, et ne fait venir le dessin que si elle montre des points ou des mondes. Le script télécharge `wasm-bindgen` 0.2.100 dans `outils/bin/` s'il manque. Le serveur compresse en Brotli, comme un vrai hébergement ; un gros fichier l'est un peu moins fort (environ un sixième plus lourd), pour que la première page n'attende pas.

### Servir un site avec `holo serve` (ADR-074)

```powershell
cd moteur
cargo build --release --bin holo
.\target\release\holo serve ..\exemples\lecons 8080     # http://localhost:8080/14-prix.holo
```

Le premier vrai serveur, en Rust : il sert le dossier donné, fabrique chaque page avec les valeurs du visiteur et les range dans `holo-data/site.sqlite` (jamais servi, jamais versionné). Les boutons et les formulaires `Form` marchent même JavaScript coupé : le serveur fait tourner le même arbitre, et range les messages reçus dans la même base (`holo messages ..\exemples\lecons` les affiche, ADR-075). La base est sauvegardée au démarrage et chaque jour dans `holo-data/backups/` (les quatorze plus récentes ; `holo backup ..\exemples\lecons` en ajoute une, ADR-076) : pour revenir à une sauvegarde, arrêter le serveur et la copier à la place de `holo-data/site.sqlite`. L'éditeur et la pile passent encore par `node outils/server.mjs`.

Les données d'un autre site (`Data(from: "https://…")`, ADR-116) sont lues par `holo serve`, jamais par le navigateur du visiteur. Les sites permis s'écrivent un par ligne dans `holo-data/sites.txt`, avec leur clé s'ils en demandent une (`api.exemple.org ?appid=ta-clé` ou `api.exemple.org X-Api-Key: ta-clé`) ; au démarrage, le serveur dit les sites permis (jamais leur clé) et les pages qui lisent un site non permis. Pour les essais seulement, `HOLO_TEST_ONLY_INSECURE_SITE=meteo.test:43210` fait lire le site `meteo.test` en HTTP clair sur ce PC ; le serveur l'annonce, et il est éteint sans la variable.

Paramètres d'adresse utiles : `?zoom=3.4` démarre à un zoom donné (pour les captures), `?world=nom` charge `mondes/nom.holo`.

Un module venu d'ailleurs (`Module(from: "https://….wasm", sha256: "…", license: "…")`, ADR-118) dont la copie manque à côté de la page est téléchargé une fois par `holo serve`, à la première demande, par le même chemin sûr que les données d'un autre site (redirections suivies, cinq au plus, en HTTPS : le fichier est épinglé par son empreinte) ; vérifié, il est rangé à côté de la page, et le journal le dit : garde la copie avec ton projet. Le navigateur du visiteur ne va jamais chez l'autre site. L'interrupteur des essais (`HOLO_TEST_ONLY_INSECURE_SITE`) vaut aussi pour lui. Le serveur d'essai de Node ne télécharge rien : la copie doit être là.

Chaque page servie dit au navigateur de quels sites elle peut intégrer une page (`Embed`, ADR-117) : `Content-Security-Policy: frame-src https://www.openstreetmap.org …`, seulement les sites de `Page(embeds: […])`, et `frame-src 'none'` pour une page qui n'en liste pas. Le serveur d'essai de Node n'envoie pas cet en-tête.

Le champ mot de passe (`Input(type: password)`, ADR-114) ne s'ouvre qu'en HTTPS ou sur ce PC : `holo serve` le ferme pour une demande qui vient d'ailleurs en `http://` (un téléphone sur le Wi-Fi), et refuse un envoi forgé ; derrière un proxy HTTPS, fixer `HOLO_ORIGIN` comme pour les clés d'accès. D'un nouveau mot de passe, il ne garde que l'empreinte Argon2id ; celui d'un compte, il le vérifie avec le frein des comptes. Il n'écrit jamais un mot de passe, ni dans la base, ni dans le journal. Le serveur d'essai de Node refuse un mot de passe (`501`).

## Tester sur le téléphone

1. Lance le serveur sur le PC ; il affiche une adresse `http://192.168.x.x:8080` (ou `10.x.x.x`).
2. Sur le téléphone, connecté au même Wi-Fi, ouvre cette adresse dans Chrome.
3. **WebGPU exige une page « sécurisée »** : en `http://` sur une adresse locale, Chrome ne l'offre pas, et le moteur tourne en WebGL 2. C'est déjà une mesure utile. Pour mesurer WebGPU, au choix :
   - sur le téléphone, ouvre `chrome://flags/#unsafely-treat-insecure-origin-as-secure`, ajoute l'adresse du PC (par exemple `http://192.168.1.20:8080`), active, relance Chrome ;
   - ou branche le téléphone en USB avec le débogage activé, et dans Chrome sur le PC, `chrome://inspect` → « Port forwarding » : `8080` → `localhost:8080`. Sur le téléphone, `http://localhost:8080` est alors sécurisé.
4. Laisse tourner 15 minutes en zoomant et dézoomant, puis appuie sur « Copier le rapport » et colle le résultat dans une discussion ou dans le dépôt.

Le rapport contient : le moteur de rendu utilisé, les images par seconde, la pire image en millisecondes, le temps jusqu'à la première image, le poids du moteur transféré et réel, la mémoire JavaScript (Chrome), la profondeur atteinte, et la batterie au départ et à l'arrivée.

## Ce qui est mesuré sur le PC

| Mesure | Résultat | Cible du sprint |
|---|---|---|
| Tests du cœur (`cargo test`, Rust natif) | 66 sur 66 (17 au premier sprint, 18 avec le toucher, 19 avec les corrections de la revue Codex, 23 avec la vérification des blocs de texte, 28 avec les styles, 29 avec l'exemple de la boutique comparée, 40 avec la vue à plat et les règles, 42 avec la vue personnage, 49 avec la mosaïque, 52 avec sa profondeur, 56 avec les réglages de vue écrits dans le fichier, 57 avec les exemples du guide, 58 avec les points plantés dans un pixel, 59 avec les sites emboîtés, 60 avec la limite du nombre de niveaux, 62 avec le carrefour, 64 avec les liens et les passages entre fichiers, 66 avec les corrections de la seconde revue Codex) ; dix-sept cas de la suite de conformité y sont lus directement | |
| Poids du moteur WebAssembly, brut | 1 942 815 octets (1 943 Ko, 1 Ko = 1 000 octets, comme dans la suite de conformité) | |
| Poids transféré (Brotli, qualité 11, mesuré localement) | **502 435 octets (502 Ko)**, plus 14 373 octets de JavaScript | moins de 2 Mo |
| Commit de cette mesure | `8348169`, PC Windows, Rust 1.99 ; le flux GitHub affiche le poids brut à chaque changement | |
| Fichier de la page HTML | 1 Ko, le même pour tous les mondes | |
| Fichier `.holo` du monde | 8 lignes | |
| Repli WebGPU → WebGL 2 | Vérifié : sans carte graphique, le moteur bascule tout seul | |
| Parcours complet en captures d'écran | point entier → morcellement → plongée avec aperçu du monde intérieur → entrée (« Origine › 7 ») | |

Les images par seconde et la mémoire mesurées sur le PC sans carte graphique (rendu logiciel) n'ont aucun sens et ne sont pas reportées. **Les mesures qui comptent sont celles du téléphone : les voici.**

## Ce qui est mesuré sur le téléphone

Samsung Galaxy Z Flip 5 (SM-F731N), Chrome 153, le 2026-10-04, commit `d89c1e6`. Le téléphone est relié au PC par câble ; il ouvre `http://localhost:8080`, ce que Chrome tient pour une page sûre, donc WebGPU est offert. Écran vu par Chrome : 360 × 777, densité 3 ; zone de dessin : 720 × 1698 (la densité est plafonnée à 2).

| Mesure | Résultat |
|---|---|
| Mode graphique | WebGPU |
| Big Bang au repos | 59,7 images par seconde ; image la plus lente : 16,8 ms |
| Big Bang, zoom continu pendant 6 s, à travers 7 mondes emboîtés | 59,8 images par seconde ; image la plus lente : 16,9 ms |
| Première image, premier chargement | 3 521 ms |
| Première image, moteur déjà en cache | 336 ms |
| Boutique, page normale | prête en 122 ms ; le moteur ne dessine rien (0 image), aucune zone de dessin |
| Boutique, entrée en vue points | 264 ms ; 1 118 880 points au repos (720 × 1554) |
| Boutique, vue points, zoom continu pendant 6 s jusqu'à 4 morcellements | 59,7 images par seconde ; image la plus lente : 50,1 ms ; jamais plus de 6 344 points à l'écran |
| Tas JavaScript | 10 Mo |
| Mémoire du processus de l'onglet, vue points ouverte (`dumpsys meminfo`) | 88 Mo en part propre (PSS), 179 Mo résidents (RSS) |

Samsung Galaxy Z Flip 3 (SM-F711N, Snapdragon 888, 8 Go, Android 15), Chrome 153, le 2026-10-04, même méthode, sur la branche `langage/rotation-et-reglages`. Un téléphone de 2021, deux ans plus ancien. Écran vu par Chrome : 360 × 744, densité 3.

| Mesure | Résultat |
|---|---|
| Mode graphique | WebGPU |
| Big Bang au repos | 60,1 images par seconde ; image la plus lente : 16,8 ms |
| Big Bang, zoom continu pendant 6 s, à travers 6 mondes emboîtés | 60,3 images par seconde ; image la plus lente : 16,8 ms |
| Première image, moteur déjà en cache | 168 ms (753 ms à la première ouverture de la séance) |
| Boutique, entrée en vue points | 221 ms ; 1 071 360 points au repos (720 × 1488) |
| Boutique, vue points, zoom continu pendant 6 s jusqu'à 4 morcellements | 60,2 images par seconde ; image la plus lente : 33,3 ms ; jamais plus de 5 980 points à l'écran |
| Tas JavaScript | 17 Mo |
| Mémoire du processus de l'onglet, vue points ouverte (`dumpsys meminfo`) | 99 Mo en part propre (PSS), 241 Mo résidents (RSS) |

Le même Flip 3, le même jour, en **mode de secours WebGL 2** (adresse en `?webgl`), commit `64a157a` :

| Mesure | Résultat |
|---|---|
| Mode graphique | WebGL 2 |
| Big Bang, zoom continu pendant 6 s, à travers 6 mondes emboîtés | 60,2 images par seconde ; image la plus lente : 16,8 ms |
| Première image, premier chargement de cette version | 3 398 ms |
| Boutique, entrée en vue points | 318 ms ; 1 071 360 points au repos |
| Boutique, vue points, zoom continu pendant 6 s jusqu'à 4 morcellements | 59,8 images par seconde ; image la plus lente : 33,3 ms ; jamais plus de 5 980 points à l'écran |
| Tas JavaScript | 10 Mo |
| Mémoire du processus de l'onglet (`dumpsys meminfo`) | 86 Mo en part propre (PSS), 217 Mo résidents (RSS) |

Sur ce téléphone, le mode de secours est aussi fluide que WebGPU. Cela dit que le chemin WebGL 2 marche et n'est pas plus lent ; cela ne dit rien d'une carte graphique modeste.

Ce téléphone ne fait pas moins bien que le Flip 5. Ce n'est toujours pas un téléphone modeste : c'était un haut de gamme en 2021.

### La chaise en 3D, sur le Flip 5

Samsung Galaxy Z Flip 5 (SM-F731N), Android 17, Chrome 159, le 2026-12-27, commit `1264c6c`, par le câble. Page `/mondes/big-bang.holo?solid=chair&measures=1`, un doigt simulé qui fait tourner la chaise pendant 8 secondes ; seules les images **dessinées par le moteur** sont comptées.

| Page | Images par seconde | La plus lente | Palier, triangles | Densité, images | Mémoire comptée par le moteur | Première image, moteur en cache |
|---|---|---|---|---|---|---|
| WebGPU | 59,7 | 21,5 ms | `normal`, 5 933 | 1,5 ; 1 024 | 23 Mo | 231 ms (2 022 ms au tout premier chargement) |
| WebGL 2 (`&webgl`) | 59,7 | 29 ms | `light`, 1 482 | 1 ; 512 | 15 Mo | 137 ms |
| WebGPU, `&tier=high` | 59,7 | 24,4 ms | `high`, 5 933 (11 866 de près) | 2 ; 1 024 | 30 Mo | 237 ms |
| Leçon 145, `Model` dans une page | 59,7 | 18,7 ms | `normal`, 5 933 | 1,5 ; 1 024 | 18 Mo | 293 ms |

- **La qualité monte toute seule** : un cran après 19,8 puis 20,5 secondes de mouvement (deux essais), comme prévu (`CALM`). Les arrêts ne comptent pas : une chaise qu'on touche par à-coups met plus longtemps.
- Le processus de l'onglet : environ 110 Mo (budget : 220). La batterie est restée entre 38,4 et 38,9 °C pendant toute la séance, sur le câble, donc en charge.
- **Quinze minutes de suite, débranché**, la chaise tournant sans arrêt (`outils/mesures/duree-chaise.js`) : 59,7 images par seconde chaque minute, **aucune image en retard** (la plus lente : 17,1 ms), au palier `high` du début à la fin (11 866 triangles, densité 2, 30 Mo). Batterie de 64 à 60 %, soit environ 16 % par heure, écran allumé compris. Chaleur de la batterie : entre 38,5 et 39,3 °C, sans monter.
- **De tout près**, le même jour, commit `9d75439` : bords lisses (quatre mesures par pixel), images fines et bois en points. Leçon 145 ouverte en grand, WebGPU, palier `normal`, densité 1,5, sept secondes de mouvement à chaque fois :

  | | Images par seconde | La plus lente | Triangles, images | Mémoire comptée |
  |---|---|---|---|---|
  | La chaise entière | 59,7 | 25,2 ms | 5 933 ; 1 024 | 40 Mo |
  | À 5 cm du bois | 59,7 | 20,8 ms | 5 933 ; 2 048 | 61 Mo |
  | À 1,8 mm, des points de 0,04 mm | 59,7 | 25,3 ms | 11 866 ; 2 048 | 61 Mo |
  | À 0,8 mm, des points de 0,02 mm | 59,7 | 19,1 ms | 11 866 ; 2 048 | 61 Mo |
  | Pincer dans le vide, trois fois, de loin jusqu'au bois | 59,5 à 59,7 | 30,1 ms | | |

  Batterie de 38,2 à 38,6 °C, sur le câble. Pas refait avec ces ajouts : WebGL 2.
- **Quinze minutes débranché, avec ces ajouts** (même script) : chaque minute, la chaise entière 26 secondes, puis tout contre le bois 30 secondes, là où il devient des points de 0,02 mm. 59,7 images par seconde chaque minute ; **trois images en retard en tout**, la plus lente en 50,3 ms ; palier `high` d'un bout à l'autre (densité 2, images de 2 048 points, 84 Mo comptés). Batterie de 100 à 98 %, un chiffre flatteur : une batterie pleine reste affichée à 100 % plusieurs minutes. Chaleur de la batterie : de 39,6 à 41,0 °C, sans monter dans les quatre dernières minutes ; ce matin, sans les ajouts, 38,5 à 39,3 °C.
- **Traverser la matière** (leçon 146, `ADR-124`), par le câble : le voyage d'un trait, le retour, puis six secondes à tourner dans le bois. WebGPU, deux fois : 59,5 à 59,7 images par seconde, la plus lente en 34 ms, 61 Mo ; le garde est monté de la marche 3 à la 2, soit de 85 000 à 110 000 points par image. WebGL 2, palier `light` : 58,8 à 59,7, la plus lente en 30 ms, 22 à 25 Mo, 17 600 points. Chaleur de la batterie : 41 °C avant comme après.
- **Une pièce meublée, et y marcher** (leçons 147 et 148, `ADR-126` et `ADR-127`), le 2026-12-28, par le câble, six secondes chaque fois :

  | Situation | Images dessinées par seconde | La plus lente | Triangles | Mémoire comptée |
  |---|---|---|---|---|
  | Tourner la pièce, WebGPU / WebGL 2 | 59,6 / 59,5 | 17,8 / 16,9 ms | 28 236 / 24 389 | 77 / 34 Mo |
  | Marcher en se voyant de dos | 59,4 / 59,5 | 16,9 / 16,9 ms | 37 719 / 21 365 | 94 / 41 Mo |
  | Marcher par ses yeux | 59,5 en WebGPU | 16,9 ms | 33 954 | 94 Mo |
  | En petite plante | 59,5 en WebGPU | 16,9 ms | 53 642 | 94 Mo |

  La pièce est là 1,2 à 1,5 seconde après l'ouverture de la page. Au repos, plus rien ne se dessine. En WebGL 2, les vues par ses yeux et en petite plante n'ont pas été mesurées : les doigts simulés ne passaient plus.
- Pas mesuré : le Flip 3 ; un téléphone modeste ; un iPhone. Ce téléphone n'a jamais ralenti : **la descente de qualité reste à voir sur un vrai appareil**.

Ce que ces mesures ne disent pas : la consommation de batterie, l'échauffement dans la durée, le comportement sans WebGPU (WebGL 2), et celui d'un téléphone plus modeste. Une seule série a été faite.

Pour mesurer le mode de secours (WebGL 2) sur un appareil qui a WebGPU, ajouter `?webgl` à l'adresse.

Pour refaire les mesures : `adb reverse tcp:8080 tcp:8080`, `adb forward tcp:9222 localabstract:chrome_devtools_remote`, ouvrir la page dans Chrome sur le téléphone (écran allumé et déverrouillé), puis `node outils/measure-phone.mjs big-bang.holo @outils/mesures/big-bang.js` ou `node outils/measure-phone.mjs boutique.holo @outils/mesures/vue-points.js`.

Pour la chaise : `node outils/measure-phone.mjs solid=chair @outils/mesures/duree-chaise.js`, puis débrancher (l'écran dit quoi faire) ; en rebranchant, `node outils/measure-phone.mjs solid=chair "JSON.stringify(window.__duree, null, 1)"`. La chaleur, elle, se lit après coup dans `adb shell dumpsys battery`.

Pour la batterie et la chaleur dans la durée : sur le Big Bang, `node outils/measure-phone.mjs big-bang.holo @outils/mesures/duree.js`, puis débrancher le câble pendant 15 minutes. L'écran reste allumé, et la page zoome et dézoome toute seule. En rebranchant, on lit les chiffres minute par minute avec `node outils/measure-phone.mjs big-bang.holo "JSON.stringify(window.__duree, null, 1)"`. Tant que le câble est branché, le téléphone se recharge : la batterie ne se mesure que débranché.

## Captures (Chrome sans fenêtre, rendu WebGL 2 logiciel)

| Zoom 0 | Zoom 0,8 | Zoom 3,4 | Zoom 4,6 |
|---|---|---|---|
| ![le point entier](captures/1-point-entier.png) | ![morcellement](captures/2-morcellement.png) | ![plongée, monde intérieur visible](captures/3-plongee-apercu-du-monde-interieur.png) | ![entré, profondeur 2](captures/4-entre-profondeur-2.png) |

## Critères d'abandon du sprint

Repris de la proposition de Gemini, à vérifier sur le téléphone :

| Mesure | Cible | Abandon si |
|---|---|---|
| Fluidité | 60 images par seconde | saccades de plus de 50 ms à l'entrée dans un point |
| Mémoire de l'onglet | moins de 300 Mo, stable avec la profondeur | elle croît avec la profondeur |
| Première image | moins de 1 seconde | |
| Batterie | | plus de 20 % perdus en 15 minutes |

## Limites et choix à discuter

- **La vue en profondeur ne lit que `Point`.** Il sait déjà lire toute la grammaire brouillon (blocs, listes, textes Markdown, unités, imports) et refuse le code libre dans un bloc, mais seul `Point` reçoit un sens. Les autres blocs (`Page`, `Text`, `P`, `H1`, `Button`…) sont vérifiés (ils existent, les titres ne sautent pas de niveau, `ADR-020`), ainsi que les styles écrits comme en CSS (`ADR-017`), mais rien de cela n'est encore affiché ; la vue à plat viendra ensuite.
- **Les positions des points dépendent de sinus et cosinus.** Les entiers (graines, nombres de points, couleurs) sont identiques partout ; les positions pourraient différer d'un milliardième entre un PC et un téléphone. Ce sera invisible, mais ce n'est pas strictement « même fichier, même résultat » : à régler si l'on veut des mondes partagés au bit près.
- **La transition d'entrée est un fondu**, pas une continuité parfaite : le monde intérieur aperçu avant d'entrer et le monde affiché après ne coïncident pas exactement.
- **Aucune loi ni phénomène** : ce sprint ne porte que sur la navigation et le poids.
- **Densité de pixels plafonnée à 2** pour ménager la chauffe du téléphone.
- `wgpu` est fixé à la version 24 ; une montée de version demandera quelques retouches.
- **Lexique** : un entier écrit sans point ni unité est gardé exact (jusqu'à 18 446 744 073 709 551 615) ; une unité se colle au nombre (`500Ko`, pas `500 Ko`) ; un `import` est refusé par ce sprint tant qu'il n'est pas appliqué, plutôt qu'ignoré en silence. Ces trois points viennent de la revue Codex du 2026-10-03.
- La mémoire mesurée par la page (`usedJSHeapSize`) n'est que le tas JavaScript, pas la mémoire totale de l'onglet : seule une mesure dans les outils de Chrome sur le téléphone donnera le vrai chiffre.

## Fichiers

| Fichier | Rôle |
|---|---|
| `src/holo.rs` | Lecture d'un fichier `.holo` : mots, blocs, erreurs avec ligne et colonne |
| `src/seed.rs` | Graines et nombres pseudo-aléatoires reproductibles, en arithmétique entière |
| `src/universe.rs` | Du bloc `Point` au monde ; les enfants et leurs graines |
| `src/navigation.rs` | Morcellement, zoom, entrée, sortie ; produit la liste des disques à dessiner |
| `src/renderer.rs`, `src/renderer.wgsl` | Dessin avec `wgpu` : un disque lumineux par instance, mélange additif |
| `src/web.rs` | Zone de dessin, doigts, molette, boucle d'affichage, mesures dans `window.__holo` |
| `web/index.html` | La seule page HTML, générée une fois pour tous les mondes |
| `web/measures.js` | L'affichage des mesures et le bouton « Copier le rapport » |
| `outils/server.mjs` | Serveur local avec compression Brotli ; envoie la page déjà fabriquée si `holo` est construit |
| `src/server.rs`, `src/gestures.rs` | `holo serve` : le serveur en Rust, sa base SQLite, les gestes et les formulaires sans JavaScript (ADR-074, ADR-075) |
| `src/remote.rs` | Les données d'un autre site, pour `holo serve` (ADR-116) : les sites permis et leurs clés, le refus du réseau privé, le client HTTPS (`ureq` avec `rustls`), ce qui est gardé |
| `src/bin/holo.rs` | Le moteur en ligne de commande, pour le PC ou un serveur : `cargo build --release --bin holo`, puis `holo check fichier.holo` (vérifier) et `holo html fichier.holo` (écrire le HTML de la page, avec les données de `Data(from:)` si le fichier est rangé à côté, `ADR-064`) |
| `src/password.rs` | Le champ mot de passe (ADR-114) : sans valeur, la page ne le lit jamais ; ses refus, ses longueurs, ses messages, le champ et son bouton « Montrer » ; `holo serve` (`server.rs`) n'en garde que l'empreinte, ou vérifie celui du compte (`accounts::confirm`) |
| `src/sketch.rs`, `web/sketch.js` | La zone de dessin du visiteur (ADR-115) : la page recueille les points, le moteur lisse, simplifie, borne et relit les traits, et fabrique l'image enregistrée |
| `src/solid.rs`, `src/solid.wgsl` | Les objets pleins (ADR-049) : les conventions (mètres, axes de glTF, couleurs linéaires), la caméra et la matière qu'elle ne traverse que si l'auteur l'a permis (`Surface`, `Sides`, ADR-124), le cube et la boule d'essai (`?solid=both`) ; leur étape de dessin, avec la profondeur et les bords lisses, est dans `renderer.rs` ; de tout près, la matière en points (`grain`), et du dedans (`vs_bead`, `fs_inside`), est dans `solid.wgsl` |
| `src/scene.rs`, `src/scene.wgsl`, `src/light.wgsl`, `src/renderer/stage.rs`, `web/room.js` | Une scène : une pièce, plusieurs objets chacun à sa place, et leur lumière, calculée une fois (l'ombre du soleil dans une image ; la part du ciel que voit chaque sommet, dans une table, en 96 directions ; ce que le sol et les murs renvoient, d'après leurs couleurs) ; où un meuble se pose : contre un mur, sur un autre ; `/mondes/big-bang.holo?solid=room` montre la pièce de la leçon 147 en plein écran |
| `src/room.rs` | `Room` (ADR-126) : ses refus, la photo de chaque meuble dans la page, et ce que `web/room.js` doit bâtir |
| `src/visitor.rs`, `web/visitor.js` | `Visitor` (ADR-127) : le sol en cases, à quelle distance est l'obstacle le plus proche, le plus court chemin, les pas et la caméra qui suit (en Rust) ; les deux ronds « Marcher » et « Regarder », les boutons, la liste « Aller vers » et les gestes (en JavaScript) |
| `tests/shaders.rs` | Tous les dessins (`.wgsl`) relus et traduits pour WebGL 2, en une seconde |
| `src/holo3d.rs` | Le fichier `.holo3d` version 1 (ADR-049) : le rangement octet par octet, l'écriture, et la lecture qui vérifie toutes les tailles avant d'allouer ; `/mondes/big-bang.holo?solid=chair` montre la chaise (`&level=3` : un niveau plus simple) |
| `src/detail.rs`, `src/far.wgsl` | Ce qu'un objet montre selon sa distance (niveaux de détail, points au loin) et selon l'appareil (le garde des paliers) ; `&tier=high`, `normal` ou `light` fixe le palier, `&measures=1` le montre |
| `src/model.rs`, `web/model.js` | `Model` (ADR-123) : ses refus et sa photo dans la page, puis l'objet à sa place : quand le télécharger, quel fichier, ses images, les changements de palier, les gestes, l'objet en grand (`enlarge`), quatre moteurs au plus |
| `src/photo.rs` | La photo d'un modèle, prise par `holo prepare` avec la caméra, le soleil et le ciel du moteur, sans carte graphique |
| `src/sky.rs` | Le ciel qui éclaire les objets pleins : une image calculée, une couche par rugosité ; `/mondes/big-bang.holo?solid=materials` montre dix matières |
| `web/basis/` | Les images d'un objet dans la page : `images.js` et `worker.js` (les nôtres), et le décodeur de [Basis Universal](https://github.com/BinomialLLC/basis_universal) tel quel (`basis_transcoder.js` et `.wasm`, Binomial, Apache 2.0, copiés du paquet npm `three` 0.188.0) ; `?solid=chair&images=none` pour s'en passer |
| `src/prepare.rs` | `holo prepare modele.gltf [sortie.holo3d] --rights "Auteur, source, licence"`, sur le PC seulement : lit un glTF 2.0 (`.gltf` ou `.glb`), le vérifie, le simplifie en plusieurs niveaux (meshoptimizer) et écrit un `.holo3d`, le même en léger (`.light.holo3d`), le même en plus net si le modèle a des images d'au moins 2 048 points (`.fine.holo3d`), et sa photo (`.jpg`). La forme, les matières et leurs images (JPEG, PNG ; `--pixels 512` pour les réduire, `--triangles 2000` pour ne garder que les niveaux simples), compressées en KTX2 par `src/compress.rs` ; pas de squelette, d'animation ni de modèle compressé |
| `mondes/chaise.holo3d` | La chaise d'essai : « Rockingchair 01 », Jorge Camacho, [Poly Haven](https://polyhaven.com/a/Rockingchair_01), CC0 ; `chaise.light.holo3d`, la même pour un appareil modeste ; `chaise.fine.holo3d`, la même avec des images de 2 048 points, téléchargée seulement de près |
| `src/push.rs` | Prévenir quand la page est fermée (ADR-119) : les clés du site (VAPID), le chiffrement de bout en bout (RFC 8291), les abonnements bornés, l'envoi par le chemin sûr de `remote.rs` |
| `src/embed.rs` | Une page dans la page (ADR-117) : la liste des sites permis, la lecture stricte de l'adresse, la façade ; la page légère (`web/page.html`) pose la page intégrée, enfermée, au toucher |
| `src/copies.rs` | Les modules venus d'ailleurs (ADR-118), sur le PC : `holo check` vérifie la copie (empreinte, poids, ce qu'elle demande à la boîte) ; `holo serve` télécharge une fois celle qui manque (`remote::download`), la vérifie et la range à côté de la page. La boîte elle-même (`modules::check_wasm`) lit chaque fichier avant qu'il tourne, aussi dans la page |
| `outils/build.ps1` | Construction complète |
