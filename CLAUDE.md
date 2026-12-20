# HOPLA — instructions for Claude Code

Product language: English (code, comments, recipes, docs, CLI). Talk to the maintainer in French.
Normative source: `SPEC.md` (HCS). Every engine error cites an HCS rule; every rule has a test.

## Commands
- `cargo test` · `cargo clippy --all-targets -- -D warnings` · `cargo fmt --check`
- `hopla catalog validate | status | check-sources [--write] | check-apply [--build] [--write] | index [--check]`

## Rules
1. Recipes are code. No prose beyond `title`. No savings figures in recipes (HCS-042).
2. Never declare a status. Never hand-edit evidence. Produce it with the engine or `bench.py`.
3. Sources: official allowlist only, with an exact quote checked on the live page.
4. Reuse existing tools (Cargo, sccache, cargo-chef, rust-cache, nextest). Do not reimplement them.
5. Never run `cargo clean` on the maintainer's machine: there is a shared global `target-dir`.
6. Third-party builds only through `scripts/benchmark/run-isolated.sh`.
7. Never use the maintainer's Claude OAuth in automation. AI reviews use API keys with spending caps (HCS-051).
8. No commit or push without explicit request.
