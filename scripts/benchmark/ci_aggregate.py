#!/usr/bin/env python3
"""Helpers for .github/workflows/bench-ci.yml (HCS-043). Standard library only.

  resolve PROJECT      -> repo=<url> / commit=<sha> lines for $GITHUB_OUTPUT
  record PROJECT_DIR   -> one run as JSON (reads T0, VARIANT, RUN, CACHE_HIT, PROJECT from env)
  aggregate RUNS_DIR   -> evidence JSON in bench.py's format
"""
import datetime, hashlib, importlib.util, json, os, pathlib, platform, statistics, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
REFS = HERE.parents[1] / "catalog" / "benchmarks" / "reference-projects.json"


def ref(project):
    name, tag = project.split("@", 1)
    for p in json.loads(REFS.read_text())["projects"]:
        if p["name"] == name and p["tag"] == tag:
            return p
    sys.exit(f"{project} is not a reference project")


def first_line(*cmd, cwd=None):
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, check=True).stdout.splitlines()[0]


def dir_mb(path):
    p = pathlib.Path(path)
    return round(sum(f.stat().st_size for f in p.rglob("*") if f.is_file() and not f.is_symlink()) / 2**20, 1) if p.is_dir() else None


def record(proj):
    t1 = time.time()
    lock = pathlib.Path(proj, "Cargo.lock")
    print(json.dumps({
        "variant": os.environ["VARIANT"], "run": int(os.environ["RUN"]),
        "seconds": round(t1 - float(os.environ["T0"]), 3),
        "cache_hit": os.environ.get("CACHE_HIT") or None,
        "target_mb": dir_mb(pathlib.Path(proj, "target")),
        "project": os.environ["PROJECT"],
        "project_commit": first_line("git", "rev-parse", "HEAD", cwd=proj),
        "cargo_lock_sha256": hashlib.sha256(lock.read_bytes()).hexdigest() if lock.is_file() else None,
        "rustc": first_line("rustc", "-V"), "cargo": first_line("cargo", "-V"),
        "runner": {"os": platform.platform(), "nproc": os.cpu_count(),
                   "image": f"{os.environ.get('ImageOS', '?')} {os.environ.get('ImageVersion', '?')}"},
        "hopla_commit": os.environ.get("GITHUB_SHA"),
        "workflow_run": f"{os.environ.get('GITHUB_SERVER_URL')}/{os.environ.get('GITHUB_REPOSITORY')}/actions/runs/{os.environ.get('GITHUB_RUN_ID')}",
    }, indent=1))


def aggregate(runs_dir):
    spec = importlib.util.spec_from_file_location("bench", HERE / "bench.py")
    bench = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(bench)
    runs = [json.loads(f.read_text()) for f in sorted(pathlib.Path(runs_dir).rglob("run.json"))]
    by = {v: sorted((r for r in runs if r["variant"] == v), key=lambda r: r["run"]) for v in ("base", "recipe")}
    if not by["base"] or not by["recipe"]:
        sys.exit("need runs for both variants")
    first = runs[0]
    # One project, commit and lockfile across every job, or the comparison is meaningless.
    # Same runner image and vCPU count too: a mixed fleet would bias base vs recipe. Rerun if not.
    for k, f in [("project", None), ("project_commit", None), ("cargo_lock_sha256", None), ("rustc", None),
                 ("runner image", lambda r: r["runner"]["image"]), ("vCPU count", lambda r: r["runner"]["nproc"])]:
        if len({(f or (lambda r: r[k]))(r) for r in runs}) != 1:
            sys.exit(f"runs disagree on {k}: rerun the workflow")
    date = datetime.date.today().isoformat()

    def variant(v, env):
        rs = by[v]
        secs = [r["seconds"] for r in rs]
        tgt = [r["target_mb"] for r in rs if r["target_mb"] is not None]
        return {
            "benchmark": {
                "scenario": "ci", "project": first["project"], "runs": len(rs),
                "median_seconds": round(statistics.median(secs), 3), "peak_rss_mb": None,
                "target_size_mb": round(statistics.median(tgt), 1) if tgt else None,
                "environment": {"os": rs[0]["runner"]["os"], "cpu": f"GitHub-hosted runner, {rs[0]['runner']['nproc']} vCPU",
                                "rustc": first["rustc"], "cargo": first["cargo"]},
                "date": date, "raw_results": None,
            },
            "env": env, "raw_seconds": secs, "cache_hit": [r["cache_hit"] for r in rs],
        }

    b, r = [x["seconds"] for x in by["base"]], [x["seconds"] for x in by["recipe"]]
    lo, hi = bench.bootstrap_ci(b, r)
    mb, mr = statistics.median(b), statistics.median(r)
    print(json.dumps({
        "variants": {"base": variant("base", {}), "recipe": variant("recipe", {})},
        "comparison": {"recipe_vs_base": {
            "delta_median_s": round(mr - mb, 3), "delta_pct": round(100 * (mr - mb) / mb, 1),
            "ci95_s": [round(lo, 3), round(hi, 3)], "significant": lo > 0 or hi < 0}},
        "fingerprint": {
            "command": "cargo build --locked", "cold": False, "prepare": None, "warmup": 1,
            "interleaved": True,  # HCS-043: base and recipe jobs run concurrently in one workflow run
            "isolated": True, "isolation": "github-hosted",
            "project_commit": first["project_commit"], "cargo_lock_sha256": first["cargo_lock_sha256"],
            "hopla_commit": first["hopla_commit"], "workflow_run": first["workflow_run"],
            "runner_images": sorted({x["runner"]["image"] for x in runs}),
            "nproc": first["runner"]["nproc"], "governor": None, "loadavg_start": None, "tracked_env": {},
        },
    }, indent=1, sort_keys=True))


if __name__ == "__main__":
    cmd, arg = sys.argv[1], sys.argv[2]
    if cmd == "resolve":
        p = ref(arg)
        print(f"repo={p['repo'].removeprefix('https://github.com/')}\ncommit={p['commit']}")
    elif cmd == "record":
        record(arg)
    elif cmd == "aggregate":
        aggregate(arg)
    else:
        sys.exit(__doc__)
