# Méthode de benchmark

Une recette n'est utile que si elle démontre un gain **sans dégrader** les tests, la sécurité, la correction ni la reproductibilité.

## Conditions
- Même machine, même OS, mêmes `rustc -V` et `cargo -V`, même commit du projet, même `Cargo.lock`.
- Machine au calme (pas d'autre build en cours) ; noter le gouverneur CPU s'il est connu.
- Au moins **5 exécutions** par variante ; on retient la **médiane** et on conserve les mesures brutes. Le validateur refuse `verified` sous 3 exécutions ou sans `raw_results`.
- Dépendances téléchargées avant (`cargo fetch`), mesures en `--offline`.
- Un build ou un test en échec invalide toute la série.

## Scénarios
| Scénario | Préparation | Mesure |
|---|---|---|
| `cold` | `--cold` (target-dir dédié vidé) | `cargo build --offline` |
| `warm` | rien | `cargo build` sans changement |
| `incremental` | `touch src/lib.rs` (ou modification triviale) | `cargo build` |
| `ci` | job CI sur un runner identique, cache vide puis cache chaud | durée du job (API GitHub) |

## Outil : `scripts/benchmark/bench.py`
- **Variantes entrelacées** : A B, puis B A, etc. La dérive thermique et la charge de fond pèsent pareil sur chaque variante.
- **Isolation du target-dir** : `CARGO_TARGET_DIR` dédié par variante, sous `~/.cache/hopla/bench-target/`. Le target-dir partagé de l'utilisateur n'est jamais touché ; c'est vérifié octet par octet au premier test.
- **Variantes par variables d'environnement** : `CARGO_PROFILE_<PROFIL>_<CLÉ>`, `RUSTC_WRAPPER`, `RUSTFLAGS`. On teste sans modifier le projet de référence.
- **Pic RSS par exécution** via `wait4`.
- **Empreinte** : commit du projet, sha256 du `Cargo.lock`, commit HOPLA, nproc, gouverneur CPU, charge au départ, variables de build.
- **Statistique** : IC 95 % de la différence des médianes, par bootstrap (10 000 tirages, graine fixe, donc reproductible). Gain déclaré seulement si l'intervalle exclut 0.

## Contrôle du bruit (test A/A)
Avant toute campagne sur une machine : deux variantes identiques (`--variant a --variant b`). L'écart doit être non significatif.
Premier A/A (HOPLA, build à froid, 3 paires, i7-8750H en gouverneur `powersave`, le 2026-12-19) : +1,7 %, IC [-0,21 ; +0,33] s, non significatif. Le bruit observé est d'environ ±5 %.

## Interprétation
- Rapporter les gains par scénario. Ne jamais extrapoler un gain `cold` à un `incremental`.
- Économie en argent : seulement à partir d'un tarif renseigné par le client (minute CI, coût machine). Le résultat est marqué `estimated`, avec son calcul.
- `verified` exige `raw_results` : chaque chiffre publié renvoie à ses mesures brutes.

## Projets de référence (figés le 2026-12-19)
Liste et commits exacts : `catalog/benchmarks/reference-projects.json`.
Ce sont ripgrep 16.0.0 (petit), typos v1.53.0 (moyen) et axum 0.8.9 (lourd).
`scripts/benchmark/fetch-refs.sh` les clone hors du dépôt (`$HOPLA_REFS_DIR`, par défaut `~/.cache/hopla/refs`) et refuse tout commit différent.

Compiler du code tiers exécute ses `build.rs` et ses proc-macros : lancer les benchmarks dans un conteneur jetable, sans secrets montés.
