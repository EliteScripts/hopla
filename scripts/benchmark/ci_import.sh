#!/usr/bin/env bash
# Import the evidence of one bench-ci.yml run (HCS-043) into the catalog.
# Usage: ci_import.sh <run-id>   (gh must be logged in; read-only on GitHub)
set -euo pipefail
run=$1
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
gh run download "$run" --name evidence --dir "$tmp"
project=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["variants"]["base"]["benchmark"]["project"])' "$tmp/evidence.json")
recipe=$(python3 -I -c 'import json,re,sys; r=json.load(open(sys.argv[1]))["fingerprint"].get("recipe") or "rust-ci-rust-cache"; sys.exit("bad recipe id") if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", r) else print(r)' "$tmp/evidence.json")
[[ $project =~ ^[A-Za-z0-9_-][A-Za-z0-9._-]*@[A-Za-z0-9._-]+$ && $project != *..* ]] || { echo "bad project $project" >&2; exit 1; }
[ -f "$root/catalog/recipes/$recipe.toml" ] || { echo "unknown recipe $recipe" >&2; exit 1; }
dst="$root/catalog/evidence/$recipe/bench/$project-ci.json"
mkdir -p "$(dirname "$dst")"
python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); [v["benchmark"].__setitem__("raw_results", sys.argv[2]) for v in d["variants"].values()]; json.dump(d, open(sys.argv[3], "w"), indent=1, sort_keys=True)' \
  "$tmp/evidence.json" "catalog/evidence/$recipe/bench/$project-ci.json" "$dst"
echo "wrote ${dst#$root/}"
