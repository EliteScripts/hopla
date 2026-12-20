#!/usr/bin/env python3
"""Claude review (HCS-050). Needs ANTHROPIC_API_KEY of an account with a spending limit set in the Console (HCS-051).
Usage: .venv/bin/python -I review_anthropic.py <recipe-id>"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import anthropic  # noqa: E402

from common import SCHEMA, SYSTEM, payload, save  # noqa: E402

MODEL = os.environ.get("HOPLA_REVIEW_ANTHROPIC_MODEL", "claude-opus-5-5")


def main(recipe_id: str) -> None:
    if not os.environ.get("ANTHROPIC_API_KEY"):
        raise SystemExit("ANTHROPIC_API_KEY required (API key with spending cap; never a personal subscription)")
    sha, user = payload(recipe_id)
    client = anthropic.Anthropic()
    response = client.beta.messages.create(
        model=MODEL,
        max_tokens=16000,
        system=SYSTEM,
        messages=[{"role": "user", "content": user}],
        thinking={"type": "adaptive"},
        output_config={"effort": "high", "format": {"type": "json_schema", "schema": SCHEMA}},
        betas=["server-side-fallback-2026-07-01"],
        fallbacks="default",
    )
    if response.stop_reason == "refusal":
        raise SystemExit(f"refused ({response.stop_details}): no review recorded")
    if response.stop_reason == "max_tokens":
        raise SystemExit("truncated: no review recorded")
    text = next(b.text for b in response.content if b.type == "text")
    save(recipe_id, sha, f"model:anthropic/{response.model}", "anthropic", json.loads(text))


if __name__ == "__main__":
    main(sys.argv[1])
