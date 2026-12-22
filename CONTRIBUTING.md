# Contributing

1. Write `catalog/recipes/<id>.toml` following [`SPEC.md`](SPEC.md). Code, not prose: only `title` is free text.
2. Cite an official source from `catalog/official-sources.toml` with an exact `quote`.
3. Run:
   ```sh
   hopla catalog validate
   hopla catalog check-sources --write <id>
   hopla catalog check-apply --build --write <id>
   hopla catalog index
   ```
4. Open a PR. Benchmarks (`scripts/benchmark/run-isolated.sh`) and reviews are run by maintainers.

To review or test a recipe, open the *Recipe review or test* issue form: once a maintainer has read it, it counts (SPEC.md HCS-050).

Never submit customer code, secrets, internal paths or unmeasured figures.

## Maintainers

Benchmarks, local (isolated, offline, pinned image):
```sh
scripts/benchmark/run-isolated.sh ...        # see the script header
scripts/benchmark/tools-image.sh             # image with pinned, SHA-256-checked tools (tools.lock)
```
Benchmarks on GitHub runners:
```sh
gh workflow run bench-ci.yml -f project=<name@tag> -f recipe=<id>
scripts/benchmark/ci_import.sh <run-id>
```
Reviews: a recipe is `verified` with 2 passing reviews from distinct vendors and no block (HCS-050). API keys need a spending cap or a free tier that cannot bill (HCS-051).
```sh
python3 -I scripts/review/review_api.py <groq|gemini|mistral|nvidia|openai> <id>
python3 -I scripts/review/review_human.py <id> <github-login>
python3 -I scripts/review/review_issue.py <issue-number>   # community review, after reading it
hopla catalog status
```
Site: `scripts/site/serve.sh` builds the pages from the evidence and serves them on http://127.0.0.1:8090/. Every push to `main` republishes GitHub Pages.

Layout: [`docs/architecture.md`](docs/architecture.md).
