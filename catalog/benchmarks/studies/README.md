Measurements that are not recipe evidence (yet). Same format and method as `catalog/evidence/*/bench`.

| File | Result | Why it is not a recipe |
|---|---|---|
| `rust-docker-cargo-chef_ripgrep@16.0.0-ci.json` | −27.5 %, 95 % CI excludes 0 | rewriting a Dockerfile is not a safe declarative edit (HCS-021) yet |
| `rust-ci-incremental-off_typos@v1.53.0-ci.json` | +21.6 % median, not significant | no proven gain; rust-cache already sets `CARGO_INCREMENTAL=0` |
