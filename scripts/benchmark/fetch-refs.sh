#!/usr/bin/env bash
# Clone reference projects at their exact commit, outside the HOPLA repo.
# No build here: third-party build.rs and proc-macros run code, so builds
# happen only in scripts/benchmark/run-isolated.sh.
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
    echo "FAIL $name@$tag: commit $got, expected $commit" >&2
    exit 1
  fi
  echo "ok $name@$tag $commit -> $dir"
done
