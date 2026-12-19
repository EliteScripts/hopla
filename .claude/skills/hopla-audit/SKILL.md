---
name: hopla-audit
description: Audite un projet Rust/Cargo en lecture seule pour repérer les coûts de compilation évitables (cache absent, profil dev, Docker, CI, taille de target/). À utiliser quand l'utilisateur veut savoir pourquoi ses builds sont lents ou coûteux, ou avant /hopla-optimize.
---

# HOPLA — audit

Diagnostic **local et en lecture seule**. Ne modifie rien, n'envoie rien.

## Étapes
1. Vérifier que le dossier contient un `Cargo.toml`. Sinon : dire que la V1 ne couvre que Cargo, s'arrêter.
2. Si `hopla` est installé (`command -v hopla`) : `hopla audit <chemin> --json`.
   Gros projet : ajouter `--no-target-size`.
   Sinon, faire les mêmes contrôles à la main : `rustc -V` ; `RUSTC_WRAPPER` et `build.rustc-wrapper` dans `.cargo/config.toml` (projet, parents, `~/.cargo`) ; `[profile.dev] debug` ; `Cargo.lock` ; Dockerfile (`cargo chef`, `--mount=type=cache`) ; `.github/workflows/*` (cache Cargo, `CARGO_INCREMENTAL`, nextest) ; `du -sh` du target-dir effectif.
3. Restituer un tableau court : constat, preuve, recette associée. Les tailles sont des mesures ; **aucun gain de temps n'est affirmé** sans benchmark.
4. Proposer `/hopla-optimize` pour les constats qui ont une recette.

## Interdits
- Ne pas lire `.env`, clés, jetons ou fichiers hors configuration de build.
- Ne pas lancer de build complet sans accord : c'est long et coûteux.
