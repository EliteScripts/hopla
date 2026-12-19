# Méthode de benchmark

Une recette n'est utile que si elle démontre un gain **sans dégrader** les tests, la sécurité, la correction ni la reproductibilité.

## Conditions
- Même machine, même OS, mêmes `rustc -V` et `cargo -V`, même commit du projet, même `Cargo.lock`.
- Machine au calme (pas d'autre build en cours) ; noter le gouverneur CPU s'il est connu.
- Au moins **5 exécutions** par scénario ; on retient la **médiane** et on conserve les mesures brutes. Le validateur refuse `verified` sous 3 exécutions.
- Un build ou un test en échec invalide toute la série.

## Scénarios
| Scénario | Préparation | Mesure |
|---|---|---|
| `cold` | `cargo clean` (ou target-dir vide) | `cargo build` |
| `warm` | rien | `cargo build` sans changement |
| `incremental` | `touch src/lib.rs` (ou modification triviale) | `cargo build` |
| `ci` | job CI sur un runner identique, cache vide puis cache chaud | durée du job (API GitHub) |

## Outil
`python3 -I scripts/benchmark/bench.py --scenario cold --project <nom@version> --runs 5 --prepare "cargo clean" --cwd <projet> -- cargo build`
- Sortie : JSON au format `benchmark` du schéma, plus `_raw_seconds` et `_command`. On range le fichier brut sous `catalog/benchmarks/<id>/` et on recopie dans la recette les champs sans préfixe `_`.
- `peak_rss_mb` : pic du plus gros processus enfant sur toute la série, préparation incluse (`ru_maxrss`).
- Taille : `du -sm <target-dir>` après le build à froid.

## Interprétation
- Gain = médiane avant − médiane après. Si l'écart est inférieur à la dispersion des mesures brutes (max − min), conclure « pas de gain démontré ».
- Rapporter les gains par scénario. Ne jamais extrapoler un gain `cold` à un `incremental`.
- Économie en argent : seulement à partir d'un tarif renseigné par le client (minute CI, coût machine). Le résultat est marqué `estimated`, avec son calcul.

## Projets de référence (figés le 2026-12-19)
Liste et commits exacts : `catalog/benchmarks/reference-projects.json`.
Ce sont ripgrep 16.0.0 (petit), typos v1.53.0 (moyen) et axum 0.8.9 (lourd).
`scripts/benchmark/fetch-refs.sh` les clone hors du dépôt (`$HOPLA_REFS_DIR`, par défaut `~/.cache/hopla/refs`) et refuse tout commit différent.

Compiler du code tiers exécute ses `build.rs` et ses proc-macros : lancer les benchmarks dans un conteneur jetable, sans secrets montés.
