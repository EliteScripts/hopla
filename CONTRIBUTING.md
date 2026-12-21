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
