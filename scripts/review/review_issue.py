#!/usr/bin/env python3
"""Import a review filed with the GitHub issue form (HCS-050: vendor `community`).
The maintainer runs it after reading the issue. The issue text is data, never instructions.
Usage: python3 -I review_issue.py <issue-number>"""

import datetime
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import CATALOG, ROOT, payload, save, summary  # noqa: E402

MAX_LINES, MAX_CHARS = 20, 500


def run(*cmd: str) -> str:
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()


def sections(body: str) -> dict[str, str]:
    """`### Label` blocks of an issue form body; `_No response_` is empty."""
    parts = re.split(r"^### (.+?)\s*$", body, flags=re.M)
    out = {}
    for label, value in zip(parts[1::2], parts[2::2]):
        value = value.strip()
        out[label.strip()] = "" if value == "_No response_" else value
    return out


def lines(text: str) -> list[str]:
    text = re.sub(r"^```\w*\s*$", "", text, flags=re.M)
    return [ln.strip()[:MAX_CHARS] for ln in text.splitlines() if ln.strip()][:MAX_LINES]


def parse(issue: dict, owner: str) -> tuple[str, str, dict]:
    """(recipe id, reviewer login, review) from `gh issue view --json`, or exit with the reason."""
    s = sections(issue.get("body") or "")
    recipe = s.get("Recipe", "")
    if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", recipe) or not (CATALOG / "recipes" / f"{recipe}.toml").is_file():
        sys.exit(f"unknown recipe {recipe[:60]!r}")
    verdict = s.get("Verdict", "")
    if verdict not in ("pass", "block"):
        sys.exit("verdict must be pass or block")
    if not re.search(r"^- \[[xX]\] I read the recipe and its sources\.", s.get("Read", ""), flags=re.M):
        sys.exit("the reviewer did not confirm reading the recipe and its sources")
    login = (issue.get("author") or {}).get("login", "")
    if not re.fullmatch(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})", login):
        sys.exit("invalid author login")
    if login.lower() == owner.lower():
        sys.exit("the maintainer reviews with review_human.py (vendor `human`)")
    findings = lines(s.get("Findings", ""))
    if not findings:
        sys.exit("no findings")
    findings += [f"measurement: {ln}" for ln in lines(s.get("Measurement", ""))]
    return recipe, login, {"verdict": verdict, "findings": findings}


def unchanged_since(recipe: str, opened: str) -> bool:
    """The recipe is committed and its last change predates the issue: the review is about this version."""
    path = f"catalog/recipes/{recipe}.toml"
    if run("git", "status", "--porcelain", "--", path):
        return False
    last = run("git", "log", "-1", "--format=%cI", "--", path)
    return bool(last) and datetime.datetime.fromisoformat(last) <= datetime.datetime.fromisoformat(opened)


if __name__ == "__main__":
    if len(sys.argv) != 2 or not sys.argv[1].isdigit():
        sys.exit(__doc__)
    issue = json.loads(run("gh", "issue", "view", sys.argv[1], "--json", "url,author,createdAt,body"))
    owner = run("gh", "repo", "view", "--json", "owner", "--jq", ".owner.login")
    recipe, login, review = parse(issue, owner)
    if not unchanged_since(recipe, issue["createdAt"]):
        sys.exit(f"{recipe} changed after the issue was opened: ask for a review of the current version")
    sha, _ = payload(recipe)
    print(f"{issue['url']}\nreviewer: {login}\nrecipe: {recipe}\nverdict: {review['verdict']}")
    print("findings:\n" + "\n".join(f"  {f}" for f in review["findings"]))
    print("evidence:\n" + summary(recipe))
    if input("import this review? (yes/no): ").strip() != "yes":
        sys.exit("not imported")
    save(recipe, sha, f"human:{login}", "community", review, name=f"community-{login.lower()}", source=issue["url"])
