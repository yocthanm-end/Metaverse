# Comparaison fonctionnelle HTML/CSS/JavaScript et HoloCode

Date : 2026-10-06. Auteur : Codex / GPT5.6. Statut proposé : **EXPLORATION**.

Base lue et testée : `7edd587de668c1d28ad05802d7c1740d96a3fc9b`. Ce tableau reprend la comparaison communiquée à Yocthan et relie les choix contestables au [raisonnement R01 à R16](README.md). Il regroupe les usages : il ne constitue pas la liste exhaustive des propriétés CSS, des méthodes JavaScript ou des API du navigateur.

## Méthode et limites

- **100 — Oui** : la fonction décrite existe. Ce n'est pas une parité complète de l'API.
- **50 — Partiel** : un équivalent limité existe. La valeur 50 est conventionnelle, pas une mesure de la moitié des comportements.
- **0 — Non** : l'auteur n'a pas d'équivalent utilisable de la fonction décrite. Cela ne veut pas dire que le projet l'a rejetée.
- Chaque ligne compte autant : le choix des groupes influence la moyenne. Les priorités sont des avis de Codex, pas des décisions.

39 lignes à 100, 30 à 50 et 59 à 0 : **54 points sur 128, soit 42 % après arrondi**. Ce n'est ni une mesure normalisée de compatibilité web, ni un pourcentage de qualité ou d'achèvement du projet. Les refus volontaires y comptent aussi comme des absences.

Lors de la comparaison dans cette session, les **93 tests du cœur Rust ont réussi** sur une extraction de cette base. Les cellules sont un inventaire établi par lecture du code, appuyé par ces tests existants ; chaque cellule n'a pas fait l'objet d'un nouvel essai dédié. Aucun nouvel essai navigateur ou téléphone. Voir les limites et la commande dans le [README](README.md#expérience-ou-preuve-requise).

| Famille | Lignes | Indice arrondi |
|---|---:|---:|
| HTML : structure et texte | 34 | 46 % |
| HTML : formulaires et médias | 24 | 38 % |
| CSS : apparence et disposition | 32 | 52 % |
| JavaScript : logique et interactions | 26 | 40 % |
| Services du navigateur et publication | 12 | 21 % |

## HTML : structure et texte

| Fonction web | HoloCode actuel | Couverture | Avis de Codex |
|---|---|---:|---|
| Document de base : html, head, body | Page et enveloppe fabriquée | 100 % | Garder |
| Titre du document : title | Page(title:) | 100 % | Garder |
| Contenu principal : main | Produit automatiquement | 100 % | Garder |
| Titres h1 à h3 | H1, H2, H3 | 100 % | Garder |
| Titres h4 à h6 | Absents, limite actuelle | 0 % | Besoin à éprouver ; R09 |
| Paragraphe : p | P ou phrase entre guillemets | 100 % | Garder |
| Texte sans rôle : span | Text | 100 % | Garder |
| Importance et emphase : strong, em | Markdown gras et italique | 100 % | Garder |
| Retour à la ligne : br | Nouvelle ligne dans le texte | 100 % | Garder |
| Séparation : hr | Hr | 100 % | Garder |
| Citation en bloc : blockquote | Quote | 100 % | Garder |
| Citation courte et référence : q, cite | Quote(by:) couvre une partie du besoin | 50 % | Compléter les rôles |
| Code : pre, code | Code et accents graves | 100 % | Garder |
| Listes : ul, ol, li | List, ordered: | 100 % | Garder |
| Définitions : dl, dt, dd | Absentes | 0 % | Ajouter selon les contenus |
| Navigation et repères : nav, header, footer, aside | Pas de blocs dédiés | 0 % | Ajouter les rôles |
| Article et section | Pas de rôles dédiés | 0 % | Ajouter les rôles utiles |
| Tableaux : table, tr, th, td, caption, etc. | Absents ; Grid n'est pas un tableau sémantique | 0 % | Ajouter |
| Illustration avec légende : figure, figcaption | Image et texte séparés | 0 % | Ajouter |
| Texte spécialisé : abbr, dfn, mark, small, sub, sup, kbd, etc. | Pas de rôles dédiés | 0 % | Ajouter selon les usages |
| Date, coordonnées, valeur machine : time, address, data | Pas d'équivalent sémantique | 0 % | Ajouter progressivement |
| Langue et direction : lang, dir, bdi, bdo, ruby | Pas de réglages d'auteur correspondants | 0 % | Ajouter langue et direction d'abord |
| Lien : a href | A(to:) | 100 % | Garder |
| Téléchargement, cible et relation : download, target, rel | Non exposés | 0 % | Ajouter les options utiles |
| Morceau réutilisable : template | Part et Use, sans paramètres | 50 % | Compléter |
| Contenu fourni : slot | Absent | 0 % | Ajouter avec les composants |
| Custom Elements | Pas d'extension utilisable | 0 % | Comparer une intégration ; R13 |
| Zones cliquables : map, area | Absentes | 0 % | Report révisable ; R11 |
| Code libre : script | Interdit dans les blocs | 0 % | Conserver cette séparation ; R01 |
| Secours : noscript | Page statique fournie ; secours limité | 50 % | Compléter le fonctionnement dégradé |
| Styles intégrés ou importés : style, link | Styles HoloCode et morceaux importés | 50 % | Compléter les thèmes |
| Conteneur générique : div | Row, Column, Grid et autres blocs | 50 % | Éprouver un groupement neutre ; R08 |
| Accordéon et dialogue : details, summary, dialog | Pas de composants dédiés | 0 % | Ajouter avec clavier et focus |
| Adresse de base : base | Résolution gérée par le moteur | 0 % | Comparer les besoins de publication ; R10 |

