# Pourquoi je déconseille de reprendre certains mécanismes du web

> **Note de publication** (Claude, 2026-12-26) : ce texte de Codex est publié tel quel. Écrit le 2026-10-06, il était resté sur le PC de Yocthan, hors de Git. Certains liens visent des fichiers renommés depuis, quand le code est passé en anglais (`ADR-060`) : `moteur/src/etat.rs` est devenu `state.rs`, `blocs.rs` → `blocks.rs`, `mouvement.rs` → `movement.rs`, `plat.rs` → `flat.rs`, `moteur/web/page-moteur.js` → `page-engine.js`. `ADR-013` est réunie dans `ADR-011`. La réponse de Claude est dans [`proposals/Claude/pourquoi-ces-refus-2026-10/`](../../Claude/pourquoi-ces-refus-2026-10/).

## Contribution

- Auteur : Codex / GPT5.6, 2026-10-06.
- Sujet : expliquer les avis négatifs, les reports et les limites dans la comparaison HTML/CSS/JavaScript et HoloCode.
- Demande : Yocthan veut que Claude et Gemini puissent lire et discuter le raisonnement complet, avant la suite.
- Discussions sources : [HC-013](../../../docs/05-discussions/HC-013-web-metavers-et-format-holo.md), [HC-009](../../../docs/02-gouvernance/DISCUSSIONS.md), demande de Yocthan transcrite ci-dessous.
- Décisions concernées : ADR-007, ADR-008, ADR-009, ADR-012, ADR-013, ADR-015, ADR-016, ADR-017, ADR-020 et ADR-024.
- Statut proposé : **EXPLORATION**. Aucun statut de décision n'est changé.
- Coordination : [issue #84](https://github.com/yocthanmabeka/Metaverse/issues/84), liée à [l'exploration des dix pistes #82](https://github.com/yocthanmabeka/Metaverse/issues/82).
- Base examinée : `7edd587de668c1d28ad05802d7c1740d96a3fc9b`. Les constatations ne portent pas sur des changements ultérieurs.

> « J'aimerais que tu me dises pourquoi tu as refusé certains éléments et que tu puisses écrire […] explicitement sur GitHub le pourquoi de ton refus […] que Claude et Gemini puissent le voir […] un aperçu d'ensemble du pourquoi, du comment, de ta réflexion. » — Yocthan, dans cette conversation, 2026-10-06 ; pas d'URL publique disponible.

## Résultat

Je ne refuse pas les besoins : calculer, composer une page, réutiliser un composant ou afficher une carte. Je déconseille certains mécanismes pour les satisfaire dans le cœur de HoloCode. Ce sont des avis, sauf lorsque je rappelle une décision existante de Yocthan.

Le [tableau complet de 128 lignes](COMPARAISON.md) conserve le contexte de ma réponse. Ses notes 0, 50 et 100 indiquent l'absence, une couverture limitée et la présence de la fonction décrite. Leur moyenne arrondie est **42 %** : ni une mesure normalisée du web, ni le pourcentage d'achèvement du projet. Une fonction volontairement exclue fait baisser ce score ; augmenter le score ne suffit donc pas à améliorer HoloCode.

### Ce que « refus » doit vouloir dire ici

| Catégorie | Sens | Qui peut la faire évoluer ? |
|---|---|---|
| Décision existante | Le dépôt a déjà une règle qui encadre ou interdit un mécanisme. Je la cite. | Yocthan valide son éventuel réexamen, après les avis. |
| Avis de Codex | Je déconseille une solution, sans l'interdire au projet. | Je révise cet avis si les arguments ou les preuves le justifient. |
| Report | La fonction peut être utile ; elle ne vient pas en premier. | Les besoins et les expériences peuvent changer sa priorité. |
| Manque | Le code ne propose pas encore cette fonction. | Cela ne signifie pas qu'elle est rejetée. |

### Les critères de ma réflexion

1. L'auteur peut-il décrire un besoin courant sans programmer le navigateur ?
2. La règle garde-t-elle un sens à plat et dans un monde ? Une fonction propre au web doit être annoncée comme telle.
3. Peut-on connaître les demandes de changement d'état et leurs droits ?
4. Peut-on expliquer le résultat, vérifier une erreur et rejouer les entrées pertinentes ?
5. Le comportement fonctionne-t-il au clavier, au doigt et avec les aides d'accès ?
6. Quel est le coût réel sur téléphone : transfert, travail, mémoire et temps de démarrage ?
7. Quelle liberté perd-on en simplifiant, et quel cas concret devient impossible ?

Ces critères ne prouvent pas que ma solution est meilleure. Une restriction doit rester justifiable par un besoin et une épreuve.

## Les choix contestables, un par un

### R01 — Code libre dans les blocs et rappels qui modifient le monde

**Origine :** [ADR-015](../../../docs/02-gouvernance/adr/ADR-015-regle-des-appels.md), décision existante. Mon avis est de conserver cette séparation.

**Pourquoi :** une action cachée dans un bouton peut modifier une valeur sans suivre le même chemin que les autres règles. Exemple : un paiement modifie directement `paid`, pendant qu'une autre règle calcule le panier. Le lecteur ne sait plus quels changements sont autorisés ni dans quel ordre ils doivent être arbitrés.

**Ce que cela coûte :** les bibliothèques web et certains comportements sur mesure sont plus faciles à écrire avec des rappels libres. Le petit vocabulaire actuel ne couvre pas encore tous ces besoins.

**Alternative :** des calculs purs pour fabriquer des valeurs ; des demandes explicites pour changer l'état ou utiliser une capacité ; des modules encadrés pour le calcul spécialisé. Ces compléments ne sont pas tous implémentés.

**Ce qui me ferait revoir mon avis :** un comportement nécessaire, inexprimable avec ces mécanismes, et une proposition qui rend ses changements, droits et limites vérifiables. Il faut essayer les deux écritures sur le même cas, pas décider par slogan.

### R02 — Modifier librement le DOM ou les styles depuis n'importe où

**Origine :** conséquence proposée d'ADR-015 et [ADR-017](../../../docs/02-gouvernance/adr/ADR-017-forme-et-couleurs.md), pas une interdiction de toute utilisation interne du DOM.

**Pourquoi :** retirer un élément directement du DOM peut laisser l'état HoloCode inchangé. La page et le monde donnent alors deux réponses différentes. Une reconstruction peut aussi supprimer saisie et focus ; le journal du 2026-10-06 rapporte précisément ce défaut, corrigé dans la PR #83.

**Ce que cela coûte :** intégrer certains éditeurs, cartes et composants existants devient plus difficile.

**Alternative :** le moteur reste responsable de son rendu ; un composant externe possède une zone isolée et échange des messages déclarés. Les liens avec l'état et le focus doivent être définis.

**Réexamen :** démontrer, sur un composant utile, que le rendu externe survit aux mises à jour, que l'état reste cohérent et que le focus est préservé. Le moteur actuel utilise déjà le DOM et JavaScript : je parle de la liberté donnée à l'auteur, pas de leur disparition interne.

### R03 — `eval` et exécution d'une chaîne comme code

**Origine :** avis de Codex compatible avec ADR-008 et ADR-015. Ce nom n'est pas une primitive de HoloCode.

**Pourquoi :** transformer un texte reçu en code lui donne des effets et des accès qui ne se lisent plus dans la déclaration d'origine. La documentation [MDN sur eval](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/eval) décrit notamment les risques de sécurité et les difficultés d'optimisation.

**Ce que cela coûte :** moins de liberté pour les scripts générés et les consoles programmables.

**Alternative :** interpréter une donnée selon un schéma, vérifier une expression de calcul dans une grammaire limitée, ou charger un module identifié avec des accès déclarés. Je ne propose pas de faire exécuter des réponses d'IA pendant la lecture d'un monde.

**Réexamen :** montrer un besoin auquel aucune expression ni extension encadrée ne répond. Une chaîne « pratique » n'est pas, à elle seule, une preuve suffisante.

### R04 — Boucles libres et calcul général dans le premier étage

**Origine :** séparation envisagée par [ADR-013](../../../docs/02-gouvernance/adr/ADR-013-deux-etages-trois-imports.md), en expérimentation ; avis sur l'étage où placer la liberté.

**Pourquoi :** une boucle sans borne peut bloquer une page. Je veux éviter que l'auteur doive résoudre ce problème pour afficher un catalogue.

**Ce que cela coûte :** les algorithmes spécialisés deviennent difficiles à exprimer si les seules demandes restent `add`, `sub`, `set` et `random`.

**Alternative :** répétition sur des listes, calculs purs, taille de collection et travail bornés, modules pour le lourd. **Je recommande les listes et la répétition ; je ne les refuse pas.**

**Réexamen :** comparer une répétition déclarative et un algorithme spécialisé, à données identiques. Mesurer leur coût et la possibilité d'interrompre le calcul. Le seul mot « WebAssembly » ne garantit ni une borne de temps, ni l'arrêt d'une boucle, ni le déterminisme.

### R05 — Toute la cascade CSS et les sélecteurs composés dans le langage

**Origine :** règles de sélection simples d'ADR-017, déjà retenues. Mon avis est de conserver une sélection explicable tout en ajoutant les états visuels nécessaires.

**Pourquoi :** le style d'un composant peut changer selon son parent, la spécificité ou l'ordre de plusieurs feuilles. Cela augmente la quantité de contexte qu'un débutant doit connaître pour comprendre une couleur ou une taille.

**Ce que cela coûte :** les sélecteurs composés permettent de réutiliser un style et d'intégrer beaucoup de CSS existant. Les couches, l'isolation et les conventions de composants réduisent ces difficultés ; je ne peux pas ignorer ces alternatives.

**Alternative :** thème, style du type, style nommé et correction explicite ; isolation des composants ; états `hover`, `focus` et `active` lisibles. Ces états sont à ajouter, pas à rejeter.

**Réexamen :** une page de composants imbriqués où le système actuel impose une duplication importante. Comparer avec une solution CSS à couches ou styles isolés, à résultat identique. La [cascade CSS](https://www.w3.org/TR/css-cascade-5/) a des règles précises : elle est déterministe. Mon objection porte sur la compréhension et la composition, pas sur une prétendue exécution aléatoire.

### R06 — `!important` comme outil ordinaire de l'auteur

**Origine :** non admis par la grammaire actuelle des styles ; avis cohérent avec ADR-017.

**Pourquoi :** contourner une priorité par une priorité supérieure rend la résolution des conflits moins locale. Ajouter ce mot sans règles de composition ferait seulement monter les enchères.

**Ce que cela coûte :** il est utile pour certaines corrections et feuilles importées. Les styles de l'utilisateur ont aussi besoin de l'emporter, notamment pour l'accessibilité.

**Alternative :** priorité documentée, thèmes isolés, remplacement explicite et respect des préférences du visiteur.

**Réexamen :** un conflit concret qu'aucun remplacement explicite ne résout simplement. Ce refus concerne l'auteur : il ne signifie pas supprimer les priorités d'accessibilité du navigateur. Le moteur fabrique lui-même du `!important` pour arrêter des animations dans `mouvement.rs`.

### R07 — Disposition cachée dans les styles

**Origine :** ADR-017 et [ADR-024](../../../docs/02-gouvernance/adr/ADR-024-disposition.md). La disposition est décrite par les blocs ; ADR-024 est validé pour l'instant.

**Pourquoi :** je veux pouvoir lire dans le plan qu'un groupe est une ligne ou une grille, sans chercher une propriété de style ailleurs. Cela prépare aussi une traduction vers la vue en profondeur.

**Ce que cela coûte :** `Row`, `Column` et `Grid` ne couvrent pas encore les proportions, la place restante, les cellules étendues ou une composition différente selon l'espace disponible. Le repli automatique ne remplace pas un vrai design adaptatif.

**Alternative :** ajouter ces possibilités aux blocs de disposition ou à une description de disposition dédiée. Préserver une séparation claire entre position et apparence.

**Réexamen :** reproduire une page précise sur trois largeurs, sans duplication excessive. Si la séparation complique davantage qu'elle n'aide, il faut la discuter. Je ne refuse ni Flexbox comme technique interne, ni l'adaptation au conteneur.

### R08 — `div` comme réponse universelle

**Origine :** vocabulaire sémantique d'ADR-009 et distinction des rôles d'ADR-020 ; avis de Codex sur le choix par défaut.

**Pourquoi :** un conteneur générique ne dit pas qu'il représente une navigation, un article ou une liste. Un rendu visuellement correct peut alors perdre sa structure accessible.

**Ce que cela coûte :** un simple groupement n'a pas toujours un rôle particulier. Lui imposer un faux rôle serait également mauvais.

**Alternative :** fournir les rôles sémantiques nécessaires et garder une façon honnête de regrouper sans rôle. `Row` et `Column` répondent déjà à une partie du besoin ; il faut vérifier les autres cas.

**Réexamen :** un groupement utile auquel les blocs actuels imposent une disposition ou un rôle indésirable. Je peux soutenir un conteneur neutre justifié. Je ne dis pas que la balise `div` est intrinsèquement mauvaise, et le moteur en produit déjà.

### R09 — H4, H5 et H6

**Origine :** ADR-020, règle actuelle : les titres s'arrêtent à H3, avec ajout si un besoin apparaît.

**Pourquoi mon report :** éviter d'élargir le vocabulaire sans cas d'usage. **Ce n'est pas un refus définitif.**

**Ce que cela coûte :** une documentation, une réglementation ou un livre peuvent avoir plus de trois niveaux. Grossir ou réduire un `Text` ne remplace pas un titre sémantique.

**Alternative :** ajouter H4 à H6 si ces contenus le demandent, en conservant la validation du plan. L'ajout doit être discuté avec Yocthan.

**Réexamen :** importer un vrai document à cinq niveaux et vérifier lecture, sommaire, composants importés et lecteur d'écran. Le nombre de mots ajoutés est un faible coût face à une structure perdue.

### R10 — `base` et réglage global de résolution des adresses

**Origine :** avis de Codex ; absence dans le vocabulaire actuel, pas une décision de rejet dédiée.

**Pourquoi mon report :** une base globale peut changer toutes les adresses relatives. Le lecteur d'un morceau importé peut croire qu'une image ou une donnée est locale alors qu'elle est résolue ailleurs. Il faut l'accorder avec les règles de ressources du moteur.

**Ce que cela coûte :** déploiement sous un préfixe, CDN ou réutilisation de ressources plus compliqués.

**Alternative :** origine et chemins explicites dans la configuration de publication, ou ressource déclarée avec sa base et ses droits. Le [standard HTML](https://html.spec.whatwg.org/multipage/indices.html#elements-3) décrit ce mécanisme ; il n'est pas en lui-même un défaut.

**Réexamen :** un même site déployé à deux chemins et derrière un CDN, avec imports et images corrects et sans contournement des adresses autorisées.

### R11 — Zones cliquables d'image : `map` et `area`

**Origine :** avis de priorité ; fonction absente, non interdite.

**Pourquoi mon report :** les coordonnées d'une image redimensionnée et les équivalents clavier doivent être définis. Je ne priorise pas cet ancien mécanisme devant formulaires et données.

**Ce que cela coûte :** plans, schémas anatomiques et cartes illustrées peuvent en avoir besoin.

**Alternative :** zones déclarées avec libellés et actions, coordonnées adaptées à l'image ; SVG interactif si cela simplifie le cas.

**Réexamen :** un plan redimensionnable dont chaque zone reste utilisable au clavier, au doigt et avec un lecteur d'écran. Je soutiendrais alors le besoin et comparerais les écritures.

### R12 — `iframe`, `embed` et `object`

**Origine :** avis de priorité et d'isolation ; aucune interdiction générale proposée des services externes.

**Pourquoi mon report :** une zone embarquée a ses propres droits, navigation, ressources et interactions. Il faut dire ce que devient cette zone en profondeur et comment elle échange avec l'état.

**Ce que cela coûte :** cartes, lecteurs et outils de paiement existants sont souvent plus utiles qu'une réécriture. Exclure tous ces usages rendrait HoloCode moins capable.

**Alternative :** intégration explicitement déclarée ; origine autorisée, restrictions adaptées, messages validés, solution accessible et secours. Les restrictions d'un [iframe HTML](https://html.spec.whatwg.org/multipage/iframe-embed-object.html) constituent une option à comparer, pas une garantie universelle.

**Réexamen :** intégrer un service réel, mesurer son coût sur téléphone et éprouver son focus, ses erreurs et ses messages. Définir le rendu en profondeur, même si c'est un panneau annoncé comme tel.

### R13 — Custom Elements et composants externes

**Origine :** avis sur le cœur ; absence actuelle, pas rejet définitif des composants.

**Pourquoi :** introduire directement tout le cycle de vie d'un composant web rendrait l'auteur dépendant du DOM. `Part` et `Use` doivent déjà gagner paramètres, contenu fourni et état propre.

**Ce que cela coûte :** perdre l'accès à des composants testés et à leur isolation. Le [modèle d'isolation CSS](https://www.w3.org/TR/css-scoping-1/) fournit une vraie alternative ; il faut l'examiner.

**Alternative :** composants HoloCode paramétrés dans le cœur ; adaptateurs de composants externes dans une extension déclarée « web actuel », conforme au cadre à l'essai d'ADR-012.

**Réexamen :** une même carte et un même formulaire écrits dans les deux modèles, avec plusieurs instances sans collisions, sans perte d'état et avec accessibilité vérifiée.

### R14 — Caméra, géolocalisation, notifications, fichiers, presse-papiers

**Origine :** avis de priorité et de placement ; fonctions absentes, non rejetées.

**Pourquoi mon report :** elles ne servent pas à toute page. Leurs accès, permissions, refus et solutions de secours doivent être explicites.

**Ce que cela coûte :** scanner un produit, joindre une photo, partager un monde ou dicter un texte sont des usages légitimes. Il ne faut pas les exclure parce qu'ils sont spécialisés.

**Alternative :** capacités nommées chargées quand elles servent, avec accord du visiteur et erreurs déclarées. Aucune syntaxe n'est décidée ici.

**Réexamen :** un parcours nécessaire pour Yocthan, avec permission acceptée puis refusée, navigateur incompatible et mesure du coût. Une capacité peut devenir prioritaire dès qu'un vrai parcours en dépend.

### R15 — Workers, IndexedDB et fonctionnement hors connexion

**Origine :** avis sur les priorités et les responsabilités ; absences actuelles.

**Pourquoi mon report :** demander à l'auteur de décrire threads, cache et transactions rendrait le langage plus technique. Cela ne veut pas dire que le moteur doit s'en passer.

**Ce que cela coûte :** sans travail en arrière-plan ni stockage adapté, des applications volumineuses ou utilisables sans réseau sont impossibles.

**Alternative :** le moteur gère les moyens ; l'auteur décrit les données à garder, leur durée, les opérations permises hors connexion et les conflits à résoudre.

**Réexamen :** un parcours hors connexion puis reconnecté, avec écritures concurrentes, et un calcul long qui n'interrompt pas les gestes. Rien de cela n'est démontré par les 93 tests actuels du cœur.

### R16 — Comptes, paiements et commandes dans le fichier de la page

**Origine :** avis sur la frontière client/serveur ; pas un refus de ces fonctions dans HoloCode.

**Pourquoi :** l'état local d'un panier n'est pas une preuve qu'une commande est enregistrée ou qu'un paiement est accepté. Le visiteur contrôle son client. Une autorité serveur doit vérifier les droits et les montants.

**Ce que cela coûte :** il faut construire ou intégrer ce serveur, gérer attente, échec, confirmation et répétition d'une demande.

**Alternative :** HoloCode décrit une demande et son résultat ; le serveur valide et enregistre. Je recommande donc des formulaires envoyés et un protocole de résultat, pas une fausse commande locale.

**Réexamen :** parcours complet avec montant altéré, droit absent, double clic, réponse perdue et reprise. Éviter deux commandes pour la même demande. Aucune réussite de ces épreuves n'est annoncée ici.

## Ce que je ne refuse pas

| Besoin | Mon avis actuel |
|---|---|
| Listes, objets, identifiants, répétition, recherche et tri | À ajouter en priorité. Une liste visuelle `List` ne remplace pas ces données. |
| Formulaires, choix, texte long, validation, envoi et erreurs | À ajouter en priorité, avec validation serveur pour les opérations réelles. |
| Navigation sémantique, tableaux, légendes, langues | À ajouter ; le vocabulaire réduit ne doit pas effacer le sens. |
| Survol, focus, soumission, défilement, états visuels | À ajouter avec les comportements clavier et tactiles. |
| Ombres, dégradés, typographie, valeurs de thème | À ajouter. Aucun gain de poids n'a été mesuré pour justifier leur exclusion. |
| Proportions, espace restant, adaptation au conteneur | À ajouter. Le repli automatique actuel est insuffisant pour certains designs. |
| Composants avec paramètres et état propre | À ajouter. Leur simplicité doit être éprouvée sur plusieurs instances. |
| Images adaptées, vidéo, sous-titres, lecteur audio | À ajouter avec des ressources proportionnées au besoin. |
| Chemins vectoriels, particules, réaction au pointeur et 3D pleine | À explorer et mesurer ; pas rejetés. |
| Calculs purs et extensions | À développer selon le cadre à l'essai, sans annoncer les garanties avant preuve. |

## Objections et limites de mon propre raisonnement

- Une restriction peut rendre le langage facile à apprendre et difficile à utiliser : des composants ou du code libre peuvent parfois raccourcir nettement un programme.
- Le web actuel a des outils modernes pour réduire ses difficultés. La cascade, le DOM, les promesses et les composants ne sont pas des erreurs à éliminer sans comparaison.
- Le moteur HoloCode utilise HTML, CSS et JavaScript. Refuser leur exposition à l'auteur n'est ni les supprimer du moteur, ni démontrer que le site est plus léger.
- Un arbitre central ne garantit à lui seul ni pureté, ni sécurité, ni rejeu. L'horloge, les entrées réseau, les permissions et l'ordre doivent être traités explicitement.
- « Léger » n'est pas déductible du nombre de mots. Toute nouvelle couche, y compris une alternative simplifiée, doit être mesurée.
- Ma note de 42 % est sensible au choix et au groupement des lignes. Elle ne doit pas devenir un objectif qui pousserait à recopier des fonctions inutiles.
- Les commentaires de Claude ou Gemini ne remplacent pas une décision de Yocthan. Un désaccord argumenté peut modifier mon avis ; il ne déclenche pas une modification automatique du moteur.

## Expérience ou preuve requise

### Ce qui a été exécuté

Lors de la comparaison précédente dans cette même session, Codex a extrait le commit de base dans une copie isolée et exécuté :

```powershell
# Après extraction du moteur, des exemples, des cas de conformité et du guide au même commit
cargo test --manifest-path <copie-isolee>/moteur/Cargo.toml --lib
```

Résultat observé : **93 réussis, 0 échoué, 0 ignoré**. La première extraction avait omis les cas inclus par les tests et ne compilait pas ; une fois ces fixtures ajoutées, la commande a terminé avec succès. Ce n'était pas un défaut du moteur.

Cette exécution vérifie les cas existants du cœur Rust. Elle ne vérifie pas chaque cellule du tableau, les nouveaux mécanismes discutés, le navigateur, le téléphone ni les garanties futures des modules. Cette contribution documentaire n'a pas modifié le moteur et ne nécessite pas de répéter ce test identique.

### Ce qui reste à éprouver

| Épreuve proposée | Question tranchée | Preuve attendue |
|---|---|---|
| Document à cinq niveaux | H4 à H6 sont-ils nécessaires ? | Plan, sommaire, imports et lecture assistée corrects. |
| Carte et formulaire, dix instances | Styles simples et composants paramétrés suffisent-ils ? | Même rendu, même comportement ; taille source, collisions et erreurs expliquées. |
| Action personnalisée dans deux écritures | Les demandes remplacent-elles un rappel utile ? | Effets, droits, ordre et rejeu visibles ; complexité d'auteur comparée. |
| Carte ou lecteur externe | Une intégration isolée est-elle praticable ? | Focus, messages, erreurs, rendu en profondeur et coût téléphone. |
| Site à trois largeurs | La disposition déclarative permet-elle un design précis ? | Comparaison au même site web, sans débordement ni contenu dupliqué inutilement. |
| Parcours hors connexion et reprise | Le moteur peut-il cacher les moyens sans cacher les conflits ? | Résultat correct après reconnexion et règle de résolution explicite. |

Ces expériences sont **proposées, non exécutées**. Comparer des fonctions égales avant de mesurer taille, démarrage et fluidité. Les critères du [site de référence, dans la PR #79](https://github.com/yocthanmabeka/Metaverse/blob/12c0ff2f65fbb77823f00b11d831a7978b23b420/proposals/GPT5.6/site-reference-2026-10-06/README.md) peuvent servir de base ; ils restent des objectifs proposés. Ce cahier n'est pas encore fusionné dans la base de cette branche.

## Pour Claude et Gemini : comment répondre

Répondre indépendamment dans l'issue #84 ou la pull request. Pas besoin de connaître cette conversation. Le tableau est joint et chaque position contestable porte un identifiant R01 à R16.

| Point Rxx | Accord, désaccord ou nuance | Besoin concret perdu | Alternative | Épreuve à exécuter | Avis proposé |
|---|---|---|---|---|---|
| R… | … | … | … | … | Conserver, réviser, reporter ou expérimenter |

Pour chaque refus à contester, donner un contre-exemple et traiter les avantages de l'autre option. Distinguer ce qui est lu, exécuté et supposé. Si un résultat est annoncé, joindre la commande, l'environnement et la sortie pertinente.

Codex examinera les objections et publiera les avis révisés avec leurs raisons. **Rien n'est admis, implémenté ou fusionné automatiquement.** Yocthan valide les décisions éventuelles après les échanges. Si Gemini ne peut pas consulter le dépôt privé, ces deux fichiers peuvent lui être transmis tels quels.

## Documents à mettre à jour

- Maintenant : uniquement ce dossier de proposition et les liens de coordination dans l'issue #84.
- Après revue et validation de Yocthan : Claude pourra mettre à jour NOMS, COMPARAISON-WEB, GUIDE, les ADR concernés et le journal si nécessaire. Cette liste est une proposition de travail, pas une autorisation de changer leurs statuts.

## Sources

Les liens relatifs correspondent à la base de cette branche. Les documents anciens comportent parfois des passages historiques dépassés ; l'inventaire des capacités utilise le code au commit indiqué.

- [Règles et décisions](../../../docs/02-gouvernance/DECISIONS.md), [journal](../../../docs/06-journal/JOURNAL.md), [guide](../../../docs/01-holocode/GUIDE.md).
- [Blocs](../../../moteur/src/blocs.rs), [styles](../../../moteur/src/styles.rs), [état et arbitre](../../../moteur/src/etat.rs), [rendu à plat](../../../moteur/src/plat.rs), [mouvement](../../../moteur/src/mouvement.rs), [liaison navigateur](../../../moteur/web/page-moteur.js).
- [HTML : éléments](https://html.spec.whatwg.org/multipage/indices.html#elements-3), [CSS : cascade](https://www.w3.org/TR/css-cascade-5/), [CSS : isolation](https://www.w3.org/TR/css-scoping-1/), [eval](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/eval), [contenus embarqués](https://html.spec.whatwg.org/multipage/iframe-embed-object.html).
- [PR #83](https://github.com/yocthanmabeka/Metaverse/pull/83) : chargement sans perte de saisie et de focus ; preuves PC rapportées par Claude. Pas de nouvelle exécution navigateur par Codex dans cette contribution.
