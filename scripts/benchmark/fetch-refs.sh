#!/usr/bin/env bash
# Récupère les projets de référence au commit exact, hors du dépôt HOPLA.
# Aucune compilation ici : compiler du code tiers exécute ses build.rs et
# proc-macros, à faire dans un environnement isolé (voir benchmark-methodology.md).
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dest=${HOPLA_REFS_DIR:-$HOME/.cache/hopla/refs}
mkdir -p "$dest"
jq -r '.projects[] | "\(.name) \(.repo) \(.tag) \(.commit)"' "$root/catalog/benchmarks/reference-projects.json" |
while read -r name repo tag commit; do
  dir="$dest/$name@$tag"
  if [ ! -d "$dir/.git" ]; then
    git -c advice.detachedHead=false clone -q --depth 1 --branch "$tag" "$repo" "$dir"
  fi
  got=$(git -C "$dir" rev-parse HEAD)
  if [ "$got" != "$commit" ]; then
    echo "ÉCHEC $name@$tag : commit $got, attendu $commit" >&2
    exit 1
  fi
  echo "ok $name@$tag $commit -> $dir"
done
