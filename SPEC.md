# HOPLA Catalog Specification (HCS) — v1

Status: draft · 2026-12-19

The key words MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119.
Every rule has an id. The engine (`hopla`) cites that id in every error, and the test suite covers every rule.

**Principle: recipes are code, claims are evidence, status is computed.**
AI systems and humans MAY propose. Only deterministic gates and recorded evidence decide.

## 1. Recipe file

- **HCS-001** A recipe MUST be a TOML file `catalog/recipes/<id>.toml`. `id` MUST be kebab-case and equal the file stem.
- **HCS-002** `schema` MUST be `2`. Unknown fields MUST be rejected.
- **HCS-003** Free text is limited to `title` (1–72 chars). A recipe MUST NOT contain descriptions, prose or savings figures.
- **HCS-004** `kind` MUST be one of `compilation`, `development`, `ai`. The three kinds are measured separately.
- **HCS-005** `applies.tool` MUST be `cargo`. A project or fixture is in scope only if it has a `Cargo.toml`. HOPLA is a Rust tool.
- **HCS-006** `applies.os` MUST list distinct values among `linux`, `macos` and `windows`, at least one: the systems HOPLA offers the recipe on. Evidence for a system it does not list may exist and grants nothing. Each listed system needs its own passing roundtrip (HCS-023/030), written by `hopla catalog check-apply --build --write` run on that system: `roundtrip.json` for Linux, `roundtrip-macos.json`, `roundtrip-windows.json`. That command fails only for recipes that list the system it runs on; for the others it still writes what it found. A recipe that changes local builds (a change outside `.github/workflows` and the root `Dockerfile`) also needs a passing bench (HCS-040) run on each listed system; a workflow or Dockerfile change speeds up a build that runs on the CI runner or in the container, whatever system runs HOPLA. HOPLA never offers the recipe on another system: `apply` refuses it before writing anything, dry run included, and `audit`, `compare` and `new` leave it out.
- **HCS-007** `applies.rustc` MUST be `*` or `>=X.Y[.Z]`: the oldest rustc the recipe is offered to. The project's rustc is the version a `rust-toolchain.toml` or `rust-toolchain` file of the project dir or a parent pins, else the default `rustc -V`. HOPLA never offers the recipe to an older or missing rustc, as in HCS-006.
- **HCS-008** `tradeoffs` MAY list, without repeats, what the change costs besides build time, from a closed list whose words belong to the engine, so it is not prose (HCS-003): `no-debugger-variables` (debuggers show no variables or function parameters), `no-backtrace-lines` (backtraces show no file or line numbers), `no-dependency-debuginfo` (the same two, in dependencies' code only). `apply` prints each one before anything is written, dry run included; `audit` shows them next to the recipe, and its report has a Cost column. A cost a recipe has and does not list is a defect a review can block.

```toml
schema = 2
id = "rust-dev-debuginfo-reduce"
title = "Reduce dev-profile debuginfo to line tables"
kind = "compilation"
applies = { tool = "cargo", rustc = ">=1.71", os = ["linux"] }
requires = []                                   # binaries needed by verify/bench

[[detect]]                                      # all conditions MUST hold
file = "Cargo.toml"
missing = "profile.dev.debug"

[[apply]]
file = "Cargo.toml"
set = { "profile.dev.debug" = "line-tables-only" }

[verify]
run = ["cargo build", "cargo test"]

[bench]
env = { CARGO_PROFILE_DEV_DEBUG = "line-tables-only" }
scenarios = ["cold", "incremental"]

[[source]]
url = "https://doc.rust-lang.org/cargo/reference/profiles.html"
quote = "full debug info, default for dev"
```

## 2. Sources

- **HCS-010** Every recipe MUST have at least one `source`. Its `url` MUST be https and match a prefix in `catalog/official-sources.toml`: official project documentation or the tool's own repository.
- **HCS-011** Every source MUST carry a `quote` (1–200 chars) that appears in the page. Matching is case-insensitive, after removing HTML tags and decoding entities, ignoring all whitespace.
- **HCS-012** Source evidence older than 35 days, or bound to another recipe hash, MUST be ignored.

## 3. Detect, apply, rollback

- **HCS-020** `detect` MUST be non-empty. A recipe applies to a project only if every `[[detect]]` entry holds (they are combined with AND). Each condition MUST have exactly one predicate:
  - `missing = "<key.path>"` or `present = "<key.path>"`, with a `file`;
  - or `env_unset = "<VAR>"`;
  - or `cargo_unset = "<key.path>"`: Cargo would take the key from none of the config files it reads for the project (`.cargo/config.toml` or `.cargo/config` in the project dir and every parent, then `$CARGO_HOME`) and from none of its variables (`CARGO_<KEY>` with `.` and `-` as `_`, plus `RUSTC_WRAPPER` and `RUSTC_WORKSPACE_WRAPPER` for the two wrappers; a `package.*` key has none). A config file overrides Cargo.toml and a variable overrides both: a recipe that writes a setting where something stronger already sets it would change nothing. Fixtures are evaluated with no variable and no `$CARGO_HOME`;
  - or `workflow_missing = "<owner/repo>"`: a non-release GitHub Actions workflow has a `steps:` list that runs `cargo`, has a checkout step and lacks that action;
  - or `workflow_input_missing = { uses = "<owner/repo>", key = "<input>" }`: a step eligible under HCS-025 exists;
  - or `workflow_env_missing = "<VAR>"`: a workflow eligible under HCS-026 exists;
  - or `workflow_without = "<owner/repo>"` (HCS-027): no workflow step uses that action, any version. Alternative recipes (two caches for the same build) exclude each other with it;
  - or `exists_any = ["<relative path>", …]`: at least one is a regular file of the project (no `..`, no symlink followed);
  - or `workflow_cargo_install = ["<crate>", …]`: a step replaceable under HCS-033 exists;
  - or `dockerfile_chef = true`: the root `Dockerfile` is eligible under HCS-034.
- **HCS-021** `apply` MUST be declarative: `set` with scalar values on a `file`, `workflow_step` (HCS-024), `workflow_input` (HCS-025), `workflow_env` (HCS-026), `workflow_install` (HCS-033) or `dockerfile_chef` (HCS-034), at most one of them per `apply` entry. Recipes MUST NOT run arbitrary shell to modify a project.
- **HCS-022** `file` MUST be `Cargo.toml` or `.cargo/config.toml`, or `.github/workflows` for `workflow_step`, `workflow_input`, `workflow_env` and `workflow_install`, or `Dockerfile` for `dockerfile_chef`. Key paths are dot-separated, segments `[A-Za-z0-9_-]+`, or `*` right after a `package` segment and before another one (Cargo's `[profile.<p>.package."*"]`, every non-workspace package).
- **HCS-023** Rollback is owned by the engine (a byte backup), never by the recipe. On every fixture of `catalog/fixtures/` where `detect` holds, all of the following MUST be true:
  - `apply` makes `detect` false;
  - a second `apply` changes nothing (idempotence);
  - rollback restores every file byte-for-byte, with no leftover file.
- **HCS-024** `workflow_step = { uses = "<owner/repo>@<40-hex commit sha>", comment = "<tag>" }` inserts one `- uses:` line in every eligible `steps:` list of `.github/workflows/*.yml|yaml` (one that runs `cargo`, has a checkout step and does not use the action yet, any version), right after the later of the last checkout step and the last toolchain step. Actions MUST be pinned by full commit SHA. Release workflows (tag, release or manual triggers only) and workflows triggered by `pull_request_target` are never edited. Every other byte of the file is kept.
- **HCS-025** `workflow_input = { uses = "<owner/repo>", key = "<input>", value = "<token>" }` adds `key: value` under `with:` of every step that uses the action (any version) and follows a checkout step in its `steps:` list; `with:` is created if absent. Key and value are plain tokens (`[A-Za-z0-9._-]`, 1–40 chars). A step is never edited if its `with:` is not a block mapping, or already has an input named `key`, `key-*` or `*-key` (an explicit choice is kept). Release workflows and workflows triggered by `pull_request_target` (cache poisoning) are never edited. Detect and apply MUST name the same action and key. Every other byte of the file is kept.
- **HCS-026** `workflow_env = { key = "<VAR>", value = "<token>" }` adds `VAR: "value"` to the workflow-level `env:` (created right before `jobs:` if absent) of every non-release workflow that runs `cargo` in a `steps:` list and never mentions `VAR` (as a key, in a script or an expression: an existing setting is kept). `VAR` matches `[A-Z][A-Z0-9_]*`. A flow-style `env:` is never edited. Every `steps:` list that runs `cargo` MUST have a checkout step, so the variable never reaches a job the recipe's step does not; `pull_request_target` workflows are never edited. Detect and apply MUST name the same variables. Every other byte of the file is kept.
- **HCS-028** The engine writes every project file and every backup atomically: a sibling temporary file, flushed to disk, then renamed over the target with its permissions. A crash leaves the old or the new bytes, never a mix. It refuses to write through a symbolic link, whether the file itself or any directory between the project root and the file (`.cargo`, `.github`, `.hopla` linked elsewhere), and checks this before creating a directory. A link above the project root is the user's own layout (`/var` on macOS, a linked home) and is fine.
- **HCS-029** `file` paths are relative to the Cargo workspace root of the project, as `cargo locate-project --workspace` gives it, when hopla is run from any member that has a `Cargo.toml` (a directory without one is never taken for a parent's project): Cargo ignores profiles in a member's `Cargo.toml`, and `.cargo/config.toml` at the root covers every member. `audit`, `apply`, `rollback` and the detection of `compare` work there, and say so when it is not the directory given.
- **HCS-033** `workflow_install = { uses = "taiki-e/install-action@<40-hex commit sha>", comment = "<tag>", tools = ["<crate>", …] }` replaces the `run:` line of every step whose keys are only `name`, `id`, `if` and `run`, on one level, and whose `run:` is a one-line scalar without comment that reads exactly `cargo install <tool>`, with `--locked` before or after the tool, `<tool>` in `tools`. The new lines are `uses:`, then `with:` holding `tool: <tool>` and `fallback: none`: a tool without a prebuilt binary checked by the action fails the job instead of being compiled. Any other form (`--git`, `--path`, `--version`, several tools or commands, a block scalar, `env:`, `shell:`, `working-directory:`) is never edited, nor are release workflows and workflows triggered by `pull_request_target`. Crate names match `[a-z][a-z0-9_-]*`. Detect (`workflow_cargo_install`) and apply MUST list the same tools. Every other byte of the file is kept.

- **HCS-034** `dockerfile_chef = { version = "<x.y.z>" }` caches the dependency build of the root `Dockerfile` in its own layer, with cargo-chef. The file is eligible only if all of the following hold; otherwise it is never edited, and `audit` says which condition fails:
  - it mentions neither `cargo chef` nor `--mount=type=cache` (an alternative cache);
  - no `# escape=` directive and no heredoc (`<<`);
  - exactly one stage runs `cargo build`. In it, the build is one single-line `RUN` that reads exactly `cargo build`, followed only by `--release`, `--locked` or `--bin <name>`;
  - that stage starts with `FROM <image>`, optionally followed by `AS <name>`, where `<image>` is `rust` or `docker.io/library/rust`, with an optional `:<tag>` (letters, digits, `._-` or a `${NAME}` build argument) and an optional `@sha256:<digest>`;
  - the instruction before the build, ignoring blank and comment lines, is `COPY . .`, with no flag;
  - an earlier `WORKDIR` in the stage gives an absolute path with no `$`;
  - from `FROM` to `COPY`, the stage has no `ARG`, no `USER` and no instruction continued on a next line;
  - no instruction refers to a stage by number (`--from=<digits>`), and no stage is already named `chef` or `planner`.
- **HCS-035** A workflow change (HCS-024, HCS-025, HCS-026, HCS-033) only reaches the `steps:` list of a job whose `runs-on:` line names `ubuntu-latest` or `ubuntu-<major>.<minor>` (quoted or not): the runners the CI benches ran on (HCS-043). A matrix expression, a list, a label set, an `-arm` image and self-hosted runners are never edited. HCS-026 sets a workflow-level variable, so it also requires that every job that runs `cargo` meet this.

  Apply replaces the stage's `FROM` line with the lines below, then keeps the stage's lines from `COPY . .` onward unchanged:
  - `FROM <image> AS chef`, then `RUN cargo install --locked cargo-chef --version <version>`;
  - the stage's original lines between `FROM` and `COPY`, unchanged;
  - `FROM chef AS planner`, `COPY . .`, `RUN cargo chef prepare --recipe-path recipe.json`;
  - `FROM chef`, followed by the stage's original `AS <name>` if it had one;
  - `COPY --from=planner <workdir>/recipe.json recipe.json`;
  - `RUN cargo chef cook --recipe-path recipe.json`, with `--release` and `--locked` added when the build line has them.

  Every other byte of the file is kept. After apply, the file contains `cargo chef`, so it is no longer eligible. A stage name the file used before keeps naming the stage that builds the project. `version` MUST be an exact cargo-chef release. Detect (`dockerfile_chef = true`) and apply go together. The recipe `requires` `docker`, and its `verify` MUST build the image.

## 4. Verification

- **HCS-030** `verify.run` MUST be non-empty. Commands are split on whitespace and run without a shell. After `apply`, each MUST exit 0 on every fixture where `detect` holds.
- **HCS-031** If a binary listed in `requires` is missing, verification is `skipped`. A skipped verification never counts as a pass. On a user's project, `hopla apply --yes` MUST refuse such a recipe before writing anything: the change could break every build (a compiler wrapper that does not exist) and could not be checked. The dry run and `audit` say which tool is missing.
- **HCS-032** `hopla apply --yes` MUST run `verify.run` on the user's project after writing the change, and MUST roll the change back if one command fails. It then MUST run the failed command again on the restored files and say which case it is: the recipe breaks it, or it fails without the recipe too. Only an explicit `--no-verify` skips the check. A `Cargo.lock` the check creates in a project that had none is removed afterwards, whatever the outcome: the change is the recipe's files only.

## 5. Benchmark

- **HCS-040** A recipe that claims a time gain MUST have `bench`. Bench evidence comes from `scripts/benchmark/bench.py` and MUST meet all of the following:
  - variants named `base` and `recipe`, where `recipe` env equals `bench.env` (empty when every scenario is `ci`) and `recipe` config equals `bench.config` as TOML literals, `base` having none. `bench.config` holds Cargo settings that have no environment variable, passed as `cargo --config`; only `profile.*` key paths with scalar values (a key such as `build.rustc-wrapper` could run any program). `bench` MUST have `env` or `config` unless every scenario is `ci`;
  - at least 5 runs per variant, interleaved;
  - a reference project listed in `catalog/benchmarks/reference-projects.json`;
  - `comparison.recipe_vs_base.significant` true, with a negative delta (95% CI excludes 0). The interval is a percentile bootstrap of median(`recipe`) − median(`base`): 10 000 resamples, each variant resampled on its own, fixed seed 0, so anyone can recompute it from the raw times the evidence keeps (`raw_seconds`).
- **HCS-041** Bench evidence MUST record `isolated = true`: a throwaway container, no host secrets, no network during measurement.
- **HCS-043** Scenario `ci` is measured on GitHub-hosted runners by `.github/workflows/bench-ci.yml`: every run is a fresh virtual machine; `base` and `recipe` jobs run in the same workflow run, at the same time; the timed span covers cache restore and the build; a warm-up job fills the cache first, for a recipe that adds one. For a recipe that replaces a tool install (HCS-033), the timed span is that install step alone, with no warm-up, and every run MUST install the same tool version. Such evidence records `isolated = true` and `isolation = "github-hosted"`.
- **HCS-042** Money and CI-minute savings are never stored in a recipe. Tools compute them from evidence and the customer's own rates, and label them estimated.

## 6. Review

- **HCS-050** `verified` requires at least 2 `pass` reviews from distinct vendors, and no `block`. The maintainer counts as vendor `human`. Other people review with the GitHub issue form; the maintainer imports a review after reading it, only if the recipe has not changed since the issue was opened. All such reviews count together as vendor `community`, and any of them can block. Reviews bound to another recipe hash are ignored.
- **HCS-051** Automated AI reviewers MUST be called through API keys with a provider-side spending cap. Personal subscriptions (Claude, ChatGPT…) MUST NOT be used in automated pipelines.
- **HCS-052** A review cannot override a gate. It can only block. A recipe with a block that holds (HCS-053) is never applied: `apply --yes` refuses it, even with `--allow-unproven`, which accepts an unproven gain, not a reported defect. `compare` and `new` leave it out, and `audit` shows it as blocked, never as a thing to do.
- **HCS-053** A `block` from a model reviewer (`model:`) is set aside when an appeal refutes every one of its findings with a checked fact. The maintainer writes it in `catalog/appeals/<id>/<review file stem>.toml`: `review_sha256`, the sha256 of the review file, and for each finding at least one `[[refute]]` with `finding` (1-based), `quote` and either `url`, an HCS-010 source where the quote is matched as in HCS-011 on the live page, or `spec`, an HCS rule id whose text in this file (its line and the indented lines under it, without `` ` `` and `*`) must contain the quote. `hopla catalog check-sources --write` checks it into `appeals/<review file stem>.json`. The block is set aside only if that evidence is bound to the recipe hash and to the review hash, is at most 35 days old, covers every finding and found every quote. A set-aside block is not a pass. A block from a person cannot be appealed: it is answered, or the recipe changes.

## 7. Measuring on the user's project

- **HCS-070** The settings HOPLA measures on a user's project are the `bench.env` (and `bench.config` as `--config` arguments) of every cargo recipe that has a local scenario (`cold`, `warm` or `incremental`), passes the status gate (`verified`, or `tested` with `--allow-unproven`), has its `requires` tools in PATH, is offered here (HCS-006/007), has `detect` true, and sets no variable the user already set. A recipe whose settings only concern the dev profile is not used with `--release` or `--profile`. They are used for the measurement only: making one permanent is `hopla apply` (HCS-021..023), so that every cargo command, the IDE, CI and the team share it.

- **HCS-071** `hopla compare` measures the user's own project: one uncounted warm-up of each variant (it fills compiler caches), then `--runs` pairs of clean builds (3 by default), as-is and with the HCS-070 settings, alternating, each in its own throwaway target dir that is deleted at the end, as is a `Cargo.lock` the builds create in a project that had none: the project is left as it was. It reports both medians and both ranges, and says the result comes from that machine only. It calls a difference only when every run of one variant beats every run of the other, with at least 3 runs of each (when nothing changed, 3 runs each come out fully apart in one given direction 1 time in 20); otherwise it says the difference is within the machine's noise. It refuses to run when no recipe applies or a build fails. It is a user measurement, never catalog evidence (HCS-040).

## 8. Status (computed, never declared)

| Status | Requires |
|---|---|
| `invalid` | fails HCS-001…022 or HCS-030 statically |
| `draft` | valid |
| `sourced` | draft + HCS-011/012 evidence, all quotes found |
| `tested` | sourced + HCS-023 and HCS-030 pass on ≥1 fixture |
| `verified` | tested + HCS-040/041 + HCS-050 |
| `deprecated` | `deprecated = "<reason>"` in the recipe; overrides everything |

- **HCS-060** Evidence lives in `catalog/evidence/<id>/` (`sources.json`, `roundtrip.json` and `roundtrip-<system>.json`, `bench/*.json`, `reviews/*.json`, `appeals/*.json`). Each file except bench MUST contain `recipe_sha256`.
- **HCS-061** `catalog/index.json` MUST list the sha256 of every recipe and evidence file. CI MUST reject a stale index.
