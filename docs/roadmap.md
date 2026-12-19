# Roadmap

## Phase 1 — Fondations ✅ (2026-12-19)
README, CLAUDE.md, architecture, cinq Skills, schéma v1, CLI `audit` et `catalog`, script de benchmark, CI.

## Phase 2 — Moteur d'optimisation
- `hopla audit` : détection des doublons de dépendances (`cargo tree -d`), lecture de `cargo build --timings`, linker effectif par cible.
- `hopla bench` : portage de `bench.py` dans le CLI une fois la méthode stabilisée.
- Rapport exportable (JSON et Markdown).

## Phase 3 — Catalogue (priorité commerciale n° 1)
- Figer trois projets de référence ; benchmarker et faire passer en `verified` les dix recettes ci-dessous.
- Workflows : `catalog-refresh.yml` (nouvelles versions de rustc, sccache, cargo-chef, nextest → issue), `benchmark.yml` (recettes modifiées).
- Liste des sources surveillées : `catalog/sources/sources.json`.

## Phase 4 — MCP
Vérifier le SDK officiel Rust, puis `hopla mcp` en stdio : `hopla_search` et `hopla_get_recipe` d'abord, avec le catalogue local. Ensuite l'API distante authentifiée.

## Phase 5 — Distribution
Binaires de release avec sommes de contrôle, documentation d'installation, exemples avant/après publics.

## Phase 6 — Commercialisation
Comptes, quotas, paiement, développeurs pilotes (5 à 10 équipes), mesure de la valeur nette.

## Les dix premières recettes Rust à rechercher et vérifier
| # | id | Catégorie | À prouver |
|---|---|---|---|
| 1 | `rust-sccache-local` | compilation | gain à froid multi-projets ; limite de l'incrémental *(rédigée, proposed)* |
| 2 | `rust-dev-debuginfo-reduce` | compilation | temps et taille de target/ avec `line-tables-only` *(rédigée, proposed)* |
| 3 | `rust-docker-cargo-chef` | compilation | rebuild Docker après changement de code seul |
| 4 | `rust-ci-cache` | compilation | Swatinem/rust-cache vs sccache backend GHA : minutes CI |
| 5 | `rust-ci-incremental-off` | compilation | `CARGO_INCREMENTAL=0` en CI : temps et taille du cache |
| 6 | `rust-fast-linker` | compilation | lld par défaut sur x86_64-linux-gnu depuis Rust 1.90 ; apport de mold au-delà |
| 7 | `rust-target-cleanup` | compilation | cargo-sweep / nettoyage ciblé : espace récupéré sans rebuild complet |
| 8 | `rust-nextest` | développement | durée de la suite de tests vs `cargo test` |
| 9 | `rust-workspace-feature-unification` | compilation | recompilations évitées entre membres d'un workspace (cargo-hakari ou unification native) |
| 10 | `rust-build-timings-diagnosis` | développement | `cargo build --timings` pour localiser les crates goulots |

Candidates suivantes : doublons de dépendances, `opt-level` des dépendances en dev, `codegen-units`, `split-debuginfo`, front-end parallèle (nightly : hors V1).
