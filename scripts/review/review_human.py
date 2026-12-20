#!/usr/bin/env python3
"""Maintainer review (HCS-050: vendor `human`). Shows the recipe and a summary of its evidence,
then asks for a verdict: a human review is only valid if the human read what they approve.
Usage: python3 -I review_human.py <recipe-id> <github-login>"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import CATALOG, payload, save  # noqa: E402


def summary(recipe_id: str) -> str:
    out = []
    for f in sorted((CATALOG / "evidence" / recipe_id / "bench").glob("*.json")):
        d = json.loads(f.read_text())
        c, v = d["comparison"]["recipe_vs_base"], d["variants"]
        out.append(f"  {f.name}: {v['base']['benchmark']['median_seconds']} s -> {v['recipe']['benchmark']['median_seconds']} s "
                   f"({c['delta_pct']:+} %, CI95 {c['ci95_s']} s, {'significant' if c['significant'] else 'NOT significant'})")
    rt = CATALOG / "evidence" / recipe_id / "roundtrip.json"
    if rt.is_file():
        for r in json.loads(rt.read_text()).get("fixtures", []):
            out.append(f"  fixture {r.get('fixture')}: {json.dumps({k: v for k, v in r.items() if k != 'fixture'})}")
    return "\n".join(out) or "  (no evidence)"


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    recipe_id, login = sys.argv[1:]
    sha, _ = payload(recipe_id)
    print((CATALOG / "recipes" / f"{recipe_id}.toml").read_text())
    print("Evidence:\n" + summary(recipe_id))
    print("\nCheck: is the change right for real projects? Are the limits and trade-offs honest? Do the sources say this?")
    verdict = input("verdict (pass/block): ").strip()
    if verdict not in ("pass", "block"):
        sys.exit("verdict must be pass or block")
    findings = []
    while (f := input("finding (empty to finish): ").strip()):
        findings.append(f)
    save(recipe_id, sha, f"human:{login}", "human", {"verdict": verdict, "findings": findings})
