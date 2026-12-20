---
name: hopla-cache
description: Pick and configure the right existing Rust build cache (sccache locally, cargo-chef for Docker, rust-cache in GitHub Actions). Use for cache questions, needless rebuilds, slow CI or Docker builds.
---
| Context | Tool | Recipe |
|---|---|---|
| Local, several projects | sccache | `rust-sccache-local` |
| Docker | cargo-chef or `RUN --mount=type=cache` | `rust-docker-cargo-chef` |
| GitHub Actions (not release workflows) | Swatinem/rust-cache | `rust-ci-cache` |

1. `hopla audit` for the current state.
2. Then `/hopla-optimize` with the matching recipe.

Never share `target/` across machines or users. Never add a cache to release workflows: it is a cache-poisoning risk.
