---
name: hopla-benchmark
description: Mesure avant/après une optimisation de build Rust (temps médian, pic mémoire, taille de target/) selon la méthode HOPLA. À utiliser pour prouver un gain, avant de valider une recette ou de rapporter une économie.
---

# HOPLA — benchmark

Méthode complète : `docs/benchmark-methodology.md`. Points clés ci-dessous.

## Règles
- Même machine, mêmes versions (`rustc -V`, `cargo -V`), même commit, machine au calme.
- Au moins 5 exécutions ; on garde la **médiane**.
- Scénarios distincts : `cold` (préparation `cargo clean`), `warm` (rien à recompiler), `incremental` (toucher un fichier puis rebuild), `ci`.
- Un build ou un test qui échoue invalide la mesure.

## Étapes
1. Demander l'accord : un build à froid répété prend du temps CPU.
2. AVANT : `python3 -I scripts/benchmark/bench.py --scenario cold --project <nom@version> --runs 5 --prepare "cargo clean" --cwd <projet> -- cargo build > avant.json`
   (`cargo clean` supprime le target-dir effectif : le signaler si ce target-dir est partagé entre projets.)
3. Appliquer l'optimisation. Faire de même pour APRÈS.
4. Taille : `du -sm <target-dir>` après chaque build à froid.
5. Rapport : tableau avant/après/écart (s et %), environnement, nombre d'exécutions.
   Écart inférieur à la dispersion des mesures brutes : conclure « pas de gain démontré ».
6. Pour une recette : ranger les JSON bruts sous `catalog/benchmarks/<id>/` et recopier les champs du schéma (sans les clés `_raw_*`) dans `benchmark_before` et `benchmark_after`.
