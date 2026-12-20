#!/usr/bin/env python3
"""Incremental-build edit: change one string literal in a reachable function (rustc-perf style).

Usage: edit.py FILE ANCHOR   ANCHOR = text right after the literal's opening quote; must match once.
Each call bumps a counter inside the literal, so the content really changes and rustc must recompile.
"""
import pathlib, re, sys

path, anchor = pathlib.Path(sys.argv[1]), sys.argv[2]
src = path.read_text()
pat = re.compile(r'"(?:\[hopla (\d+)\] )?' + re.escape(anchor))
hits = pat.findall(src)
if len(hits) != 1:
    sys.exit(f"edit.py: anchor must match exactly once in {path}, found {len(hits)}")
n = int(hits[0] or 0) + 1
path.write_text(pat.sub(lambda m: f'"[hopla {n}] ' + anchor, src))
