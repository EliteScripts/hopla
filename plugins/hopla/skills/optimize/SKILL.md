---
name: optimize
description: Speed up Rust/Cargo builds (local, GitHub Actions CI, Docker) with HOPLA's measured, reversible recipes. Use when a Rust project builds slowly, when creating a new Rust project, or for questions about cargo build time, compiler caches, debuginfo or CI caching.
---
HOPLA changes build settings only (Cargo profiles, `.cargo/config.toml`, workflows, the root `Dockerfile`), never source code. Its engine writes those files, checks the build and keeps a byte backup: never edit them yourself.

Use the `hopla_*` MCP tools; without them, the same CLI (`hopla help`). If `hopla` is missing, offer `cargo install hopla-cli --locked`.

1. Audit, read-only: `hopla_audit` (`hopla audit <path>`). Tell the user in one line what applies. `verified`: gain measured on reference projects and reviewed. `tested`: applies and builds, gain not proven yet; say so.
2. New project: `hopla new <name>` instead of `cargo new`; say so.
3. Before a change: `hopla_preview` (`hopla apply <id> --path <path>`) shows the exact diff. Show it; wait for an explicit yes.
4. Apply: `hopla_apply` (`--yes`). It runs the recipe's checks and undoes the change if one fails. A `tested` recipe needs `allow_unproven` (`--allow-unproven`), only if the user agrees. If a check also fails without the recipe, the project was already failing: report it; `no_verify` (`--no-verify`) only if the user then asks.
5. Gains: quote the catalog evidence ("measured on <project>"). To measure the user's own project, offer `hopla_compare` (`hopla compare`): several clean builds, so it costs CPU time; run it only if they agree.
6. Undo: `hopla_rollback` (`hopla rollback <id> --path <path>`).

Never run `cargo clean`: a shared target dir may exist. Never read `.env`, keys or tokens.
