#!/usr/bin/env python3
"""Benchmark A/B entrelacé, au format `benchmark` du schéma de recette HOPLA.

Chaque variante est un jeu de variables d'environnement. Exemple : la recette
debuginfo se teste sans toucher au projet, via CARGO_PROFILE_DEV_DEBUG.
Les exécutions sont entrelacées (A B A B ...) pour annuler la dérive thermique
et la charge de fond. Chaque variante a son propre target-dir, toujours forcé
via CARGO_TARGET_DIR : un `cargo clean` ou `--cold` ne touche jamais le
target-dir partagé de l'utilisateur.

Sortie : JSON avec, par variante, un objet conforme au schéma, plus les mesures
brutes ; pour chaque variante, l'écart à la base avec un intervalle de confiance
à 95 % (bootstrap sur la différence des médianes).

Bibliothèque standard uniquement. Lancer avec `python3 -I`.

Exemple (build à froid, 5 paires) :
  python3 -I scripts/benchmark/bench.py --scenario cold --project ripgrep@16.0.0 \\
      --cwd ~/.cache/hopla/refs/ripgrep@16.0.0 --runs 5 --cold \\
      --variant base --variant 'debug=CARGO_PROFILE_DEV_DEBUG=line-tables-only' \\
      --out catalog/benchmarks/rust-dev-debuginfo-reduce/ripgrep-cold.json -- cargo build --offline
Test A/A (mesure du bruit, l'écart doit être non significatif) :
  ... --variant a --variant b -- cargo build
"""

import argparse
import datetime
import hashlib
import json
import os
import platform
import random
import shlex
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

# Variables qui changent le résultat d'un build : toujours consignées.
TRACKED_ENV = ("RUSTFLAGS", "RUSTC_WRAPPER", "CARGO_INCREMENTAL", "CARGO_BUILD_JOBS", "SCCACHE_DIR")


def first_line(cmd: list[str], cwd: str | None = None) -> str:
    try:
        return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, check=True).stdout.strip().splitlines()[0]
    except (OSError, subprocess.CalledProcessError, IndexError):
        return "inconnu"


def read(path: str) -> str:
    try:
        return Path(path).read_text(encoding="utf-8").strip()
    except OSError:
        return "inconnu"


def cpu_model() -> str:
    for line in read("/proc/cpuinfo").splitlines():
        if line.startswith("model name"):
            return line.split(":", 1)[1].strip()
    return platform.processor() or "inconnu"


def sha256_file(path: Path) -> str | None:
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except OSError:
        return None


def parse_variant(spec: str) -> tuple[str, dict[str, str]]:
    name, _, rest = spec.partition("=")
    env = {}
    for kv in filter(None, rest.split(",")):
        k, sep, v = kv.partition("=")
        if not sep:
            raise SystemExit(f"variante invalide « {spec} » : attendu NOM=VAR=valeur[,VAR=valeur]")
        env[k] = v
    return name, env


def run_measured(cmd: list[str], cwd: str, env: dict[str, str]) -> tuple[float, float, int]:
    """Durée murale, pic RSS (Mo) du processus et de ses descendants attendus, code retour."""
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, cwd=cwd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, status, ru = os.wait4(p.pid, 0)
    dt = time.perf_counter() - t0
    p.returncode = os.waitstatus_to_exitcode(status)
    return dt, ru.ru_maxrss / 1024, p.returncode


def bootstrap_ci(a: list[float], b: list[float], n: int = 10000, seed: int = 0) -> tuple[float, float]:
    """IC 95 % de median(b) - median(a). Graine fixe : résultat reproductible."""
    rng = random.Random(seed)
    diffs = sorted(
        statistics.median(rng.choices(b, k=len(b))) - statistics.median(rng.choices(a, k=len(a))) for _ in range(n)
    )
    return diffs[int(0.025 * n)], diffs[int(0.975 * n) - 1]


