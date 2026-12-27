#!/usr/bin/env bash
# Fusionne une pull request seulement quand tous ses tests sont terminés et verts.
#
#     outils/fusionner.sh 46
#
# Pourquoi ce script : le 2026-10-04, une pull request a été fusionnée avant la fin de ses
# tests (la commande d'attente avait rendu « aucun test » trop tôt). Règle du projet : on ne
# fusionne que ce qui marche. Ici, sans tests terminés et verts, pas de fusion.
set -u
numero="${1:?usage : outils/fusionner.sh <numéro de la pull request>}"

gh pr view "$numero" --json number,headRefName,author,title -q '"PR " + (.number|tostring) + " — " + .title + " — branche " + .headRefName + " — auteur " + .author.login' || exit 1

# On attend que les tests existent, puis qu'ils soient tous terminés. L'état est lu en une seule
# fois à chaque tour : le 2026-10-04, trois lectures séparées ont laissé passer un test encore en
# cours (lu « en cours » à la première, « terminé » à la troisième).
nombre=0
etats=""
commit=""
for essai in $(seq 1 80); do
  lecture=$(gh pr view "$numero" --json headRefOid,statusCheckRollup -q '.headRefOid + " " + ([.statusCheckRollup[] | if (.status // "COMPLETED") != "COMPLETED" then "EN_COURS" else (.conclusion // .state // "") end | if . == "" then "EN_COURS" else . end] | join(" "))')
  commit=${lecture%% *}
  lecture=${lecture#* }
  nombre=$(echo $lecture | wc -w)
  etats="$lecture"
  case " $lecture " in *" EN_COURS "*|*" PENDING "*|*" EXPECTED "*) ;; *) [ "$nombre" -gt 0 ] && break ;; esac
  sleep 15
done

if [ "$nombre" -eq 0 ]; then
  echo "REFUS : aucun test n'a été trouvé. Rien n'est fusionné."
  exit 1
fi
for etat in $etats; do
  if [ "$etat" != "SUCCESS" ] && [ "$etat" != "SKIPPED" ] && [ "$etat" != "NEUTRAL" ]; then
    echo "REFUS : un test n'est pas terminé ou pas vert ($etats). Rien n'est fusionné."
    exit 1
  fi
done
echo "Tests : $nombre terminés, tous verts ($etats)."

# La fusion est écrite ici, par Git, et non par `gh pr merge` : GitHub signerait avec l'e-mail
# personnel du compte, et le dépôt est public (2026-12-27). GitHub marque lui-même la pull request
# « fusionnée » quand son dernier commit entre dans la branche visée. Le dossier de travail ne bouge pas.
arrivee=$(gh pr view "$numero" --json baseRefName -q .baseRefName) || exit 1
branche=$(gh pr view "$numero" --json headRefName -q .headRefName) || exit 1
teste=$(gh pr view "$numero" --json headRefOid -q .headRefOid) || exit 1
titre=$(gh pr view "$numero" --json title -q .title) || exit 1
qui=$(gh api user -q .login) || exit 1
adresse=$(gh api user -q '"\(.id)+\(.login)@users.noreply.github.com"') || exit 1
git fetch -q origin "$arrivee" "$branche" || exit 1
if [ "$teste" != "$commit" ] || [ "$(git rev-parse "origin/$branche")" != "$teste" ]; then
  echo "REFUS : la branche a changé pendant l'attente. Relancer le script. Rien n'est fusionné."
  exit 1
fi
contenu=$(git merge-tree --write-tree "origin/$arrivee" "$teste") || { echo "REFUS : conflit avec $arrivee. Rien n'est fusionné."; exit 1; }
fusion=$(GIT_AUTHOR_NAME="$qui" GIT_AUTHOR_EMAIL="$adresse" GIT_COMMITTER_NAME="$qui" GIT_COMMITTER_EMAIL="$adresse" \
  git commit-tree "$contenu" -p "origin/$arrivee" -p "$teste" -m "Fusion de la PR $numero ($branche)" -m "$titre") || exit 1
git push -q origin "$fusion:refs/heads/$arrivee" || { echo "REFUS : $arrivee a changé entre-temps. Rien n'est fusionné."; exit 1; }
echo "Fusionnée dans $arrivee : $(git log -1 --format='%h, signée %ae' "$fusion")"
