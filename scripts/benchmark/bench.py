#!/usr/bin/env python3
"""Interleaved A/B build benchmark (SPEC.md HCS-040/041).

Each variant is a set of environment variables, so a recipe is measured
without editing the project (e.g. CARGO_PROFILE_DEV_DEBUG=line-tables-only).
Runs alternate A B, B A, ... to cancel thermal drift and background load.
Each variant gets its own CARGO_TARGET_DIR: --cold never touches a shared
target-dir.

Output: JSON with raw runs per variant and, for each variant, the difference
of medians against the base with a 95% bootstrap interval.

Standard library only. Run with `python3 -I`.

Cold build, 5 pairs:
  python3 -I scripts/benchmark/bench.py --scenario cold --project ripgrep@16.0.0 \\
      --cwd ~/.cache/hopla/refs/ripgrep@16.0.0 --runs 5 --cold \\
      --variant base --variant 'recipe=CARGO_PROFILE_DEV_DEBUG=line-tables-only' \\
      --out out.json -- cargo build --offline
A/A noise test (difference must not be significant):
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

# Variables that change a build result: always recorded.
TRACKED_ENV = ("RUSTFLAGS", "RUSTC_WRAPPER", "CARGO_INCREMENTAL", "CARGO_BUILD_JOBS", "SCCACHE_DIR")


def first_line(cmd: list[str], cwd: str | None = None) -> str:
    try:
        return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, check=True).stdout.strip().splitlines()[0]
    except (OSError, subprocess.CalledProcessError, IndexError):
        return "unknown"


def read(path: str) -> str:
    try:
        return Path(path).read_text(encoding="utf-8").strip()
    except OSError:
        return "unknown"


def cpu_model() -> str:
    for line in read("/proc/cpuinfo").splitlines():
        if line.startswith("model name"):
            return line.split(":", 1)[1].strip()
    return platform.processor() or "unknown"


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
    """Wall time, peak RSS (MB) of the process and its waited children, exit code."""
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, cwd=cwd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, status, ru = os.wait4(p.pid, 0)
    dt = time.perf_counter() - t0
    p.returncode = os.waitstatus_to_exitcode(status)
    return dt, ru.ru_maxrss / 1024, p.returncode


def bootstrap_ci(a: list[float], b: list[float], n: int = 10000, seed: int = 0) -> tuple[float, float]:
    """95% CI of median(b) - median(a). Fixed seed: reproducible."""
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


def warn_noisy_machine() -> None:
    """Warn (never refuse) when the machine adds noise: the fingerprint records both anyway."""
    gov = read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    if gov not in ("unknown", "performance"):
        print(f"bench.py: warning: CPU governor is {gov}, not performance: timings are slower and noisier "
              "(sudo cpupower frequency-set -g performance)", file=sys.stderr)
    load, cpus = os.getloadavg()[0], os.cpu_count() or 1
    if load > cpus / 2:
        print(f"bench.py: warning: load average {load:.1f} on {cpus} CPUs: close other programs "
              "(browser, IDE indexing) for reliable timings", file=sys.stderr)


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--scenario", required=True, choices=["cold", "warm", "incremental", "ci"])
    p.add_argument("--project", required=True, help="reference project, e.g. ripgrep@16.0.0")
    p.add_argument("--runs", type=int, default=5, help="runs per variant (>= 5 for HCS-040)")
    p.add_argument("--variant", action="append", required=True, help="NAME or NAME=VAR=val[,VAR=val]; the first is the base")
    p.add_argument("--variant-config", action="append", default=[],
                   help="NAME=KEY=LITERAL: cargo setting with no env var, passed as `--config` to that variant only "
                        "(KEY is a recipe key path, `*` after `package` is quoted for Cargo)")
    p.add_argument("--cold", action="store_true", help="empty the variant's dedicated target-dir before each run")
    p.add_argument("--prepare", help="untimed command before each run (e.g. 'touch src/main.rs')")
    p.add_argument("--warmup", type=int, default=1, help="uncounted runs per variant (fills caches)")
    p.add_argument("--target-root", default=os.path.expanduser("~/.cache/hopla/bench-target"))
    p.add_argument("--cwd", default=".")
    p.add_argument("--copy-to", help="copy --cwd here first (without target/ and .git/) and build the copy; needed when --prepare edits a read-only source")
    p.add_argument("--out", help="output JSON file (default: stdout)")
    p.add_argument("--record-as", help="path stored in raw_results (default: --out)")
    p.add_argument("cmd", nargs=argparse.REMAINDER, help="-- command to measure")
    a = p.parse_args()
    cmd = a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd
    if not cmd:
        p.error("missing command after --")
    if a.runs < 1:
        p.error("--runs must be >= 1")
    variants = [parse_variant(v) for v in a.variant]
    configs = {n: {} for n, _ in variants}
    for spec in a.variant_config:
        name, k, lit = (spec.split("=", 2) + ["", ""])[:3]
        if name not in configs or not k.startswith("profile.") or not lit:
            raise SystemExit(f"--variant-config invalide « {spec} » : attendu NOM=profile.cle=litteral")
        configs[name][k] = lit
    cargo_key = lambda k: ".".join('"*"' if x == "*" else x for x in k.split("."))
    cmds = {n: cmd + [x for k, v in sorted(c.items()) for x in ("--config", f"{cargo_key(k)}={v}")]
            for n, c in configs.items()}
    if len({n for n, _ in variants}) != len(variants):
        p.error("duplicate variant names")
    cwd = str(Path(a.cwd).expanduser().resolve())
    if a.copy_to:
        dst = Path(a.copy_to).expanduser()
        shutil.rmtree(dst, ignore_errors=True)
        shutil.copytree(cwd, dst, ignore=shutil.ignore_patterns("target", ".git"), symlinks=True)
        cwd = str(dst.resolve())

    base_env = os.environ.copy()
    # The env var overrides build.target-dir: a shared target is never touched.
    targets = {n: Path(a.target_root).expanduser() / a.project / n for n, _ in variants}
    envs = {n: {**base_env, **e, "CARGO_TARGET_DIR": str(targets[n])} for n, e in variants}

    def one(name: str) -> tuple[float, float]:
        if a.cold:
            shutil.rmtree(targets[name], ignore_errors=True)
        if a.prepare:
            subprocess.run(shlex.split(a.prepare), cwd=cwd, env=envs[name], check=True, stdout=subprocess.DEVNULL)
        dt, rss, code = run_measured(cmds[name], cwd, envs[name])
        if code != 0:
            # An optimization that breaks the build is not an optimization.
            raise SystemExit(f"variant {name} failed (exit {code}): series invalid")
        return dt, rss

    warn_noisy_machine()
    for name, _ in variants:
        for _ in range(a.warmup):
            one(name)
    times = {n: [] for n, _ in variants}
    rss = {n: [] for n, _ in variants}
    load_start = os.getloadavg()[0]
    for i in range(a.runs):
        # Alternate order each round so no variant is favored.
        order = variants if i % 2 == 0 else list(reversed(variants))
        for name, _ in order:
            dt, r = one(name)
            times[name].append(round(dt, 3))
            rss[name].append(round(r, 1))
            print(f"run {i + 1}/{a.runs} {name}: {dt:.3f} s", file=sys.stderr)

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
                "raw_results": a.record_as or a.out,
            },
            "env": extra,
            "config": configs[name],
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
            # Significant only if the interval excludes zero.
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
            "project_commit": os.environ.get("HOPLA_PROJECT_COMMIT") or first_line(["git", "rev-parse", "HEAD"], cwd),
            "cargo_lock_sha256": sha256_file(Path(cwd) / "Cargo.lock"),
            "hopla_commit": os.environ.get("HOPLA_COMMIT") or first_line(["git", "rev-parse", "HEAD"], str(Path(__file__).resolve().parent)),
            # HCS-041: declared by run-isolated.sh AND checked here (container marker, loopback only).
            "isolated": os.environ.get("HOPLA_ISOLATED") == "1" and Path("/.dockerenv").exists() and sorted(os.listdir("/sys/class/net")) == ["lo"],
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
        print(f"wrote {a.out}", file=sys.stderr)
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
