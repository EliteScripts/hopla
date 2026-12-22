# Architecture

Normative rules: [`SPEC.md`](../SPEC.md). This page only shows how the pieces fit.

## Catalog pipeline

```mermaid
flowchart LR
  P["Proposal<br/>human or AI"] --> G1{"HCS-001..040<br/>static rules"}
  G1 -- fail --> X["invalid"]
  G1 --> G2{"HCS-011<br/>quote on official page"}
  G2 -- ok --> G3{"HCS-023/030<br/>apply, idempotence,<br/>byte rollback, build+test"}
  G3 -- ok --> G4{"HCS-040/041<br/>A/B bench, isolated,<br/>95% CI excludes 0"}
  G4 -- ok --> G5{"HCS-050<br/>2 vendors pass,<br/>no block"}
  G5 -- ok --> V[("verified")]
  N["nightly (catalog-sources.yml):<br/>quotes still on the page"] -.-> G2
```

Status is computed from `catalog/evidence/<id>/` at read time; a recipe never declares it.
Evidence is bound to the recipe sha256: editing a recipe invalidates its evidence.

## Components

| Path | Role |
|---|---|
| `crates/hopla-cli` | user: `audit` (read-only) · `compare` (A/B on the user's project, writes nothing) · `apply` / `rollback` · `new` · `mcp`. Maintainer: `catalog validate/status/check-sources/check-apply/index` |
| `catalog/recipes/*.toml` | recipes (code, no prose) |
| `catalog/benchmarks/studies/` | measured ideas that are not recipes (no gain, or a loss) |
| `catalog/evidence/<id>/` | sources, roundtrip, bench, reviews |
| `catalog/fixtures/` | Cargo projects for HCS-023/030 (positive, formatted, negative) |
| `catalog/official-sources.toml` | HCS-010 allowlist |
| `catalog/benchmarks/reference-projects.json` | pinned reference projects (commit sha) |
| `scripts/benchmark/` | `fetch-refs.sh`, `bench.py`, `run-isolated.sh` (Docker, offline), `tools-install.sh` (pinned tools, SHA-256), CI import, `systems_import.sh` (per-system roundtrips) |
| `scripts/review/` | reviews: `review_api.py` (Gemini, Groq, Mistral, NVIDIA, OpenAI; stdlib only), `review_anthropic.py`, `review_human.py` |
| `scripts/site/`, `site/` | public pages, generated from evidence (`build.py`), served on 127.0.0.1:8090 |
| `demo/`, `video/` | 3D proof program (`prove.sh`) and the explainer video, built from evidence |
| `plugins/hopla/`, `.claude-plugin/marketplace.json` | Claude Code plugin (MCP server + `optimize` skill) and its marketplace |
| `.claude/skills/hopla-*` | maintainer skills: benchmark, contribute |

## Caches: four different things
| Cache | HOPLA |
|---|---|
| AI prompt cache | out of scope; HOPLA sends less context |
| Compiler cache (sccache, Docker, CI) | configured by recipes, never reimplemented |
| Knowledge cache | **the product**: the catalog |
| Binary artifacts | never shared in v1 |