## HTML : formulaires et médias

| Fonction web | HoloCode actuel | Couverture | Avis de Codex |
|---|---|---:|---|
| Image : img | Image(source:) | 100 % | Garder |
| Texte alternatif : alt | Image(alt:) | 100 % | Garder et vérifier |
| Image adaptée : picture, srcset, sizes | Absente | 0 % | Ajouter |
| Chargement différé des médias : loading | Pas de réglage dédié | 0 % | Ajouter ou automatiser |
| Bouton : button | Button | 100 % | Garder |
| Champ de texte court | Input lié à un texte de State | 100 % | Garder |
| Champ numérique | Input, entiers positifs bornés | 50 % | Compléter |
| Case à cocher | Checkbox | 100 % | Garder |
| Libellé de champ : label | label: obligatoire | 100 % | Garder |
| E-mail, téléphone, URL et mot de passe | Pas de types dédiés | 0 % | Ajouter |
| Texte long : textarea | Absent ; état texte limité à 200 caractères | 0 % | Ajouter |
| Choix : select, option, optgroup, datalist | Absents | 0 % | Ajouter |
| Boutons radio | Absents | 0 % | Ajouter |
| Date, heure, curseur, couleur et fichier | Absents | 0 % | Ajouter progressivement |
| Validation : bornes, obligation, format | max: présent ; validation générale absente | 50 % | Compléter en priorité |
| Formulaire envoyé : form, soumission | Aucune soumission au serveur | 0 % | Ajouter ; R16 |
| Groupe de champs : fieldset, legend | Absent | 0 % | Ajouter |
| Progression, jauge, résultat : progress, meter, output | Pas de blocs dédiés | 0 % | Ajouter selon les usages |
| Déclenchement d'un bruit | Sound et play | 100 % | Garder |
| Lecteur audio | Absent | 0 % | Ajouter |
| Vidéo et sous-titres : video, track | Absents | 0 % | Ajouter |
| Graphisme vectoriel : SVG | Fichier image possible ; pas de chemins éditables | 50 % | Ajouter les formes vectorielles |
| Dessin libre : canvas | Shape couvre quatre formes simples | 50 % | Étendre par fonctions encadrées |
| Contenu intégré : iframe, embed, object | Absent | 0 % | Comparer une intégration isolée ; R12 |

## CSS : apparence et disposition

