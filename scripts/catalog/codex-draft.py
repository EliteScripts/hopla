#!/usr/bin/env python3
"""Ask Codex for recipe drafts from ONE official page, then keep only drafts the engine accepts.

Codex sees the page text we fetched (allowlisted URL) and nothing else: read-only sandbox, ephemeral
session. Drafts are untrusted: each must pass `validate` (HCS static), `check-sources` (quote on the
live page) and `check-apply` (roundtrip on fixtures) in a throwaway catalog before it is written to
catalog/drafts/. Nothing reaches catalog/recipes/ without the maintainer.

Manual maintainer tool. Not for automated pipelines (HCS-051).
Usage: python3 -I scripts/catalog/codex-draft.py <official-url> [--max N] [--model M]
"""
import argparse, json, os, pathlib, re, shutil, subprocess, sys, tempfile, tomllib, html

ROOT = pathlib.Path(__file__).resolve().parents[2]
CAT = ROOT / "catalog"

SCHEMA = {
    "type": "object", "additionalProperties": False, "required": ["recipes"],
    "properties": {"recipes": {"type": "array", "items": {
        "type": "object", "additionalProperties": False,
        "required": ["id", "title", "kind", "rustc", "requires", "detect", "apply", "verify", "bench_env", "scenarios", "quotes"],
        "properties": {
            "id": {"type": "string", "pattern": "^rust-[a-z0-9]+(-[a-z0-9]+)*$"},
            "title": {"type": "string", "maxLength": 72},
            "kind": {"enum": ["compilation", "development"]},
            "rustc": {"type": "string", "pattern": "^>=1\\.[0-9]+$"},
            "requires": {"type": "array", "items": {"type": "string"}},
            "detect": {"type": "array", "minItems": 1, "items": {
                "type": "object", "additionalProperties": False, "required": ["file", "key", "mode"],
                "properties": {"file": {"enum": ["Cargo.toml", ".cargo/config.toml"]},
                               "key": {"type": "string", "pattern": "^[A-Za-z0-9_-]+(\\.[A-Za-z0-9_-]+)*$"},
                               "mode": {"enum": ["missing", "present"]}}}},
            "apply": {"type": "array", "minItems": 1, "items": {
                "type": "object", "additionalProperties": False, "required": ["file", "key", "type", "value"],
                "properties": {"file": {"enum": ["Cargo.toml", ".cargo/config.toml"]},
                               "key": {"type": "string", "pattern": "^[A-Za-z0-9_-]+(\\.[A-Za-z0-9_-]+)*$"},
                               "type": {"enum": ["string", "bool", "int"]}, "value": {"type": "string"}}}},
            "verify": {"type": "array", "items": {"type": "string"}},
            "bench_env": {"type": "array", "items": {
                "type": "object", "additionalProperties": False, "required": ["name", "value"],
                "properties": {"name": {"type": "string", "pattern": "^[A-Z][A-Z0-9_]*$"}, "value": {"type": "string"}}}},
            "scenarios": {"type": "array", "items": {"enum": ["cold", "warm", "incremental", "ci"]}},
            "quotes": {"type": "array", "minItems": 1, "maxItems": 3, "items": {"type": "string", "minLength": 12}},
        }}}},
}

PROMPT = """Task: propose at most {max} HOPLA build-speed recipes for Rust/Cargo, using ONLY the page below.
Rules (SPEC.md HCS): every claim must be an exact substring of the page (quotes). Only edit Cargo.toml or
.cargo/config.toml with scalar values. detect must become false after apply. bench_env = Cargo env vars
that reproduce apply without editing files. verify = offline cargo commands. No prose, no savings figures.
Skip anything already covered by: {existing}. Return {{"recipes": []}} if nothing qualifies.

<page url="{url}">
{text}
</page>"""


def sh(*cmd, **kw):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, **kw)


def page_text(url):
    raw = sh("curl", "-sSfL", "--proto", "=https", "--max-time", "30", "-A", "hopla-catalog-check", url, check=True).stdout
    raw = re.sub(r"(?is)<(script|style|nav|footer|header)\b.*?</\1>", " ", raw)
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", raw))).strip()[:60000]


