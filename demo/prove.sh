#!/usr/bin/env bash
# Proof on a real 3D program (174 crates): build it as-is and after `hopla apply`, in a throwaway
# container (no host secrets, no network while measuring), then open its window with the times.
# Clean-build scenario: empty target/ each time (cargo clean, new branch or worktree, fresh CI runner).
# Usage: demo/prove.sh [runs]   needs docker; HOPLA_BIN=path/to/hopla if hopla is not in PATH.
set -euo pipefail
export LC_ALL=C  # awk and printf: "30.1", not "30,1"
runs=${1:-3}
here=$(cd "$(dirname "$0")" && pwd)
bin=$(command -v "${HOPLA_BIN:-hopla}") || { echo "hopla not found: set HOPLA_BIN" >&2; exit 1; }
image=$("$here/../scripts/benchmark/tools-image.sh")
work="$HOME/.cache/hopla/demo"
rm -rf "$work/before" "$work/after" "$work/sccache"
mkdir -p "$work/cargo" "$work/sccache"
for v in before after; do mkdir -p "$work/$v" && cp -r "$here/Cargo.toml" "$here/Cargo.lock" "$here/src" "$work/$v/"; done
common=(--rm --init --user "$(id -u):$(id -g)" --cap-drop ALL --security-opt no-new-privileges
  -e CARGO_HOME=/cargo -e HOME=/tmp -v "$work/cargo:/cargo" -v "$work:/w")
docker run "${common[@]}" -w /w/before "$image" cargo fetch --locked -q
docker run "${common[@]}" --network none -v "$bin:/usr/local/bin/hopla:ro" \
  -e SCCACHE_DIR=/w/sccache -e SCCACHE_IDLE_TIMEOUT=0 -e RUNS="$runs" -w /w "$image" bash -euo pipefail -c '
cd after
echo "== hopla audit"; hopla audit . || true
for r in rust-dev-debuginfo-reduce rust-sccache-local; do hopla apply "$r" --yes --allow-unproven; done
echo "== what hopla changed"; cat .cargo/config.toml; grep -A1 "^\[profile.dev\]" Cargo.toml; cd ..
build() { rm -rf "$1/target"; local a=$(date +%s%N); (cd "$1" && cargo build --offline --locked -q); echo $(( ($(date +%s%N) - a) / 1000000 )); }
echo "== builds (as-is and optimized alternate; the first optimized build fills the empty cache)"
first=$(build after); echo "optimized, empty cache: $first ms"
for i in $(seq "$RUNS"); do
  b=$(build before); a=$(build after); echo "run $i: as-is $b ms, optimized $a ms"; echo "$b $a" >> times
done
sort -n -k1 times | awk "{print \$1}" > b; sort -n -k2 times | awk "{print \$2}" > a
mid=$(( (RUNS + 1) / 2 ))
echo "$(sed -n ${mid}p b) $(sed -n ${mid}p a) $first" > result; rm -f times a b
sccache --show-stats | grep -E "^(Compile requests|Cache hits|Cache misses) "'
read -r b a f < "$work/result"
awk -v b="$b" -v a="$a" -v f="$f" 'BEGIN{printf "\nMedian clean build: %.1f s as-is, %.1f s optimized (%+.1f %%). First build with an empty cache: %.1f s.\n", b/1000, a/1000, (a/b-1)*100, f/1000}'
echo "Single machine, $runs runs: an illustration. Catalog evidence (95 % CI) is in catalog/evidence/."
[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] && exec "$work/after/target/debug/demo3d" \
  "$(awk -v x="$b" 'BEGIN{print x/1000}')" "$(awk -v x="$a" 'BEGIN{print x/1000}')" "$(awk -v x="$f" 'BEGIN{print x/1000}')"