def dir_mb(path: Path) -> float | None:
    if not path.is_dir():
        return None
    total = sum(f.stat().st_size for f in path.rglob("*") if f.is_file() and not f.is_symlink())
    return round(total / (1024 * 1024), 1)


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--scenario", required=True, choices=["cold", "warm", "incremental", "ci"])
    p.add_argument("--project", required=True, help="projet de référence, ex. ripgrep@16.0.0")
    p.add_argument("--runs", type=int, default=5, help="exécutions par variante (>= 3 pour une recette verified)")
    p.add_argument("--variant", action="append", required=True, help="NOM ou NOM=VAR=val[,VAR=val] ; la première est la base")
    p.add_argument("--cold", action="store_true", help="vider le target-dir dédié de la variante avant chaque exécution")
    p.add_argument("--prepare", help="commande non chronométrée avant chaque exécution (ex. 'touch src/main.rs')")
    p.add_argument("--warmup", type=int, default=1, help="exécutions non comptées par variante (remplit les caches)")
    p.add_argument("--target-root", default=os.path.expanduser("~/.cache/hopla/bench-target"))
    p.add_argument("--cwd", default=".")
    p.add_argument("--out", help="fichier JSON de sortie (sinon stdout)")
    p.add_argument("cmd", nargs=argparse.REMAINDER, help="-- commande à mesurer")
    a = p.parse_args()
    cmd = a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd
    if not cmd:
        p.error("commande à mesurer manquante après --")
    if a.runs < 1:
        p.error("--runs doit être >= 1")
    variants = [parse_variant(v) for v in a.variant]
    if len({n for n, _ in variants}) != len(variants):
        p.error("noms de variantes en double")
    cwd = str(Path(a.cwd).expanduser().resolve())

    base_env = os.environ.copy()
    # La variable d'environnement prime sur build.target-dir : le target partagé n'est jamais touché.
    targets = {n: Path(a.target_root).expanduser() / a.project / n for n, _ in variants}
    envs = {n: {**base_env, **e, "CARGO_TARGET_DIR": str(targets[n])} for n, e in variants}

    def one(name: str) -> tuple[float, float]:
        if a.cold:
            shutil.rmtree(targets[name], ignore_errors=True)
        if a.prepare:
            subprocess.run(shlex.split(a.prepare), cwd=cwd, env=envs[name], check=True, stdout=subprocess.DEVNULL)
        dt, rss, code = run_measured(cmd, cwd, envs[name])
        if code != 0:
            # Une optimisation qui casse le build n'est pas une optimisation.
            raise SystemExit(f"échec de la variante {name} (code {code}) : série invalide")
        return dt, rss

    for name, _ in variants:
        for _ in range(a.warmup):
            one(name)
    times = {n: [] for n, _ in variants}
    rss = {n: [] for n, _ in variants}
    load_start = os.getloadavg()[0]
    for i in range(a.runs):
        # Ordre alterné à chaque tour : A B, B A, A B... pour ne favoriser aucune variante.
        order = variants if i % 2 == 0 else list(reversed(variants))
        for name, _ in order:
            dt, r = one(name)
            times[name].append(round(dt, 3))
            rss[name].append(round(r, 1))
            print(f"tour {i + 1}/{a.runs} {name} : {dt:.3f} s", file=sys.stderr)

    env_fp = {
        "os": f"{platform.system()} {platform.release()}",
        "cpu": cpu_model(),
        "rustc": first_line(["rustc", "-V"], cwd),
        "cargo": first_line(["cargo", "-V"], cwd),
    }
    today = datetime.date.today().isoformat()
    out_variants = {}
    for name, extra in variants:
        out_variants[name] = {
            "benchmark": {
                "scenario": a.scenario,
                "project": a.project,
                "runs": a.runs,
                "median_seconds": round(statistics.median(times[name]), 3),
                "peak_rss_mb": max(rss[name]),
                "target_size_mb": dir_mb(targets[name]),
                "environment": env_fp,
                "date": today,
                "raw_results": a.out,
            },
            "env": extra,
            "raw_seconds": times[name],
            "raw_peak_rss_mb": rss[name],
        }
    base = variants[0][0]
    comparison = {}
    for name, _ in variants[1:]:
        lo, hi = bootstrap_ci(times[base], times[name])
        mb, mv = statistics.median(times[base]), statistics.median(times[name])
        comparison[f"{name}_vs_{base}"] = {
            "delta_median_s": round(mv - mb, 3),
            "delta_pct": round(100 * (mv - mb) / mb, 1) if mb else None,
            "ci95_s": [round(lo, 3), round(hi, 3)],
            # Significatif seulement si l'intervalle exclut zéro.
            "significant": lo > 0 or hi < 0,
        }
    result = {
        "variants": out_variants,
        "comparison": comparison,
        "fingerprint": {
            "command": shlex.join(cmd),
            "cold": a.cold,
            "prepare": a.prepare,
            "warmup": a.warmup,
            "interleaved": True,
            "project_commit": first_line(["git", "rev-parse", "HEAD"], cwd),
            "cargo_lock_sha256": sha256_file(Path(cwd) / "Cargo.lock"),
            "hopla_commit": first_line(["git", "rev-parse", "HEAD"], str(Path(__file__).resolve().parent)),
            "nproc": os.cpu_count(),
            "governor": read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
            "loadavg_start": round(load_start, 2),
            "tracked_env": {k: base_env.get(k) for k in TRACKED_ENV},
        },
    }
    text = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    if a.out:
        Path(a.out).parent.mkdir(parents=True, exist_ok=True)
        Path(a.out).write_text(text, encoding="utf-8")
        print(f"écrit : {a.out}", file=sys.stderr)
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
