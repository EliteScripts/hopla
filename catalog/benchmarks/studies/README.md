Measurements that are not recipe evidence (yet). Same format and method as `catalog/evidence/*/bench`.

| File | Result | Why it is not a recipe |
|---|---|---|
| `rust-docker-cargo-chef_ripgrep@16.0.0-ci.json` | −27.5 %, 95 % CI excludes 0 | superseded: since HCS-034 it is recipe `rust-docker-cargo-chef`, measured on the Dockerfile `hopla apply` writes (`catalog/evidence/rust-docker-cargo-chef/bench/`) |
| `rust-ci-debuginfo-line-tables_*-ci.json` (4) | GitHub-hosted runners, 5 per variant, no significant change: bat −24.3 %, ripgrep −13.3 %, typos +9.2 %, axum +18.6 % | runner-to-runner noise is larger than the effect: the recipe `rust-ci-debuginfo-line-tables` is measured in `cold` builds instead |
| `rust-ci-incremental-off_typos@v1.53.0-ci.json` | +21.6 % median, not significant | no proven gain; rust-cache already sets `CARGO_INCREMENTAL=0` |
| `rust-dev-build-override-opt_*.json` (8) | cold builds slower: axum +80.2 %, bat +123.2 %, typos +151.0 % (significant), ripgrep +10.2 % (not significant); incremental: no significant change | optimizing build scripts and proc-macros costs more than it saves |
| `rust-dev-linker-mold_*.json` (6) | mold 3.0.0 against Rust's default lld (Rust 1.100), no significant change: incremental axum −1.1 %, bat −1.4 %, ripgrep +8.5 %, typos +1.5 %; cold bat +0.5 %, ripgrep −0.8 % | lld has been the default linker on Linux since Rust 1.90: on these projects mold saves no measurable time, and a project-level `rustflags` can replace the user's own |
| `rust-ci-nextest_ripgrep@16.0.0-ci.json` | test phase +39.3 % (base median 5.9 s), 95 % CI excludes 0; only 2 of 5 nextest runs passed: 3 failed on `ignore` tests that pass under `cargo test` (run 51026848777). typos and axum: not measurable, their suites fail on the runner under `cargo test` too | slower on a short test suite, and not a drop-in replacement for `cargo test`. It speeds up running tests, never compilation |