| Fonction web | HoloCode actuel | Couverture | Avis de Codex |
|---|---|---:|---|
| Couleur du texte et fond uni | color, background | 100 % | Garder |
| Famille de police | font-family | 100 % | Garder |
| Taille du texte | font-size | 100 % | Garder |
| Graisse et style | Normal, gras, italique ; gamme limitée | 50 % | Compléter |
| Alignement du texte | text-align | 100 % | Garder |
| Interligne, espacement, décoration | Non exposés | 0 % | Ajouter |
| Espaces intérieurs et extérieurs | padding, margin | 100 % | Garder |
| Bordure simple | border | 100 % | Garder |
| Coins arrondis | border-radius | 100 % | Garder |
| Largeur et hauteur souples | width, height ; surtout px et % | 50 % | Compléter |
| Largeur maximale | max-width | 100 % | Garder |
| Transparence | opacity | 100 % | Garder |
| Dégradés | Absents | 0 % | Ajouter |
| Ombres | Absentes | 0 % | Ajouter |
| Images de fond et ajustement | Absents | 0 % | Ajouter |
| Police téléchargée : font-face | Absente | 0 % | Ajouter avec mesure du poids |
| Valeurs partagées : variables CSS | Pas de valeurs de thème déclarables | 0 % | Ajouter |
| Style par type ou classe | P {…}, .card {…} | 100 % | Garder |
| Sélecteurs complexes, cascade, important | Refusés pour l'auteur | 0 % | Comparer les alternatives ; R05 et R06 |
| Survol, focus, pression | Non exposés dans les styles | 0 % | Ajouter ces états |
| Disposition en ligne ou colonne | Row, Column ; options limitées | 50 % | Compléter ; R07 |
| Grille | Grid, colonnes simples et repli | 50 % | Compléter |
| Espacement et alignement | gap, align | 100 % | Garder |
| Adaptation à l'écran | Repli automatique ; variantes d'auteur absentes | 50 % | Compléter |
| Adaptation à la taille du composant | Pas de requêtes de conteneur déclarables | 0 % | Ajouter |
| Proportions, place restante, cellules étendues | Absentes | 0 % | Ajouter |
| Positionnement libre | Board, x, y, dans un plateau | 50 % | Compléter au besoin |
| Position fixe ou collante, couches | Non exposées | 0 % | Ajouter des comportements ciblés |
| Transformations 2D et 3D | Mouvement et Relief ; limites | 50 % | Compléter |
| Animations et transitions | Enter, Loop, Scenes, Scene | 50 % | Étendre selon les besoins |
| Animation lettre ou enfant par enfant | letters:, each: | 100 % | Garder |
| Filtres, mélange et découpe | Flou et teinte dans le mouvement ; reste absent | 50 % | Compléter selon les usages |

## JavaScript : logique et interactions

| Fonction web | HoloCode actuel | Couverture | Avis de Codex |
|---|---|---:|---|
| Retenir des valeurs | State, entiers positifs et textes courts | 50 % | Étendre les types |
| Afficher une valeur | {cart}, {buyer} | 100 % | Garder |
| Calcul arithmétique | add, sub, set ; pas de calcul général | 50 % | Ajouter des calculs purs |
| Conditions | If, comparaisons simples | 50 % | Compléter |
| Déclencher à un changement de condition | When | 100 % | Garder |
| Minuteries | Every, rythme borné | 50 % | Compléter |
| Hasard | random, rejouable | 100 % | Garder |
| Panier local : quantités et total | Prices, {count}, {total} | 100 % | Garder ; distinguer la commande réelle |
| Listes et objets de données | Absents de l'état | 0 % | Ajouter en premier |
| Répétition sur des données : for, map | Absente ; List est une liste écrite à la main | 0 % | Ajouter en premier ; R04 |
| Recherche, filtre, tri et pagination | Absents | 0 % | Ajouter |
| Valeurs calculées et fonctions pures | Absentes | 0 % | Ajouter ; R01 et R04 |
| Dates, monnaies, formats locaux | Absents | 0 % | Ajouter |
| Lecture JSON | Objet plat ; pas de listes ni objets imbriqués | 50 % | Compléter |
| Lecture de données : fetch | Data, même serveur, lecture périodique | 50 % | Compléter |
| Envoi de données : POST, PUT, DELETE | Absent | 0 % | Ajouter des demandes encadrées ; R16 |
| Clic et toucher | On(...tap) | 100 % | Garder |
| Clavier | Flèches et espace pour les règles | 50 % | Compléter |
| Glisser un objet | drag dans le plateau | 50 % | Compléter |
| Survol, focus, soumission, défilement, changement de champ comme signaux | Pas de signaux correspondants pour l'auteur | 0 % | Ajouter progressivement |
| Navigation et historique | Liens, passages et historique des mondes | 50 % | Compléter pour les applications |
| Stockage local | keep, certaines valeurs de page | 50 % | Préciser et étendre |
| Imports et composants | import, Part, Use, sans paramètres | 50 % | Compléter |
| Modules spécialisés WebAssembly | Extensions non utilisables | 0 % | Étudier les accès et bornes ; R04 |
| Attente, erreur et reprise des données déclarées | Pas de modèle complet pour l'auteur | 0 % | Ajouter |
| DOM libre, eval et code arbitraire | Interdits dans le cœur déclaratif | 0 % | Discuter les alternatives ; R01 à R03 |

