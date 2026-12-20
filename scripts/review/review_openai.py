#!/usr/bin/env python3
"""OpenAI review (HCS-050). Needs OPENAI_API_KEY with a project budget limit (HCS-051) and HOPLA_REVIEW_OPENAI_MODEL
(the model id is not defaulted on purpose: pick it from the OpenAI model list).
Usage: .venv/bin/python -I review_openai.py <recipe-id>"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import openai  # noqa: E402

from common import SYSTEM, payload, save  # noqa: E402


def main(recipe_id: str) -> None:
    model = os.environ.get("HOPLA_REVIEW_OPENAI_MODEL")
    if not os.environ.get("OPENAI_API_KEY") or not model:
        raise SystemExit("OPENAI_API_KEY and HOPLA_REVIEW_OPENAI_MODEL required")
    sha, user = payload(recipe_id)
    client = openai.OpenAI()
    response = client.chat.completions.create(
        model=model,
        response_format={"type": "json_object"},
        messages=[
            {"role": "system", "content": SYSTEM + '\nAnswer with JSON: {"verdict": "pass"|"block", "findings": [string]}.'},
            {"role": "user", "content": user},
        ],
    )
    choice = response.choices[0]
    if choice.finish_reason != "stop":
        raise SystemExit(f"incomplete answer ({choice.finish_reason}): no review recorded")
    save(recipe_id, sha, f"model:openai/{response.model}", "openai", json.loads(choice.message.content))


if __name__ == "__main__":
    main(sys.argv[1])
