# Architecture

## Principe
HOPLA est une couche de **connaissance et de diagnostic** au-dessus des outils existants : Cargo, rustc, sccache, cargo-chef, rust-cache, nextest. Il n'a pas de système de build propre.

```
Poste / CI du client                                  Service HOPLA (phase 4+)
┌─────────────────────────────────────┐               ┌───────────────────────────┐
│ Claude Code (auth IA du client)     │               │ API catalogue (HTTPS)     │
│   Skills /hopla-*  ──►  hopla CLI   │  index+recette│  - clé API en en-tête     │
│                         ├ audit     │ ◄──────────── │  - quotas, révocation     │
│   MCP hopla (stdio) ──► ├ catalog   │  (lecture)    │  - rate limit             │
│                         └ bench     │               │ Catalogue signé (sha256)  │
│ Code source : ne sort jamais        │ ── contrib ─► │ File de propositions → PR │
└─────────────────────────────────────┘  (consentie)  └───────────────────────────┘
```

## Composants
| Composant | Rôle | État |
|---|---|---|
| `crates/hopla-cli` | audit local en lecture seule ; validation, indexation, recherche du catalogue | V0 testée |
| `schemas/recipe.schema.json` + `recipe.rs` | format de recette ; règles anti-chiffres inventés | v1 |
| `catalog/` | recettes, index avec empreintes, benchmarks bruts, sources | 2 recettes `proposed` |
| `scripts/benchmark/bench.py` | médiane de N exécutions, empreinte d'environnement | V0 |
| `.claude/skills/hopla-*` | orchestration côté Claude Code ; chargent une recette à la fois | V0 |
| Serveur MCP | `hopla mcp` (stdio), même binaire | phase 4 |
| API catalogue et comptes | distribution payante, quotas | phase 4-6 |

## Choix et raisons
- **Rust pour le CLI et le MCP** : un seul binaire statique, pas de runtime à installer chez le client, cohérent avec la cible Rust. Le SDK MCP officiel Rust (`rmcp`, dépôt modelcontextprotocol/rust-sdk) **reste à vérifier** (version, stabilité) au début de la phase 4. Le dossier `packages/hopla-mcp` du brief n'est donc pas créé.
- **Recettes en JSON, un fichier par recette** : diff lisible en PR, validation par serde (`deny_unknown_fields`) et JSON Schema pour les éditeurs. Le YAML est écarté (pas de crate serde YAML maintenue de référence).
- **Index compact** (`catalog/index.json`) : la recherche et le MCP renvoient id, titre, statut et confiance. La recette complète n'est chargée qu'à la demande, ce qui économise du contexte IA.
- **Recherche par mots** : suffisante jusqu'à quelques centaines de recettes. Passer à SQLite FTS5 seulement si la mesure le justifie.
- **Audit = règles déterministes** : zéro token IA pour le diagnostic de base. L'IA du client n'intervient que pour l'interprétation.

## Quatre caches à ne pas confondre
| Cache | Où | HOPLA |
|---|---|---|
| Cache de prompts IA | chez le fournisseur du client | hors périmètre ; HOPLA réduit le contexte envoyé |
| Cache de compilation | sccache, cache Docker, cache CI | configuré via recettes, jamais réimplémenté |
| Cache de connaissances | catalogue HOPLA | **le produit** |
| Cache de binaires | — | pas en V1 : partage seulement avec compatibilité, provenance et intégrité prouvées ; jamais de `target/` client |

## Intégrité et versionnement des recettes
- sha256 de chaque fichier dans l'index ; la CI refuse un index périmé.
- `schema_version` dans chaque recette ; `last_update` et `verification_date` ; statut `deprecated` plutôt que suppression.
- Prévu : index signé (minisign ou Sigstore, à évaluer) pour la distribution distante.

## MCP (phase 4) — contrat prévu
`hopla_search`, `hopla_get_recipe`, `hopla_audit`, `hopla_benchmark`, `hopla_submit_recipe`, `hopla_catalog_stats`, `hopla_savings_report`.
- Diagnostics exécutés localement ; seule la lecture du catalogue est distante.
- Clé API transmise en en-tête, jamais dans l'URL ; révocable ; quotas par compte ; limitation de débit.
- `hopla_submit_recipe` : prévisualisation de ce qui sera envoyé, consentement explicite, anonymisation, puis PR de validation humaine.

## Enrichissement du catalogue
- **Déterministe (GitHub Actions)** : liens (quotidien), nouvelles versions de rustc, sccache et cargo-chef (quotidien), recettes obsolètes, tests et benchmarks des recettes touchées.
- **IA (facultatif)** : clé API Anthropic dédiée, plafond de dépenses défini dans la console, aucune publication automatique : la sortie est toujours une PR `proposed`.
- **Sessions interactives du mainteneur** : rédaction de recettes génériques, autorisée.
