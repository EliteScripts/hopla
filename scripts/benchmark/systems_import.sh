#!/usr/bin/env bash
# Import the per-system roundtrip evidence (HCS-006) of one systems.yml run into the catalog.
# Usage: systems_import.sh <run-id>   (gh must be logged in; read-only on GitHub)
set -euo pipefail
run=${1:?usage: systems_import.sh <run-id>}
[[ $run =~ ^[0-9]+$ ]] || { echo "bad run id $run" >&2; exit 1; }
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
for sys in macos windows; do
  gh run download "$run" --name "roundtrip-$sys" --dir "$tmp/$sys"
  find "$tmp/$sys" -type l | grep -q . && { echo "link in artifact roundtrip-$sys" >&2; exit 1; }
  (cd "$tmp/$sys" && find . -type f) | sort | while read -r f; do
    f=${f#./}
    [[ $f =~ ^([a-z0-9]+(-[a-z0-9]+)*)/roundtrip-$sys\.json$ ]] || { echo "unexpected file $f" >&2; exit 1; }
    id=${BASH_REMATCH[1]}
    [ -f "$root/catalog/recipes/$id.toml" ] || { echo "unknown recipe $id" >&2; exit 1; }
    python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); assert set(d)=={"recipe_sha256","checked","hopla_version","fixtures"}' "$tmp/$sys/$f" \
      || { echo "not roundtrip evidence: $f" >&2; exit 1; }
    cp "$tmp/$sys/$f" "$root/catalog/evidence/$f"
    echo "wrote catalog/evidence/$f"
  done
done
