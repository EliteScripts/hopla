# HOPLA

**Discovered once. Proven once. Reused by everyone.**

![HOPLA overview](docs/hopla-overview.svg)

HOPLA is a catalog of build optimizations, Rust first (npm and pip CI caches too), where every entry is **code** (detect → apply → rollback), backed by an **official source quote**, **tested on fixtures**, **benchmarked A/B in isolation**, and **reviewed by independent AI vendors**. Status is computed from evidence, never declared. See [`SPEC.md`](SPEC.md).

You keep your own AI account. HOPLA sells verified knowledge and measured savings, not tokens.

## Install
Static Linux binary from a release (check the SHA-256 first):
```sh
sha256sum -c hopla-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz.sha256
tar xzf hopla-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz
```
Or from source: `cargo install --locked --path crates/hopla-cli`.

## Use
```sh
hopla audit /path/to/project                      # read-only
hopla apply rust-ci-rust-cache --path /path/to/project              # dry run: prints the diff
hopla apply rust-ci-rust-cache --path /path/to/project --yes --verify
hopla rollback rust-ci-rust-cache --path /path/to/project           # byte-exact undo
hopla audit --report > audit.md                    # Markdown: applicable recipes and measured gains
hopla new my-app                                   # cargo new + applicable verified recipes
claude mcp add hopla -- hopla mcp                  # local MCP server for an AI assistant
hopla upgrade                                      # free vs subscription
```
The catalog is built into the binary. Only `tested` (with `--allow-unproven`) and `verified` recipes can be applied.

## Catalog status
```sh
hopla catalog validate && hopla catalog check-sources && hopla catalog check-apply --build
```

## Site
`scripts/site/serve.sh` builds the page from catalog evidence and serves it on http://127.0.0.1:8090/.

## Lab (maintainer)
`python3 -I scripts/lab/server.py` → http://127.0.0.1:8091/ (or `... server.py go` in a terminal, no browser): done / to do, reference project health, **Go benchmarks** runs every pending isolated benchmark.
Recipes that `require` a tool (sccache) run in an image built from `scripts/benchmark/tools.lock`: pinned release, SHA-256 checked (`scripts/benchmark/tools-image.sh`).
CI scenarios run on GitHub: `gh workflow run bench-ci.yml` (Cargo) or `bench-ci-node.yml` (npm) `-f project=<name@tag>`, then `scripts/benchmark/ci_import.sh <run-id>`.
`python3 -I scripts/catalog/codex-draft.py <official-url>`: Codex drafts recipes from one official page; only drafts passing validate, check-sources and check-apply land in `catalog/drafts/`.

## Layout
[`docs/architecture.md`](docs/architecture.md) · [`SPEC.md`](SPEC.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`SECURITY.md`](SECURITY.md)