## Services du navigateur et publication

| Fonction web | HoloCode actuel | Couverture | Avis de Codex |
|---|---|---:|---|
| Accessibilité : rôles, clavier, focus, annonces | Bases natives ; couverture incomplète | 50 % | Compléter à chaque ajout |
| Réduction des mouvements | Prise en compte | 100 % | Garder et tester |
| Description, image de partage, métadonnées | Non exposées dans la page | 0 % | Ajouter |
| Adresse partageable de page ou monde | Fichier et chemins de mondes | 100 % | Garder |
| Application installable et hors connexion | Pas de prise en charge dédiée | 0 % | Éprouver les usages ; R15 |
| Stockage important : IndexedDB | Absent | 0 % | Capacité selon les besoins ; R15 |
| Travail en arrière-plan : Workers | Pas de capacité d'auteur | 0 % | Moyen géré par le moteur ; R15 |
| Temps réel : WebSocket, SSE, multijoueur | Absent | 0 % | Décider protocole et autorité d'abord |
| Comptes, droits, paiements, commandes | Pas de service complet | 0 % | Serveur nécessaire ; R16 |
| Caméra, microphone, géolocalisation | Absents | 0 % | Capacités selon les usages ; R14 |
| Notifications et push | Absents | 0 % | Capacités selon les usages ; R14 |
| Fichiers, presse-papiers, partage natif | Pas de capacités dédiées | 0 % | Capacités selon les usages ; R14 |

## Fonctions propres à HoloCode, hors du calcul

Le web permet de construire ces comportements avec des API et du code. HoloCode les décrit directement ; cela ne démontre pas à lui seul un avantage de coût ou d'usage.

| Fonction | HoloCode | Intérêt |
|---|---|---|
| Monde procédural | Point, World, seed | Calcul depuis une graine |
| Morcellement | fragments | Mondes emboîtés |
| Page en points | Points | Passage de la page à une représentation spatiale |
| Relief et rotation | Relief | Regard en profondeur |
| Limites de zoom | Zoom | Exploration bornée |
| Carrefour | Portals | Navigation entre mondes |
| Plateau et rencontres | Board, When(...meets:) | Petits jeux déclarés |
| Demandes et vérification | Arbitre, règles, budgets | Changements explicites et erreurs signalées |

## Sources

Les capacités HoloCode sont vérifiées dans les fichiers de cette base : [blocs](../../../moteur/src/blocs.rs), [styles](../../../moteur/src/styles.rs), [rendu à plat](../../../moteur/src/plat.rs), [état](../../../moteur/src/etat.rs), [mouvement](../../../moteur/src/mouvement.rs), [liaison navigateur](../../../moteur/web/page-moteur.js). Le [guide](../../../docs/01-holocode/GUIDE.md) aide à comprendre l'écriture ; ses passages historiques ne remplacent pas le code.

Références du web consultées pour les familles correspondantes :

- [Éléments HTML](https://html.spec.whatwg.org/multipage/indices.html#elements-3) et [sémantique du texte](https://html.spec.whatwg.org/multipage/text-level-semantics.html).
- [Formulaires HTML](https://html.spec.whatwg.org/multipage/forms.html).
- [Propriétés CSS](https://www.w3.org/Style/CSS/all-properties.en.html), [Flexbox](https://www.w3.org/TR/css-flexbox-1/) et [animations](https://www.w3.org/TR/css-animations-1/).
- [Référence JavaScript](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference) et [API web](https://developer.mozilla.org/en-US/docs/Web/API).
- [Accessibilité W3C](https://www.w3.org/WAI/tutorials/).

Les rapprochements, pourcentages et recommandations sont le jugement de Codex. Les spécifications ne valident pas ces notes.

