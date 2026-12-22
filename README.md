# HOPLA

[![CI](https://github.com/EliteScripts/hopla/actions/workflows/ci.yml/badge.svg)](https://github.com/EliteScripts/hopla/actions/workflows/ci.yml) [![crates.io](https://img.shields.io/crates/v/hopla-cli.svg)](https://crates.io/crates/hopla-cli)

Faster Rust builds: measured on your project, applied with your consent, undone exactly. HOPLA changes build settings only (profiles, compiler cache, CI), never your code.

Every recipe is code (detect, apply, rollback), backed by an official source quote, tested on fixtures and benchmarked A/B. Its status is computed from that evidence, never declared ([SPEC.md](SPEC.md)). Free, open source, runs on your machine: no account, no telemetry.

## Install

```sh
cargo install hopla-cli --locked
```

The command is `hopla` (not the Python `hopla-cli` on PyPI). Tested on Linux; macOS and Windows are not tested yet. A static Linux x86_64 binary, with its SHA-256, is on the [releases](https://github.com/EliteScripts/hopla/releases) page.

## Use

In your project folder:

```sh
hopla audit                   # what slows the build, and the recipes that fit (writes nothing)
hopla compare                 # clean builds, as-is vs with those recipes (writes nothing)
hopla apply <recipe>          # shows the diff (writes nothing)
hopla apply <recipe> --yes    # writes it, then builds and tests: undone on failure
hopla rollback <recipe>       # restores your files exactly
```

Commit the change like any other: it then counts for `cargo build`, `cargo test`, the IDE, CI and your team. Backups go to `.hopla/`, which git ignores by itself.

Only `verified` recipes are used; `tested` ones too with `--allow-unproven`. `--path <dir>` targets another folder; `HOPLA_PROJECTS=~/dev` sets the folder `hopla projects` lists.

```sh
hopla projects ~/dev                # your Cargo projects, what each has to do; pick one to audit
hopla help                          # every command
hopla audit --report > audit.md     # Markdown report with the measured gains
hopla new my-app                    # like cargo new, with the verified recipes already applied
```

With Claude Code, install the plugin once, for all your projects: it adds the HOPLA MCP server and the `/hopla:optimize` skill. Claude then audits each Rust project it works on, read-only, and applies a recipe only when you say yes.

```sh
claude plugin install hopla --marketplace EliteScripts/hopla
```

Without the plugin, or with another assistant: run `hopla mcp` as a local (stdio) MCP server, e.g. `claude mcp add -s user hopla -- hopla mcp`.

## Proof

Every measurement, including those with no gain or a loss: https://elitescripts.github.io/hopla/

`demo/prove.sh` builds a 3D program (174 crates) as-is and after `hopla apply`, in a throwaway container (needs Docker).

![HOPLA overview](docs/hopla-overview.svg)

## How it is built

Written with Claude Code (AI-assisted) and held to [SPEC.md](SPEC.md): every rule has a test, and CI runs format, lint and tests on every push. For AI assistants: [llms.txt](https://elitescripts.github.io/hopla/llms.txt).

## Contribute

[CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md)

## License

MIT or Apache-2.0, at your option ([MIT](LICENSE-MIT), [Apache-2.0](LICENSE-APACHE)).
