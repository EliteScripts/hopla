---
name: hopla-audit
description: Read-only audit of a Rust/Cargo project for avoidable build costs (compiler cache, dev profile, Docker, CI, target dir size). Use when builds are slow or expensive, or before /hopla-optimize.
---
1. Run `hopla audit <path> --json` (add `--no-target-size` on large projects). Needs a `Cargo.toml`.
2. Report a short table: finding, evidence, recipe. Sizes are measured. Never claim a time gain without bench evidence.
3. Offer `/hopla-optimize` for findings with a recipe.

Never read `.env`, keys or tokens. Never run a full build without consent.
