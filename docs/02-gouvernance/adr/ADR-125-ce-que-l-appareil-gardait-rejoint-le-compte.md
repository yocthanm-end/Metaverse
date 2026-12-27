# ADR-125 — Ce que l'appareil gardait rejoint le compte

- Statut : ACCEPTÉ (choisi par Yocthan le 2026-12-27 : « Le panier le suit »)
- Date : 2026-12-27
- Responsable : Yocthan Mabeka
- Discussions sources : la conversation du 2026-12-27 ; l'écart relevé au journal du 2026-12-26
- Décisions liées : `ADR-027` (`keep`), `ADR-081` (les comptes, dont ce texte précise la règle 5), `ADR-079` (les valeurs partagées), `ADR-090` (`keep` rangé par adresse)
- Projets affectés : HoloEngine, le serveur

## Contexte

- `keep: [cart]` garde le panier dans le navigateur du visiteur. Connecté, c'est son compte qui le garde, sur le serveur (`ADR-081`).
- Entre les deux, il y avait un trou : un visiteur remplissait son panier, créait un compte, et trouvait un panier vide. Seul ce qu'il avait fait **sans** JavaScript le suivait.
- Yocthan, à qui l'on a proposé trois façons (le panier suit tout seul ; la page pose la question ; rien ne change), a choisi la première.

## Décision

1. **Rien à écrire.** Une page qui a `keep:` et des visiteurs avec un compte fait déjà ce qu'il faut.
2. **Au premier affichage d'une page comme membre**, l'appareil présente au serveur ce qu'il gardait, pour chaque page du site. Le compte le prend **s'il n'a encore rien pour cette page** : c'est la règle d'`ADR-081`, la même avec et sans JavaScript, à la création du compte comme à la connexion. Un toucher parti sans moteur, que le cookie vient d'apporter, ne compte pas : le compte reçoit ce que la page montrait.
3. **Pris, l'appareil l'oublie.** Après la déconnexion, il repart d'une visite neuve : le suivant, sur un appareil partagé, ne voit pas le panier d'un autre.
4. **Pas pris, rien n'est perdu.** Si le compte avait déjà son panier, c'est le sien qui compte ; celui de l'appareil y reste, pour un visiteur sans compte. Il n'est pas présenté de nouveau tant que personne n'y touche.
5. **Le serveur relit avec méfiance** ce qui vient du navigateur : les seules valeurs que `keep` nomme, chacune de sa sorte, et un champ garde son `max`. Le reste part du départ de la page.
6. **Une page qui partage des valeurs ne prend rien** (`shared:`, `ADR-079`). Là, seuls des gestes disent qui a réservé : une réservation inventée dans le navigateur rendrait une place que personne n'avait prise.

## Ce qui change dans `ADR-081`

La règle 5 disait : « le serveur ne reçoit jamais de valeurs, seulement des gestes ». Il y a maintenant une exception, une seule fois par page et par compte, sur les seules pages où ces valeurs n'engagent que le visiteur lui-même. Tous les touchers d'un membre restent rejoués par l'arbitre du serveur.

**Pour le paiement (`ADR-120`)** : un panier gardé peut avoir été changé à la main dans le navigateur, avant ou après cette décision. Le montant à payer se calcule donc toujours sur le serveur, d'après les prix de la page, jamais d'après une valeur gardée.

## Autres façons, comparées

| Façon | Pourquoi pas |
|---|---|
| Demander au visiteur (« garder ce panier dans ton compte ? ») | une étape de plus pour ce que presque tout le monde veut ; écarté par Yocthan |
| Additionner les deux paniers | juste pour un nombre d'articles, faux pour un prénom, une note, une liste ou un réglage ; le moteur ne sait pas ce que veut dire une valeur |
| Le plus récent des deux gagne | un panier rempli en trois secondes sur l'ordinateur d'un ami effacerait celui du compte |
| Rejouer sur le serveur tous les gestes faits avant | il faudrait garder chaque geste de chaque visiteur dans son navigateur, sans fin, et rejouer des gestes déjà partagés |
| Envoyer au serveur les gestes de tous les visiteurs, même sans compte | le serveur saurait tout de gens qui n'ont rien demandé |

## Le défaut du web évité

Avec `localStorage`, cette fusion est à la charge de chaque site : il faut l'écrire, et penser au panier du voisin sur un ordinateur partagé, aux valeurs falsifiées, à la panne au milieu. Ici, l'auteur n'écrit rien.

## Limites

- Sur un appareil partagé où personne n'a de compte, la première personne qui se connecte emporte ce que l'appareil gardait. C'est la règle d'`ADR-081` ; demander à chaque fois a été écarté.
- Une page à valeurs partagées avec `keep:` garde le trou d'avant : ce que l'appareil gardait y reste.
- Une page que l'on ouvre en zoomant dans un point d'une autre page part de son départ, pas du compte. C'était déjà le cas.

## Preuves

| Règle | Essai |
|---|---|
| Pris une fois, retrouvé ailleurs ; les valeurs inventées, hors bornes ou partagées ; un autre site, un visiteur sans compte | `accounts::tests::what_the_device_kept_joins_the_account` |
| Le parcours entier : deux pages, le compte créé, un autre appareil, la déconnexion, un compte qui a déjà son panier | dans Chrome : « le panier rempli avant d'avoir un compte le rejoint » |
| Des touchers partis sans moteur, d'autres avec : le compte reçoit les deux | dans Chrome : « holo serve : ce que keep a gardé revient au rechargement » |