def to_toml(r, url):
    q = lambda s: json.dumps(s, ensure_ascii=False)

    def val(a):  # typed scalar; a mismatch rejects the draft
        v = a["value"]
        if a["type"] == "bool":
            if v not in ("true", "false"):
                raise ValueError(f"not a bool: {v!r}")
            return v
        return str(int(v)) if a["type"] == "int" else q(v)
    out = ["# drafted-by: codex. Untrusted until it passes every HCS gate.",
           "schema = 2", f"id = {q(r['id'])}", f"title = {q(r['title'])}", f"kind = {q(r['kind'])}",
           f"applies = {{ tool = \"cargo\", rustc = {q(r['rustc'])}, os = [\"linux\"] }}"]
    if r["requires"]:
        out.append("requires = [" + ", ".join(map(q, r["requires"])) + "]")
    for d in r["detect"]:
        out += ["", "[[detect]]", f"file = {q(d['file'])}", f"{d['mode']} = {q(d['key'])}"]
    for a in r["apply"]:
        out += ["", "[[apply]]", f"file = {q(a['file'])}", f"set = {{ {q(a['key'])} = {val(a)} }}"]
    out += ["", "[verify]", "run = [" + ", ".join(map(q, r["verify"] or ["cargo build --offline"])) + "]"]
    if r["bench_env"] and r["scenarios"]:
        env = ", ".join(f"{e['name']} = {q(e['value'])}" for e in r["bench_env"])
        out += ["", "[bench]", f"env = {{ {env} }}", "scenarios = [" + ", ".join(map(q, r["scenarios"])) + "]"]
    for qt in r["quotes"]:
        out += ["", "[[source]]", f"url = {q(url)}", f"quote = {q(qt)}"]
    return "\n".join(out) + "\n"


def gates(hopla, toml_text, rid):
    """Run validate, check-sources, check-apply in a throwaway catalog holding only this draft."""
    with tempfile.TemporaryDirectory() as t:
        tc = pathlib.Path(t)
        shutil.copy(CAT / "official-sources.toml", tc)
        shutil.copytree(CAT / "benchmarks", tc / "benchmarks")
        shutil.copytree(CAT / "fixtures", tc / "fixtures")
        (tc / "recipes").mkdir()
        (tc / "recipes" / f"{rid}.toml").write_text(toml_text)
        for step in (["validate"], ["check-sources"], ["check-apply"]):
            p = subprocess.run([hopla, "catalog", "--dir", str(tc), *step], capture_output=True, text=True)
            if p.returncode:
                return step[0], (p.stdout + p.stderr).strip().splitlines()[-3:]
    return None, []


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url"); ap.add_argument("--max", type=int, default=3); ap.add_argument("--model")
    a = ap.parse_args()
    prefixes = tomllib.loads((CAT / "official-sources.toml").read_text())["prefixes"]
    if not any(a.url == p.rstrip("/") or a.url.startswith(p if p.endswith("/") else p + "/") for p in prefixes):
        sys.exit(f"HCS-010: {a.url} is not on the official allowlist")
    sh("cargo", "build", "-q", "--locked", check=True)
    hopla = str(pathlib.Path(json.loads(sh("cargo", "metadata", "--no-deps", "--format-version", "1", check=True).stdout)["target_directory"]) / "debug/hopla")
    existing = ", ".join(sorted(f.stem for f in (CAT / "recipes").glob("*.toml")))

    with tempfile.TemporaryDirectory() as t:
        tp = pathlib.Path(t)
        (tp / "schema.json").write_text(json.dumps(SCHEMA))
        prompt = PROMPT.format(max=a.max, existing=existing, url=a.url, text=page_text(a.url))
        cmd = ["codex", "exec", "-c", "model_reasoning_effort=\"high\"", "--sandbox", "read-only", "--ephemeral", "--skip-git-repo-check", "-C", t,
               "--output-schema", str(tp / "schema.json"), "-o", str(tp / "out.json"), "-"]
        if a.model:
            cmd[4:4] = ["-m", a.model]
        p = subprocess.run(cmd, input=prompt, capture_output=True, text=True, timeout=900)
        if p.returncode or not (tp / "out.json").is_file():
            sys.exit("codex failed:\n" + "\n".join((p.stderr or p.stdout).splitlines()[-10:]))
        drafts = json.loads((tp / "out.json").read_text())["recipes"]

    dst = CAT / "drafts"
    kept = 0
    for r in drafts:
        rid = r["id"]
        if (CAT / "recipes" / f"{rid}.toml").exists():
            print(f"skip {rid}: already in catalog"); continue
        try:
            text = to_toml(r, a.url)
        except ValueError as e:
            print(f"✕ {rid}: rejected: {e}"); continue
        failed, why = gates(hopla, text, rid)
        if failed:
            print(f"✕ {rid}: rejected by {failed}: {' | '.join(why)}"); continue
        dst.mkdir(exist_ok=True)
        (dst / f"{rid}.toml").write_text(text)
        kept += 1
        print(f"✓ {rid}: passed validate, check-sources, check-apply -> catalog/drafts/{rid}.toml")
    print(f"{kept}/{len(drafts)} draft(s) kept")


if __name__ == "__main__":
    main()
