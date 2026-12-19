#!/usr/bin/env python3
"""Benchmark avant/après au format `benchmark` du schéma de recette HOPLA.

Exécute une commande N fois (avec une commande de préparation optionnelle avant
chaque exécution, ex. `cargo clean` pour un build à froid), puis sort un objet JSON
contenant la médiane, toutes les mesures brutes et l'empreinte de l'environnement.

Bibliothèque standard uniquement. Lancer avec `python3 -I`.

Exemple (build à froid, 5 exécutions) :
  python3 -I scripts/benchmark/bench.py --scenario cold --project ripgrep@14.1.1 \
      --runs 5 --prepare "cargo clean" --cwd ../ripgrep -- cargo build
"""

import argparse
import datetime
import json
import platform
import resource
import shlex
import statistics
import subprocess
import sys
import time


def first_line(cmd: list[str]) -> str:
    try:
        return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout.strip().splitlines()[0]
    except (OSError, subprocess.CalledProcessError, IndexError):
        return "inconnu"


def cpu_model() -> str:
    try:
        with open("/proc/cpuinfo", encoding="utf-8") as f:
            for line in f:
                if line.startswith("model name"):
                    return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "inconnu"


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--scenario", required=True, choices=["cold", "warm", "incremental", "ci"])
    p.add_argument("--project", required=True, help="projet de référence, ex. ripgrep@14.1.1")
    p.add_argument("--runs", type=int, default=5)
    p.add_argument("--prepare", help="commande lancée avant chaque mesure (non chronométrée)")
    p.add_argument("--cwd", default=".")
    p.add_argument("cmd", nargs=argparse.REMAINDER, help="-- commande à mesurer")
    a = p.parse_args()
    cmd = a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd
    if not cmd:
        p.error("commande à mesurer manquante après --")
    if a.runs < 1:
        p.error("--runs doit être >= 1")

    times = []
    for i in range(a.runs):
        if a.prepare:
            subprocess.run(shlex.split(a.prepare), cwd=a.cwd, check=True, stdout=subprocess.DEVNULL)
        t0 = time.perf_counter()
        r = subprocess.run(cmd, cwd=a.cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        dt = time.perf_counter() - t0
        if r.returncode != 0:
            # Une optimisation qui casse le build n'est pas une optimisation.
            print(f"échec à l'exécution {i + 1} (code {r.returncode}) : mesure invalide", file=sys.stderr)
            return 1
        times.append(round(dt, 3))
        print(f"exécution {i + 1}/{a.runs} : {dt:.3f} s", file=sys.stderr)

    # ru_maxrss (Kio sous Linux) : pic du plus gros processus enfant, préparation incluse.
    rss_mb = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / 1024
    out = {
        "scenario": a.scenario,
        "project": a.project,
        "runs": a.runs,
        "median_seconds": round(statistics.median(times), 3),
        "peak_rss_mb": round(rss_mb, 1),
        "target_size_mb": None,
        "environment": {
            "os": f"{platform.system()} {platform.release()}",
            "cpu": cpu_model(),
            "rustc": first_line(["rustc", "-V"]),
            "cargo": first_line(["cargo", "-V"]),
        },
        "date": datetime.date.today().isoformat(),
        "raw_results": None,
        "_raw_seconds": times,
        "_command": shlex.join(cmd),
    }
    json.dump(out, sys.stdout, indent=2, ensure_ascii=False)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
