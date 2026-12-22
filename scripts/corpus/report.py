#!/usr/bin/env python3
"""Markdown summary of a corpus run (.github/workflows/corpus.yml). Standard library only.

  report.py RUNS_DIR  -> table on stdout; exit 1 if any project has an anomaly
Each RUNS_DIR/<artifact>/ holds project.txt, applicable.txt, notes.txt, anomalies.txt (scripts/corpus/check.sh).
"""
import pathlib, sys


def lines(p):
    return [l for l in p.read_text().splitlines() if l.strip()] if p.is_file() else []


rows, bad, missing = [], 0, []
for d in sorted(p for p in pathlib.Path(sys.argv[1]).iterdir() if p.is_dir()):
    name = (lines(d / "project.txt") or [d.name])[0]
    if not (d / "anomalies.txt").is_file():
        missing.append(name)
        continue
    an, notes = lines(d / "anomalies.txt"), lines(d / "notes.txt")
    bad += bool(an)
    rows.append((name, ", ".join(lines(d / "applicable.txt")) or "none", "<br>".join(an) or "none", "<br>".join(notes)))

print(f"## Corpus: {len(rows)} projects checked, {bad} with anomalies\n")
print("| Project | Recipes that apply | Anomalies | Notes |\n|---|---|---|---|")
for r in rows:
    print("| " + " | ".join(x.replace("|", "\\|") for x in r) + " |")
if missing:
    print(f"\nNo result (job failed before the check finished): {', '.join(missing)}")
sys.exit(1 if bad or missing else 0)
