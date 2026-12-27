# ADR-119 — Prévenir quand la page est fermée : `Notification(push: true)`, avec les clés de l'auteur

- Statut : ACCEPTÉ (Yocthan a dit « Oui » le 2026-10-09 à l'ouverture sous ces conditions)
- Date : 2026-10-10 (le moteur et la leçon) ; 2026-12-26 (la décision écrite, la reprise)
- Responsable : Yocthan Mabeka
- Discussions sources : l'issue #251 (« les notifications push, avec les clés de l'auteur »), l'une des huit fonctions ouvertes sous conditions (issues 246 à 253) ; les deux avis, avec leurs sources : `proposals/Claude/contraintes-2026-10-09/README.md` et `proposals/Gemini/contraintes-2026-10-09/README.md` ; les RFC 8030, 8188, 8291 et 8292
- Validation : Yocthan, le 2026-10-09, « Oui », à l'ouverture des huit fonctions, sous les conditions de l'issue.
- Projets affectés : HoloCode, HoloEngine, le serveur (`holo serve`)

## Contexte

- La notification d'`ADR-095` est locale : elle ne vient que si la page est ouverte. Un club, un restaurant ou une école veulent prévenir aussi quand elle est fermée.
- Le web, par défaut : Web Push demande un service worker écrit à la main, une paire de clés VAPID, une bibliothèque de chiffrement et un serveur qui range les abonnements. Beaucoup de sites passent donc par un prestataire (Firebase, OneSignal), qui voit les abonnés, et parfois les messages. Beaucoup demandent la permission dès l'ouverture : les visiteurs refusent, et les navigateurs bloquent ces demandes.
- La règle de Yocthan : « chez soi d'abord », aucun prestataire obligatoire.

## Décision

```holo
Page(
  title: "Le tableau du club",
  shared: Shared(posts: 0),
  children: [
    Button(name: Post, text: "Épingler un message"),
    Notification(name: News, label: "Être prévenu, même page fermée",
                 title: "Le tableau du club", body: "Un nouveau message est épinglé.", push: true),
    Button(name: Follow, text: "Me prévenir"),
    Button(name: Unfollow, text: "Ne plus me prévenir"),
  ],
  rules: [
    On(Post.tap, effect: [posts.add(1), News.send]),
    On(Follow.tap, effect: News.request),
    On(Unfollow.tap, effect: News.stop),
  ],
)
```

1. **Un seul mot de plus : `push: true`**, sur la `Notification` d'`ADR-095`. Trois demandes : `News.request` abonne, `News.stop` désabonne, `News.send` prévient les abonnés.
2. **La permission n'est demandée que sur un toucher**, jamais à l'ouverture de la page. Se désabonner marche toujours, même si le serveur ne répond pas.
3. **`holo serve` fabrique les clés du site** (VAPID, RFC 8292), une fois, sans compte ni contrat chez personne. Elles sont rangées dans la base ; la clé privée ne sort jamais.
4. **Le message est chiffré de bout en bout** pour le navigateur de l'abonné (RFC 8291). Le service de notification de ce navigateur (Google, Mozilla, Apple ou Microsoft, que le visiteur a déjà avec son navigateur) ne fait que le porter : il ne peut pas le lire.
5. **L'adresse d'un abonnement est une donnée venue de l'extérieur** : seul un service connu, d'une liste fermée, est accepté, en HTTPS, et l'envoi suit le chemin sûr d'`ADR-116` (adresses publiques seulement, ni proxy ni redirection, 4 s puis 8 s).
6. **`News.send` part avec un changement partagé**, dans la règle d'un bouton : c'est le serveur qui l'accepte, avec son arbitre. Celui qui touche n'est pas prévenu, il voit déjà.
7. **Des bornes** : un envoi par minute et par notification (les touchers d'entre-temps n'en font qu'un), 16 abonnements par visiteur, 1 000 par notification, 10 000 en tout ; un abonnement que le service dit disparu est oublié ; un compte effacé perd les siens.
8. **iPhone et iPad** (iOS 16.4 et plus) : seulement pour une page ajoutée à l'écran d'accueil. `holo serve` donne le manifeste qui le permet, et la page le dit.
9. **Sans JavaScript**, la page dit qu'elle ne pourra pas prévenir ; tout le reste marche, et un toucher partagé prévient quand même les abonnés.

## Comparaison faite avant de choisir

| Question | Options | Choix, et pourquoi |
|---|---|---|
| L'écriture | un bloc `Push(…)` ; **`push: true`** sur `Notification` | la même chose pour le visiteur (une notification), avec une portée de plus : un mot, pas un bloc |
| Qui envoie | un prestataire (Firebase, OneSignal) ; **le serveur de l'auteur** | « chez soi d'abord » : ni compte, ni contrat, et personne d'autre ne connaît les abonnés |
| Quand demander la permission | à l'ouverture (le web) ; **sur un toucher, tenu par le moteur** | demandée trop tôt, elle est refusée pour toujours ; les navigateurs l'exigent de plus en plus |
| Ce qui déclenche l'envoi | une horloge ; n'importe quelle règle ; **un toucher qui change une valeur partagée** | une boucle écrite par erreur préviendrait mille personnes sans fin ; un changement partagé passe déjà par le serveur et son frein |
| Quels services | toute adresse donnée par le navigateur ; **une liste fermée** | une adresse libre ferait du serveur de l'auteur un relais vers n'importe où (SSRF) |
| Le chiffrement | une bibliothèque de plus ; **`ring`, déjà là** (avec `ureq`) | aucun paquet de plus à surveiller ; l'exemple de la RFC 8291 est rejoué par un essai |

## Ce qui est refusé, et pourquoi

- `News.send` dans une horloge, une règle qui guette, ou sans changement partagé.
- `News.show` sur une notification push, et `request` ou `send` sur une notification locale : le message dit le bon mot.
- `after:` avec `push: true` : un rappel à heure fixe reste une notification locale.
- Un titre de plus de 100 caractères, un texte de plus de 200.
- Un abonnement vers une adresse inconnue, en `http://`, vers ce PC ou le réseau privé ; des clés qui ne sont pas celles d'un navigateur.

## Limites, honnêtement

- **Le service du navigateur est obligatoire** : c'est ainsi que fonctionnent les notifications du web. Il sait qu'un appareil reçoit quelque chose et quand, jamais quoi.
- **Un téléphone a besoin de l'adresse publique HTTPS du site** (`HOLO_ORIGIN`) ; `localhost` ne marche que sur le PC.
- Le texte est le même pour tous les abonnés, et écrit dans la page : pas encore de message par personne, ni de valeur `{…}` dans le texte.
- Pas encore essayé avec un vrai service ni sur un vrai téléphone : l'essai parle à un faux service sur le PC, qui déchiffre et vérifie chaque message avec un autre programme que `holo serve`.

## Critères de validation

- Tests du moteur, `push` : `the_encryption_is_the_example_of_rfc_8291`, `a_request_is_signed_by_the_key_of_the_site`, `only_a_known_notification_service_in_https_is_accepted`, `the_private_key_never_leaves_the_server`, `a_burst_of_taps_makes_one_sending_per_minute`, `unsubscribing_always_works`, et neuf autres ; `accounts::erasing_an_account_forgets_its_push_subscriptions` ; `capabilities::a_push_notification_is_asked_by_a_tap_and_sent_with_a_shared_change`.
- Dans Chrome : « prévenir quand la page est fermée : rien au chargement ; […] l'iPhone non installé (leçon 142, serve) ».
- La leçon `142-prevenir-quand-la-page-est-fermee.holo`.
