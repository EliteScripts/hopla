---
name: hopla-benchmark
description: A/B benchmark of a Rust build optimization (interleaved runs, 95% CI, isolated target dir), per SPEC.md HCS-040/041. Use to prove a gain before claiming it.
---
1. Get consent: repeated builds cost CPU time.
2. Reference projects: `scripts/benchmark/fetch-refs.sh`. Third-party code only via `scripts/benchmark/run-isolated.sh`.
3. Variants `base` and `recipe`, where `recipe` env = recipe `bench.env`; `--runs 5`; `--cold` for cold builds.
4. Report medians, delta, 95% CI. If `significant` is false, say "no demonstrated gain".
5. Never run `cargo clean` yourself: a shared `target-dir` may exist.
