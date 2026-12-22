#!/usr/bin/env bash
# Robustness check of hopla on one real project (scripts/corpus/projects.json). No timing.
# Usage: check.sh HOPLA_BIN PROJECT_DIR OUT_DIR
# Every line of OUT/anomalies.txt is a HOPLA bug until shown otherwise: a crash, an audit that
# fails or prints invalid JSON, a dry run that fails or writes, an edit that no longer parses, a
# rollback that does not restore every byte, or recipes that break a build or test run that
# passes without them. A check that fails without HOPLA too is a note, not an anomaly.
set -uo pipefail
H=$(realpath "$1"); P=$(realpath "$2"); O=$(realpath -m "$3")
mkdir -p "$O/log"
: > "$O/anomalies.txt"; : > "$O/notes.txt"; : > "$O/applicable.txt"
anomaly() { echo "$*" | tee -a "$O/anomalies.txt"; }
note() { echo "$*" | tee -a "$O/notes.txt"; }
last() { grep -v '^\s*$' "$1" | tail -1 | cut -c1-240; }
# Tracked changes and untracked files, build output and backups aside.
snap() { { git -C "$P" diff HEAD; git -C "$P" ls-files --others --exclude-standard | grep -v -E '^(target|\.hopla)/'; } | sha256sum; }
parses() {
  case "$1" in
    *.toml) python3 -I -c 'import sys, tomllib; tomllib.load(open(sys.argv[1], "rb"))' "$1" ;;
    *.yml|*.yaml)
      if python3 -I -c 'import yaml' 2>/dev/null; then python3 -I -c 'import sys, yaml; yaml.safe_load(open(sys.argv[1]))' "$1"
      else ruby -ryaml -e 'YAML.load_file(ARGV[0])' "$1"; fi ;;
    *) true ;;
  esac
}
changed() { git -C "$P" diff --name-only HEAD; git -C "$P" ls-files --others --exclude-standard | grep -v -E '^(target|\.hopla)/'; }

# Dependencies first, so the build checks can run offline like the recipes' own checks.
(cd "$P" && { cargo fetch --locked || cargo fetch; }) > "$O/log/fetch.txt" 2>&1 || note "cargo fetch fails: $(last "$O/log/fetch.txt")"
base=$(snap)
# A copy of every non-ignored file, to compare only what HOPLA touched after builds (a build script
# may rewrite tracked files itself, as zoxide's shell completions).
copy=$(mktemp -d)
git -C "$P" ls-files -co --exclude-standard | grep -v -E '^(target|\.hopla)/' | tar -C "$P" -cf - -T - | tar -C "$copy" -xf -

# 1. Audit.
"$H" audit "$P" --json > "$O/audit.json" 2> "$O/log/audit.err"; rc=$?
[ $rc -eq 0 ] || anomaly "audit: exit $rc: $(last "$O/log/audit.err")"
python3 -I -c 'import json, sys; json.load(open(sys.argv[1]))' "$O/audit.json" 2>/dev/null || anomaly "audit: invalid JSON"

# 2. Dry run of every recipe: never fails, never writes.
ids=$("$H" catalog status --json | python3 -I -c 'import json, sys; print("\n".join(r["id"] for r in json.load(sys.stdin)))')
applicable=()
for id in $ids; do
  "$H" apply "$id" --path "$P" --allow-unproven > "$O/log/dry-$id.txt" 2>&1; rc=$?
  [ $rc -eq 0 ] || anomaly "$id dry run: exit $rc: $(last "$O/log/dry-$id.txt")"
  [ "$(snap)" = "$base" ] || anomaly "$id dry run: wrote to the project"
  if grep -q '^diff ' "$O/log/dry-$id.txt"; then applicable+=("$id"); echo "$id" >> "$O/applicable.txt"; fi
done

# 3. Each applicable recipe alone: the edited files still parse, rollback restores every byte.
for id in "${applicable[@]}"; do
  "$H" apply "$id" --path "$P" --yes --no-verify --allow-unproven > "$O/log/apply-$id.txt" 2>&1; rc=$?
  if [ $rc -ne 0 ]; then
    grep -q 'not installed' "$O/log/apply-$id.txt" && { note "$id: required tool missing on the runner"; continue; }
    anomaly "$id apply: exit $rc: $(last "$O/log/apply-$id.txt")"; continue
  fi
  for f in $(changed | sort -u); do
    [ -f "$P/$f" ] && { parses "$P/$f" 2> "$O/log/parse.txt" || anomaly "$id: $f no longer parses: $(last "$O/log/parse.txt")"; }
  done
  "$H" rollback "$id" --path "$P" > "$O/log/rollback-$id.txt" 2>&1 || anomaly "$id rollback: $(last "$O/log/rollback-$id.txt")"
  [ "$(snap)" = "$base" ] || anomaly "$id: rollback did not restore every byte"
done

# 4. All applicable recipes together, then the project's own build and tests (and image, if a
#    recipe edits the Dockerfile). On failure: the same check without HOPLA, then one recipe at a time.
# Alternatives (rust-ci-rust-cache, rust-ci-sccache) exclude each other: the second one then has
# nothing to do and is not counted as applied.
applied=()
for id in "${applicable[@]}"; do
  "$H" apply "$id" --path "$P" --yes --no-verify --allow-unproven > "$O/log/all-$id.txt" 2>&1 \
    && grep -q '^applied `' "$O/log/all-$id.txt" && applied+=("$id")
done
touched=$(changed | sort -u)
# Only the checks a change can affect: cargo for Cargo.toml or .cargo/config.toml, docker for the Dockerfile.
checks=()
[ -n "$(git -C "$P" diff --name-only HEAD -- Cargo.toml .cargo/config.toml)" ] && checks+=("cargo build --offline" "cargo test --offline")
[ -n "$(git -C "$P" diff --name-only HEAD -- Dockerfile)" ] && checks+=("docker build -q .")
run() { (cd "$P" && $1) > "$O/log/check.txt" 2>&1; }
failed=()
for c in "${checks[@]}"; do run "$c" || failed+=("$c"); done
for ((i=${#applied[@]}-1; i>=0; i--)); do
  "$H" rollback "${applied[i]}" --path "$P" > /dev/null 2>&1 || anomaly "${applied[i]}: rollback after the checks failed"
done
for f in $touched; do
  if [ -e "$copy/$f" ]; then cmp -s "$copy/$f" "$P/$f" || anomaly "$f: not restored byte for byte after rolling back every recipe"
  else [ ! -e "$P/$f" ] || anomaly "$f: created by a recipe, still there after rolling back every recipe"; fi
done
[ -e "$P/.hopla" ] && anomaly ".hopla/ left after the last rollback"
for c in "${failed[@]}"; do
  if ! run "$c"; then note "\`$c\` fails without HOPLA too: $(last "$O/log/check.txt")"; continue; fi
  culprit=""
  for id in "${applied[@]}"; do
    "$H" apply "$id" --path "$P" --yes --no-verify --allow-unproven > /dev/null 2>&1 || continue
    run "$c"; rc=$?
    "$H" rollback "$id" --path "$P" > /dev/null 2>&1
    [ $rc -eq 0 ] || culprit+=" $id"
  done
  anomaly "\`$c\` passes without HOPLA and fails with its recipes (${culprit:+alone:}${culprit:-only all together}): $(last "$O/log/check.txt")"
done
rm -rf "$copy"
echo "${#applicable[@]} applicable, ${#checks[@]} check(s), ${#failed[@]} failing with the recipes"
[ ! -s "$O/anomalies.txt" ]
