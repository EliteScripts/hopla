#!/usr/bin/env python3
"""HOPLA lab: local work queue for the catalog. Shows done / to do and runs the benchmark queue.

Localhost only. POST needs the per-start token embedded in the page, and the Host header must be
the loopback address: other websites cannot drive this server (CSRF, DNS rebinding).
Run: python3 -I scripts/lab/server.py   (PORT env, default 8091)
Terminal only, no browser: python3 -I scripts/lab/server.py go [--wait-quiet]
"""
import collections, datetime, http.server, json, os, pathlib, secrets, signal, subprocess, threading, time, tomllib, urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
CAT = ROOT / "catalog"
PORT = int(os.environ.get("PORT", "8091"))
TOKEN = secrets.token_urlsafe(24)
HOSTS = {f"127.0.0.1:{PORT}", f"localhost:{PORT}"}
REFS = pathlib.Path(os.environ.get("HOPLA_REFS_DIR", pathlib.Path.home() / ".cache/hopla/refs"))
SUPPORTED = {"cold", "incremental"}                      # scenarios run-isolated.sh can measure today
# Tools in the bench image: the pinned base plus scripts/benchmark/tools.lock (sha256-checked).
IMAGE_TOOLS = {"cargo", "rustc"} | {
    l.split()[0] for l in (ROOT / "scripts/benchmark/tools.lock").read_text().splitlines() if l.strip() and not l.startswith("#")}
CI_WORKFLOWS = {"cargo": "bench-ci.yml"}  # HCS-043 workflow per tool
LICENSES = {"MIT", "Apache-2.0", "Unlicense", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib"}
STALE_DAYS = 365


def sh(*cmd, **kw):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, **kw)


def hopla_bin():
    sh("cargo", "build", "-q", "--locked", check=True)
    meta = json.loads(sh("cargo", "metadata", "--no-deps", "--format-version", "1", check=True).stdout)
    return str(pathlib.Path(meta["target_directory"]) / "debug" / "hopla")


HOPLA = hopla_bin()


def projects():
    return [dict(p, key=f"{p['name']}@{p['tag']}") for p in json.loads((CAT / "benchmarks/reference-projects.json").read_text())["projects"]]


# ---- reference project health (network, cached) ----
_health, _health_at = {}, 0.0


