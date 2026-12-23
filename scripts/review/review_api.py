#!/usr/bin/env python3
"""AI review through an OpenAI-compatible chat API (HCS-050), standard library only.
Each vendor needs its key and its model id in the environment; the model is not defaulted on purpose:
pick it from the vendor's model list. HCS-051: use a key with a provider-side spending cap (or a free
tier that cannot bill), never a personal chat subscription.
Usage: python3 -I review_api.py <vendor> <recipe-id>     vendors: groq, mistral, gemini, cerebras, nvidia, openai"""

import json
import os
import sys
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import SYSTEM, payload, save  # noqa: E402

# vendor -> (chat completions URL, key variable, model variable)
VENDORS = {
    "groq": ("https://api.groq.com/openai/v1/chat/completions", "GROQ_API_KEY", "HOPLA_REVIEW_GROQ_MODEL"),
    "mistral": ("https://api.mistral.ai/v1/chat/completions", "MISTRAL_API_KEY", "HOPLA_REVIEW_MISTRAL_MODEL"),
    "gemini": ("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions", "GEMINI_API_KEY", "HOPLA_REVIEW_GEMINI_MODEL"),
    "cerebras": ("https://api.cerebras.ai/v1/chat/completions", "CEREBRAS_API_KEY", "HOPLA_REVIEW_CEREBRAS_MODEL"),
    "nvidia": ("https://integrate.api.nvidia.com/v1/chat/completions", "NVIDIA_API_KEY", "HOPLA_REVIEW_NVIDIA_MODEL"),
    "openai": ("https://api.openai.com/v1/chat/completions", "OPENAI_API_KEY", "HOPLA_REVIEW_OPENAI_MODEL"),
}


def main(vendor: str, recipe_id: str) -> None:
    if vendor not in VENDORS:
        raise SystemExit(f"unknown vendor {vendor!r}; known: {', '.join(VENDORS)}")
    url, key_var, model_var = VENDORS[vendor]
    key, model = os.environ.get(key_var), os.environ.get(model_var)
    if not key or not model:
        raise SystemExit(f"{key_var} and {model_var} required")
    sha, user = payload(recipe_id)
    body = {
        "model": model,
        "response_format": {"type": "json_object"},
        "temperature": 0,
        "messages": [
            {"role": "system", "content": SYSTEM + '\nAnswer with JSON: {"verdict": "pass"|"block", "findings": [string]}.'},
            {"role": "user", "content": user},
        ],
    }
    req = urllib.request.Request(
        url,
        data=json.dumps(body).encode(),
        headers={"Authorization": f"Bearer {key}", "Content-Type": "application/json", "User-Agent": "hopla-review"},
    )
    try:
        # Free tiers can take minutes under load.
        with urllib.request.urlopen(req, timeout=900) as r:
            response = json.load(r)
    except urllib.error.HTTPError as e:  # the key is never part of the message
        raise SystemExit(f"{vendor}: HTTP {e.code}: {e.read()[:500].decode(errors='replace')}") from None
    choice = response["choices"][0]
    if choice.get("finish_reason") != "stop":
        raise SystemExit(f"incomplete answer ({choice.get('finish_reason')}): no review recorded")
    save(recipe_id, sha, f"model:{vendor}/{response.get('model', model)}", vendor, json.loads(choice["message"]["content"]))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    main(sys.argv[1], sys.argv[2])
