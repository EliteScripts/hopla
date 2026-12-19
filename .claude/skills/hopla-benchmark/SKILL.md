---
name: hopla-benchmark
description: Mesure avant/après une optimisation de build Rust (temps médian, pic mémoire, taille de target/) selon la méthode HOPLA. À utiliser pour prouver un gain, avant de valider une recette ou de rapporter une économie.
---

# HOPLA — benchmark

Méthode complète : `docs/benchmark-methodology.md`. Points clés ci-dessous.

## Règles
- Variantes **entrelacées** (A B, B A...) sur la même machine ; au moins 5 exécutions par variante ; on garde la médiane.
- Chaque variante a son propre target-dir (`~/.cache/hopla/bench-target/...`) forcé par le script. **Ne jamais lancer `cargo clean` à la main** : avec un `build.target-dir` global, cela viderait le cache de tous les projets.
- Projets de référence uniquement (`scripts/benchmark/fetch-refs.sh`), ou le projet de l'utilisateur avec son accord.
- Gain déclaré seulement si `significant: true` (IC 95 % qui exclut 0). Sinon : « pas de gain démontré ».
- Un build qui échoue invalide la série.

## Étapes
1. Demander l'accord : les builds à froid répétés coûtent du temps CPU.
2. `cargo fetch` d'abord, puis mesurer avec `--offline` : le réseau n'entre pas dans la mesure.
3. Exprimer l'optimisation en variables d'environnement quand c'est possible (sans modifier le projet) :
   `python3 -I scripts/benchmark/bench.py --scenario cold --project <nom@tag> --cwd <projet> --runs 5 --cold --variant base --variant 'opt=CARGO_PROFILE_DEV_DEBUG=line-tables-only' --out catalog/benchmarks/<id>/<projet>-cold.json -- cargo build --offline`
   Pour l'incrémental : `--prepare 'touch src/main.rs'` sans `--cold`.
4. Rapport : médianes, écart en s et en %, IC 95 %, environnement, gouverneur CPU (`powersave` augmente le bruit).
5. Pour une recette : recopier `variants.<nom>.benchmark` dans `benchmark_before` et `benchmark_after`, avec `raw_results` pointant vers le fichier JSON.
