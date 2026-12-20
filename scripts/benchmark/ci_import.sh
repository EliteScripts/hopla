#!/usr/bin/env bash
# Import the evidence of one bench-ci.yml run (HCS-043) into the catalog.
# Usage: ci_import.sh <run-id>   (gh must be logged in; read-only on GitHub)
set -euo pipefail
run=$1 recipe=rust-ci-rust-cache
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
gh run download "$run" --name evidence --dir "$tmp"
project=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["variants"]["base"]["benchmark"]["project"])' "$tmp/evidence.json")
dst="$root/catalog/evidence/$recipe/bench/$project-ci.json"
mkdir -p "$(dirname "$dst")"
python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); [v["benchmark"].__setitem__("raw_results", sys.argv[2]) for v in d["variants"].values()]; json.dump(d, open(sys.argv[3], "w"), indent=1, sort_keys=True)' \
  "$tmp/evidence.json" "catalog/evidence/$recipe/bench/$project-ci.json" "$dst"
echo "wrote ${dst#$root/}"
