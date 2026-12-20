---
name: hopla-contribute
description: Turn a proven Rust build fix into a HOPLA recipe (TOML code, official source quote, engine-checked). Use when the user wants to add a solution to the catalog.
---
1. Check for duplicates: `hopla catalog search <words>`.
2. Copy `catalog/recipes/rust-dev-debuginfo-reduce.toml` and follow `SPEC.md`.
   - Code only: detect, apply, verify, bench.
   - Free text in `title` only.
3. Source: a URL from `catalog/official-sources.toml`, with an exact quote taken from the page. Never invent one.
4. Run `hopla catalog validate`, then `check-sources --write <id>`, `check-apply --build --write <id>` and `index`. Fix every HCS error.
5. No figures, no status: the engine computes them. Open a PR only on request.
