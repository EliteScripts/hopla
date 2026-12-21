# HOPLA

**Discovered once. Proven once. Reused by everyone.**

![HOPLA overview](docs/hopla-overview.svg)

HOPLA is a catalog of build optimizations for Rust where every entry is **code** (detect → apply → rollback), backed by an **official source quote**, **tested on fixtures**, **benchmarked A/B in isolation**, and **reviewed by two different vendors** (AI models so far; the maintainer counts as one; a review can only block, never replace the measurements). Status is computed from evidence, never declared. See [`SPEC.md`](SPEC.md).

Free and open source. It runs on your machine: no account, no telemetry; an AI assistant uses your own account.

## Install
Static Linux binary from the [releases](https://github.com/EliteScripts/hopla/releases) (check the SHA-256 first):
```sh
sha256sum -c hopla-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz.sha256
tar xzf hopla-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz
```
Or with Cargo: `cargo install hopla-cli --locked` (the command is `hopla`).

## Use
Three steps, in the project folder: find, measure, keep.
```sh
hopla audit                                  # 1. what slows the build, and the recipes that fit (read-only)
hopla compare                                # 2. clean builds, as-is vs with those recipes (writes nothing, HCS-070)
hopla apply rust-sccache-local               # 3. dry run: prints the diff
hopla apply rust-sccache-local --yes          #    backup, change, then build and tests: undone on failure
hopla rollback rust-sccache-local            # byte-exact undo
```
Once applied, the setting counts for `cargo build`, `cargo run`, `cargo test`, the IDE and CI.
```sh
hopla audit --report > audit.md              # Markdown: applicable recipes and measured gains
hopla new my-app                             # cargo new + applicable verified recipes
claude mcp add hopla -- hopla mcp            # local MCP server for an AI assistant
```
`--path <dir>` targets another folder. Only `verified` recipes are used, `tested` ones too with `--allow-unproven`.

## Proof on a real program
`demo/` is a small 3D program (three-d, 174 crates). `demo/prove.sh` builds it as-is and after
`hopla apply`, offline in a throwaway container, three alternating clean builds each, then opens
its window with the times as 3D bars. Needs Docker; `HOPLA_BIN=...` if `hopla` is not in PATH.

## Catalog status
```sh
hopla catalog validate && hopla catalog check-sources && hopla catalog check-apply --build
```

## Site
Published on GitHub Pages (https://elitescripts.github.io/hopla/) by `.github/workflows/pages.yml`. Locally, `scripts/site/serve.sh` builds the pages from catalog evidence and serves them on http://127.0.0.1:8090/: `index.html` (catalog, every measurement, three commands, open source) and `docs.html` (install, demo, every measurement, recipe anatomy, FAQ).

## Lab (maintainer)
`python3 -I scripts/lab/server.py` → http://127.0.0.1:8091/ (or `... server.py go` in a terminal, no browser): done / to do, reference project health, **Go benchmarks** runs every pending isolated benchmark.
Recipes that `require` a tool (sccache) run in an image built from `scripts/benchmark/tools.lock`: pinned release, SHA-256 checked (`scripts/benchmark/tools-image.sh`).
CI scenarios run on GitHub: `gh workflow run bench-ci.yml -f project=<name@tag>`, then `scripts/benchmark/ci_import.sh <run-id>`.
`python3 -I scripts/catalog/codex-draft.py <official-url>`: Codex drafts recipes from one official page; only drafts passing validate, check-sources and check-apply land in `catalog/drafts/`.

## Review (maintainer)

A recipe becomes `verified` with 2 passing reviews from distinct vendors (HCS-050). Keys must have a spending cap or a free tier that cannot bill (HCS-051).

```sh
export GROQ_API_KEY=… HOPLA_REVIEW_GROQ_MODEL=<id from the Groq model list>
python3 -I scripts/review/review_api.py groq rust-sccache-local      # also: gemini, mistral, nvidia, openai
python3 -I scripts/review/review_human.py rust-sccache-local <github-login>
hopla catalog status
```

## Layout
[`docs/architecture.md`](docs/architecture.md) · [`SPEC.md`](SPEC.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`SECURITY.md`](SECURITY.md)

## License
Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