def github(repo):
    slug = repo.removeprefix("https://github.com/")
    req = urllib.request.Request(f"https://api.github.com/repos/{slug}", headers={"User-Agent": "hopla-lab", "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=15) as r:
        return json.load(r)


def health():
    global _health, _health_at
    if time.time() - _health_at < 600:
        return _health
    out = {}
    for p in projects():
        d, checks = REFS / p["key"], []
        head = sh("git", "-C", str(d), "rev-parse", "HEAD").stdout.strip() if (d / ".git").is_dir() else ""
        checks.append(["pinned commit", head == p["commit"], head[:12] or "not fetched"])
        lock = p.get("lockfile", "Cargo.lock")
        checks.append([f"{lock} committed", (d / lock).is_file(), ""])
        checks.append(["permissive license", p["license"] in LICENSES, p["license"]])
        try:
            g = github(p["repo"])
            age = (datetime.datetime.now(datetime.UTC) - datetime.datetime.fromisoformat(g["pushed_at"])).days
            checks.append(["not archived", not g["archived"], ""])
            checks.append([f"active (< {STALE_DAYS} days)", age < STALE_DAYS, f"last push {age} days ago"])
            checks.append(["widely used", g["stargazers_count"] >= 1000, f"{g['stargazers_count']} stars"])
        except Exception as e:  # network down: say so, never assume healthy
            checks.append(["GitHub metadata", False, type(e).__name__])
        out[p["key"]] = {"repo": p["repo"], "checks": checks, "ok": all(c[1] for c in checks)}
    _health, _health_at = out, time.time()
    return out


# ---- work list ----
def recipes():
    for f in sorted((CAT / "recipes").glob("*.toml")):
        yield tomllib.loads(f.read_text())


def bench_items():
    items = []
    for r in recipes():
        b = r.get("bench") or {}
        missing_tools = sorted(set(r.get("requires", [])) - IMAGE_TOOLS)
        tool = r.get("applies", {}).get("tool", "cargo")
        for p in (p for p in projects() if p.get("tool", "cargo") == tool):
            for sc in b.get("scenarios", []):
                ev = CAT / "evidence" / r["id"] / "bench" / f"{p['key']}-{sc}.json"
                it = {"recipe": r["id"], "project": p["key"], "scenario": sc}
                if missing_tools:
                    it.update(state="blocked", why="bench image lacks " + ", ".join(missing_tools))
                elif sc == "ci" and not ev.is_file() and tool not in CI_WORKFLOWS:
                    it.update(state="blocked", why=f"no CI bench workflow for {tool} yet")
                elif sc == "ci" and not ev.is_file():
                    it.update(state="github", why=f"on GitHub: gh workflow run {CI_WORKFLOWS[tool]} -f project={p['key']}, then scripts/benchmark/ci_import.sh <run-id>")
                elif sc not in SUPPORTED and sc != "ci":
                    it.update(state="blocked", why=f"scenario '{sc}' not supported by run-isolated.sh yet")
                elif not ev.is_file():
                    it.update(state="todo", why="not measured")
                else:
                    c = json.loads(ev.read_text())["comparison"]["recipe_vs_base"]
                    pct = f"{c['delta_pct']:+.1f}%, CI95 [{c['ci95_s'][0]}, {c['ci95_s'][1]}] s"
                    # A finished measurement is never queued again: re-running until a series turns
                    # significant would manufacture false gains.
                    it.update(state="done", why="proven " + pct) if c["significant"] and c["delta_pct"] < 0 \
                        else it.update(state="measured", why="measured, no significant gain: " + pct)
                items.append(it)
    return items


def machine():
    gov = pathlib.Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    load = os.getloadavg()[0]
    image = (ROOT / "scripts/benchmark/image.lock").read_text().strip()
    docker = sh("docker", "image", "inspect", image).returncode == 0
    g = gov.read_text().strip() if gov.exists() else "unknown"
    return {"governor": g, "load": round(load, 2), "nproc": os.cpu_count(), "image": docker,
            "quiet": load < 1.0 and g == "performance"}


# ---- job runner: one queue at a time ----
class Job:
    def __init__(self):
        self.lock, self.log = threading.Lock(), collections.deque(maxlen=500)
        self.running, self.current, self.proc, self.stop, self.done = False, None, None, False, []
        self.echo = False

    def say(self, line):
        self.log.append(time.strftime("%H:%M:%S ") + line.rstrip())
        if self.echo:
            print(self.log[-1], flush=True)

    def run_cmd(self, *cmd):
        self.proc = subprocess.Popen(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
        for line in self.proc.stdout:
            self.say(line)
        return self.proc.wait()

    def start(self):
        with self.lock:
            if self.running:
                return False
            self.running, self.stop, self.done = True, False, []
        threading.Thread(target=self._go, daemon=True).start()
        return True

    def _go(self):
        try:
            todo = [i for i in bench_items() if i["state"] == "todo"]
            bad = [k for k, h in health().items() if not h["ok"]]
            if any(not (REFS / p["key"] / ".git").is_dir() for p in projects()):
                self.say("fetching reference projects")
                self.run_cmd("bash", "scripts/benchmark/fetch-refs.sh")
            self.say(f"{len(todo)} benchmark(s) to run" + (f"; skipping unhealthy: {', '.join(bad)}" if bad else ""))
            for i in todo:
                if self.stop:
                    self.say("stopped")
                    break
                if i["project"] in bad:
                    continue
                self.current = i
                self.say(f"▶ {i['recipe']} on {i['project']} ({i['scenario']})")
                code = self.run_cmd("bash", "scripts/benchmark/run-isolated.sh", i["recipe"], i["project"], i["scenario"])
                self.done.append(dict(i, exit=code))
                self.say(f"■ exit {code}")
            self.current = None
            self.run_cmd("python3", "-I", "scripts/site/build.py")
            self.run_cmd(HOPLA, "catalog", "status")
        except Exception as e:
            self.say(f"error: {e!r}")
        finally:
            self.running, self.current, self.proc = False, None, None

    def cancel(self):
        self.stop = True
        if self.proc and self.proc.poll() is None:
            os.killpg(self.proc.pid, signal.SIGTERM)
        # Killing the docker client does not always stop the container: remove ours by label.
        ids = sh("docker", "ps", "-q", "--filter", "label=hopla-bench=1").stdout.split()
        if ids:
            sh("docker", "rm", "-f", *ids)


JOB = Job()


def state():
    st = json.loads(sh(HOPLA, "catalog", "status", "--json", check=True).stdout)
    items = bench_items()
    return {
        "recipes": st, "verified": sum(r["status"] == "verified" for r in st), "total": len(st),
        "bench": items, "health": health(), "machine": machine(),
        "drafts": sorted(f.stem for f in (CAT / "drafts").glob("*.toml")),
        "job": {"running": JOB.running, "current": JOB.current, "log": list(JOB.log)[-200:]},
    }


class H(http.server.BaseHTTPRequestHandler):
    def _ok_host(self):
        return self.headers.get("Host") in HOSTS

    def _send(self, code, body, ctype="application/json"):
        b = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'")
        self.end_headers()
        self.wfile.write(b)

    def do_GET(self):
        if not self._ok_host():
            return self._send(403, {"error": "bad host"})
        static = {"/": ("index.html", "text/html; charset=utf-8"), "/lab.js": ("lab.js", "text/javascript"), "/lab.css": ("lab.css", "text/css")}
        if self.path in static:
            name, ctype = static[self.path]
            body = (ROOT / "scripts/lab" / name).read_bytes()
            return self._send(200, body.replace(b"%TOKEN%", TOKEN.encode()) if name == "index.html" else body, ctype)
        if self.path == "/api/state":
            return self._send(200, state())
        self._send(404, {"error": "not found"})

    def do_POST(self):
        origin = self.headers.get("Origin")
        if not self._ok_host() or self.headers.get("X-Hopla-Token") != TOKEN or (origin and origin.removeprefix("http://") not in HOSTS):
            return self._send(403, {"error": "forbidden"})
        if self.path == "/api/go":
            return self._send(200, {"started": JOB.start()})
        if self.path == "/api/stop":
            JOB.cancel()
            return self._send(200, {"stopping": True})
        self._send(404, {"error": "not found"})

    def log_message(self, *a):
        pass


def cli_go(wait_quiet):
    """Same queue as the Go button, in the terminal. Ctrl-C stops the current benchmark."""
    m = machine()
    print(f"governor {m['governor']}, load {m['load']}, {m['nproc']} CPUs")
    if wait_quiet:
        while os.getloadavg()[0] >= 1.0:
            print(f"waiting for load < 1.0 (now {os.getloadavg()[0]:.2f})", flush=True)
            time.sleep(30)
    elif not m["quiet"]:
        print("warning: machine not quiet, results may not be significant")
    JOB.echo, JOB.running = True, True
    try:
        JOB._go()
    except KeyboardInterrupt:
        JOB.cancel()
        print("stopped")


if __name__ == "__main__":
    import sys
    if sys.argv[1:2] == ["go"]:
        sys.exit(cli_go("--wait-quiet" in sys.argv))
    print(f"HOPLA lab: http://127.0.0.1:{PORT}/")
    http.server.ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
