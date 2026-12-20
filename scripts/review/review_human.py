#!/usr/bin/env python3
"""Maintainer review (HCS-050: vendor `human`).
Usage: python3 -I review_human.py <recipe-id> <github-login> pass|block [finding ...]"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import payload, save  # noqa: E402

if __name__ == "__main__":
    recipe_id, login, verdict, *findings = sys.argv[1:]
    sha, _ = payload(recipe_id)
    save(recipe_id, sha, f"human:{login}", "human", {"verdict": verdict, "findings": findings})
