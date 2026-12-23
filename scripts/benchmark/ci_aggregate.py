#!/usr/bin/env python3
"""Helpers for .github/workflows/bench-ci.yml (HCS-043). Standard library only.

  resolve PROJECT      -> repo=<url> / commit=<sha> lines for $GITHUB_OUTPUT
  record PROJECT_DIR   -> one run as JSON (reads T0, T1, VARIANT, RUN, CACHE_HIT, PROJECT, RECIPE,
                          INSTALL_TOOL from env)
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


# Per tool: lockfile, measured command, version commands, output dir.
TOOLS = {
    "cargo": ("Cargo.lock", "cargo build --locked", {"rustc": ["rustc", "-V"], "cargo": ["cargo", "-V"]}, "target"),
}


# Recipes measured without a warm-up job (nothing to fill): bench-ci.yml, bench-ci-nextest.yml.
NO_WARMUP = ("rust-ci-incremental-off", "rust-ci-install-action", "rust-ci-nextest", "rust-ci-debuginfo-line-tables")


def record(proj):
    t1 = float(os.environ["T1"]) if os.environ.get("T1") else time.time()
    p = ref(os.environ["PROJECT"])
    tool = p.get("tool", "cargo")
    lockname, _, versions, out = TOOLS[tool]
    lock = pathlib.Path(proj, lockname)
    # HCS-033: the installed tool's version joins the versions every run must agree on.
    install = os.environ.get("INSTALL_TOOL")
    if os.environ.get("VERSIONS"):
        found = json.loads(os.environ["VERSIONS"])
    else:
        found = {k: first_line(*c) for k, c in versions.items()}
    if install:
        found[install] = first_line("cargo", install.removeprefix("cargo-"), "--version") if install.startswith("cargo-") \
            else first_line(install, "--version")
    command = os.environ.get("COMMAND") or (f"cargo install {install} --locked" if install else TOOLS[tool][1])
    print(json.dumps({
        "variant": os.environ["VARIANT"], "run": int(os.environ["RUN"]),
        "seconds": round(t1 - float(os.environ["T0"]), 3),
        "cache_hit": os.environ.get("CACHE_HIT") or None,
        "target_mb": dir_mb(pathlib.Path(proj, out)),
        "project": os.environ["PROJECT"], "recipe": os.environ["RECIPE"], "tool": tool,
        "project_commit": first_line("git", "rev-parse", "HEAD", cwd=proj),
        "lock_sha256": hashlib.sha256(lock.read_bytes()).hexdigest() if lock.is_file() else None,
        # A Docker build runs its own toolchain: the workflow passes the image's versions instead.
        "versions": found,
        "command": command,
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
    for k, f in [("project", None), ("recipe", None), ("command", None), ("project_commit", None), ("lock_sha256", None),
                 ("tool versions", lambda r: json.dumps(r["versions"], sort_keys=True)),
                 ("runner image", lambda r: r["runner"]["image"]), ("vCPU count", lambda r: r["runner"]["nproc"])]:
        if len({(f or (lambda r: r[k]))(r) for r in runs}) != 1:
            sys.exit(f"runs disagree on {k}: rerun the workflow")
    date = datetime.date.today().isoformat()
    lockname, command = TOOLS[first["tool"]][0], first["command"]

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
                                **first["versions"]},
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
            "command": command, "cold": False, "prepare": None, "recipe": first["recipe"],
            "warmup": 0 if first["recipe"] in NO_WARMUP else 1,
            "interleaved": True,  # HCS-043: base and recipe jobs run concurrently in one workflow run
            "isolated": True, "isolation": "github-hosted",
            "project_commit": first["project_commit"], "lockfile": lockname, "lock_sha256": first["lock_sha256"],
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
        if "edit" in p:  # one-literal source change used by the Docker scenario
            print(f"edit_file={p['edit']['file']}\nedit_anchor={p['edit']['anchor']}")
    elif cmd == "record":
        record(arg)
    elif cmd == "aggregate":
        aggregate(arg)
    else:
        sys.exit(__doc__)
