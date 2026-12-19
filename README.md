# HOPLA

**Une solution technique découverte et vérifiée une fois, réutilisée par tous.**

![HOPLA : problème, catalogue vérifié, gain mesuré chez l'abonné](docs/hopla-overview.svg)

HOPLA réduit les coûts répétitifs du développement : recompilations inutiles, minutes de CI, espace disque, recherches et appels IA redondants.
Le produit, c'est un **catalogue de recettes d'optimisation vérifiées et mesurées**, plus un moteur local qui les détecte, les applique et prouve le gain.

> HOPLA ne vend pas de tokens IA et ne mutualise aucun identifiant. Chaque utilisateur garde sa propre authentification auprès de son fournisseur de modèle.

## État (V0, décembre 2026)
| Composant | État |
|---|---|
| CLI `hopla` : `audit`, `catalog validate/index/search/get/urls` | fonctionne, testé (7 tests) |
| Schéma de recette v1 (`schemas/recipe.schema.json`) | défini, aligné sur le code par test |
| Catalogue | 2 recettes `proposed`, aucune `verified` à ce jour |
| Script de benchmark (`scripts/benchmark/bench.py`) | fonctionne |
| Skills Claude Code (`.claude/skills/hopla-*`) | rédigés, non éprouvés sur projets réels |
| Serveur MCP, comptes, abonnements | non commencés (voir `docs/roadmap.md`) |

## Démarrage
```sh
cargo build --release
./target/release/hopla audit /chemin/projet-rust        # lecture seule
./target/release/hopla catalog search "cache docker"
./target/release/hopla catalog get rust-sccache-local
cargo test
```
Le target-dir suit la configuration Cargo (`CARGO_TARGET_DIR`, `build.target-dir`).

## Organisation
```
crates/hopla-cli/     moteur local (audit, catalogue) — Rust
catalog/recipes/      recettes JSON (une par fichier, id = nom de fichier)
catalog/index.json    index compact + sha256 de chaque recette (généré)
catalog/benchmarks/   mesures brutes, par recette
catalog/sources/      sources surveillées
schemas/              schéma JSON des recettes
scripts/benchmark/    mesure avant/après
.claude/skills/       /hopla-audit, -optimize, -benchmark, -cache, -contribute
docs/                 architecture, modèle économique, méthode de benchmark, roadmap
```

## Les trois économies, mesurées séparément
1. **Compilation** : caches, linkers, profils, pipelines CI et Docker.
2. **Développement** : diagnostics et scripts réutilisables.
3. **IA** : recherche dans le catalogue avant toute analyse coûteuse.

Une économie non mesurée est marquée `unknown` ou `estimated` (méthode obligatoire), jamais présentée comme acquise.

Voir `docs/catalog-pipeline.md` (alimentation du catalogue, schémas), `docs/architecture.md`, `docs/business-model.md`, `docs/benchmark-methodology.md`, `docs/roadmap.md`.
