---
name: hopla-cache
description: Analyse et configure les caches de compilation Rust adaptés au contexte (sccache en local, cargo-chef pour Docker, rust-cache ou sccache en GitHub Actions), en réutilisant les outils existants. À utiliser quand l'utilisateur parle de cache, de recompilations inutiles ou de builds CI/Docker lents.
---

# HOPLA — caches

HOPLA ne réinvente aucun cache : il choisit et règle les outils existants.

## Choisir selon le contexte
| Contexte | Outil | Recette |
|---|---|---|
| Poste local, plusieurs projets ou `cargo clean` fréquents | sccache (`build.rustc-wrapper`) | `rust-sccache-local` |
| Image Docker | cargo-chef (couche des dépendances) ou `RUN --mount=type=cache` | `rust-docker-cargo-chef` |
| GitHub Actions | Swatinem/rust-cache, ou sccache avec backend GHA | `rust-ci-cache` |

## Étapes
1. `hopla audit` (ou /hopla-audit) pour connaître l'état actuel, y compris le target-dir effectif.
2. Charger **une seule** recette (`hopla catalog get <id>`) et vérifier sa compatibilité.
3. Montrer le diff et le retour arrière, puis attendre l'accord avant de modifier un fichier.
4. Vérifier : `sccache --show-stats` (des hits au second build), ou bien le cache restauré dans les logs CI, ou bien la couche dépendances réutilisée par `docker build`.

## Limites à rappeler
- sccache ne met pas en cache les crates compilées en incrémental (membres du workspace en profil dev).
- Jamais de partage de `target/` entre machines ou clients : uniquement des caches dont la clé couvre toolchain, cible et `Cargo.lock`.
- Un cache consomme du disque : afficher sa taille maximale.
