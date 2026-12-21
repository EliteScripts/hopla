#!/usr/bin/env bash
# HCS-041 benchmark: throwaway container, no host secrets, network only for `cargo fetch`, none while measuring.
# Usage: run-isolated.sh <recipe-id> <project@tag> <scenario> [runs]
set -euo pipefail
recipe=$1 project=$2 scenario=$3
runs=${4:-$([ "$scenario" = incremental ] && echo 10 || echo 5)}  # incremental runs are short: more runs, less noise
root=$(cd "$(dirname "$0")/../.." && pwd)
image=$(cat "$root/scripts/benchmark/image.lock")
src="${HOPLA_REFS_DIR:-$HOME/.cache/hopla/refs}/$project"
iso="$HOME/.cache/hopla/iso"
out="$root/catalog/evidence/$recipe/bench"
[ -d "$src/.git" ] || { echo "missing $src: run fetch-refs.sh" >&2; exit 1; }
# Disque : refuser sous 6 Go libres (deux target/ + cache de compilation d'un gros projet), et
# toujours effacer les artefacts de ce projet en sortie, même en cas d'échec (seul le JSON compte).
free_gb=$(df -P --block-size=1G "$HOME" | awk 'NR==2 {print $4}')
[ "$free_gb" -ge "${HOPLA_MIN_FREE_GB:-10}" ] || { echo "only ${free_gb} GB free, need ${HOPLA_MIN_FREE_GB:-10}: not starting" >&2; exit 1; }
trap 'rm -rf "$iso/target/$project" "$iso/target/src/$project" "$iso/target/tool-cache/$project"' EXIT
# cold: empty target before each run. incremental: warm build, then a real one-literal edit before each run,
# on a writable copy of the read-only source.
case $scenario in
  cold) mode=(--cold) ;;
  incremental)
    prep=$(python3 -I -c 'import json,shlex,sys; n,t=sys.argv[2].split("@",1); e=next(p["edit"] for p in json.load(open(sys.argv[1]))["projects"] if p["name"]==n and p["tag"]==t); print(shlex.join(["python3","-I","/hopla/edit.py",e["file"],e["anchor"]]))' \
      "$root/catalog/benchmarks/reference-projects.json" "$project")
    mode=(--warmup 1 --prepare "$prep" --copy-to "/bench-target/src/$project") ;;
  *) echo "scenario $scenario not supported yet" >&2; exit 1 ;;
esac
env=$(python3 -I -c 'import sys,tomllib; e=tomllib.load(open(sys.argv[1],"rb"))["bench"].get("env",{}); print(",".join(f"{k}={v}" for k,v in sorted(e.items())))' "$root/catalog/recipes/$recipe.toml")
# bench.config (HCS-040): Cargo settings with no env var, as TOML literals, one `--variant-config` each.
mapfile -t config < <(python3 -I -c 'import json,sys,tomllib
c=tomllib.load(open(sys.argv[1],"rb"))["bench"].get("config",{})
lit=lambda v: ("true" if v else "false") if isinstance(v,bool) else json.dumps(v) if isinstance(v,str) else str(v)
print("\n".join(f"--variant-config\nrecipe={k}={lit(v)}" for k,v in sorted(c.items())), end="")' "$root/catalog/recipes/$recipe.toml")
requires=$(python3 -I -c 'import sys,tomllib; print(" ".join(tomllib.load(open(sys.argv[1],"rb")).get("requires",[])))' "$root/catalog/recipes/$recipe.toml")
extra=()
if [ -n "$requires" ]; then
  for t in $requires; do grep -q "^$t " "$root/scripts/benchmark/tools.lock" || { echo "tool $t not in tools.lock" >&2; exit 1; }; done
  image=$("$root/scripts/benchmark/tools-image.sh")
  # Compiler cache lives outside the per-variant target: --cold empties the target, not the cache.
  # Fresh cache per series; the uncounted warm-up run fills it.
  rm -rf "$iso/target/tool-cache/$project"
  extra=(-e "SCCACHE_DIR=/bench-target/tool-cache/$project" -e SCCACHE_IDLE_TIMEOUT=0)
fi
# Optional per-project cargo build arguments (e.g. -p <app>), from reference-projects.json.
mapfile -t build < <(python3 -I -c 'import json,sys; n,t=sys.argv[2].split("@",1); p=next(p for p in json.load(open(sys.argv[1]))["projects"] if p["name"]==n and p["tag"]==t); print("\n".join(p.get("build",[])), end="")' \
  "$root/catalog/benchmarks/reference-projects.json" "$project")
mkdir -p "$iso/cargo" "$iso/target" "$out"
# Toujours le Rust figé de l'image (enregistré dans la preuve via `rustc -V`) : un fichier
# rust-toolchain du projet (egui) ferait télécharger une autre version, impossible hors réseau.
toolchain=$(docker run --rm --network none "$image" rustup default | cut -d' ' -f1)
common=(--rm --init -e "RUSTUP_TOOLCHAIN=$toolchain" --label hopla-bench=1 --user "$(id -u):$(id -g)" --cap-drop ALL --security-opt no-new-privileges
  -e CARGO_HOME=/cargo -e HOME=/tmp -v "$iso/cargo:/cargo" -v "$src:/src:ro" -w /src)

docker run "${common[@]}" "$image" cargo fetch --locked
docker run "${common[@]}" --network none \
  -e HOPLA_ISOLATED=1 -e HOPLA_PROJECT_COMMIT="$(git -C "$src" rev-parse HEAD)" -e HOPLA_COMMIT="$(git -C "$root" rev-parse HEAD)$(git -C "$root" diff --quiet HEAD -- scripts/benchmark && [ -z "$(git -C "$root" ls-files -o --exclude-standard scripts/benchmark)" ] || echo -dirty)" \
  -v "$iso/target:/bench-target" -v "$root/scripts/benchmark:/hopla:ro" -v "$out:/out" "${extra[@]}" \
  "$image" python3 -I /hopla/bench.py --scenario "$scenario" --project "$project" --cwd /src --runs "$runs" "${mode[@]}" \
    --variant base --variant "recipe=$env" "${config[@]}" --target-root /bench-target \
    --out "/out/$project-$scenario.json" --record-as "catalog/evidence/$recipe/bench/$project-$scenario.json" \
    -- cargo build --offline --locked "${build[@]}"
