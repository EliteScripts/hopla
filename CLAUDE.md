# HOPLA — consignes pour Claude Code

Produit : catalogue de recettes d'optimisation vérifiées, plus le moteur local Rust qui les détecte, les applique et mesure le gain. V1 : Rust/Linux uniquement.

## Commandes
- Tests : `cargo test` ; lint : `cargo clippy --all-targets -- -D warnings` ; format : `cargo fmt --check`
- Catalogue : `cargo run -q -- catalog validate` puis `cargo run -q -- catalog index` (l'index est vérifié en CI par `index --check`)
- Audit : `cargo run -q -- audit <chemin>`

## Règles non négociables
1. **Aucun chiffre inventé.** Une économie est `measured` (benchmarks avant/après dans la recette), `estimated` (méthode dans `note`) ou `unknown` (`value: null`). `hopla catalog validate` l'impose.
2. **Jamais `status: verified` sans preuve** : benchmarks d'au moins 3 exécutions, même projet, même environnement, `validation_tests` passés. Une recette écrite en session est `proposed`.
3. **Sources** : chaque recette cite des URL https vérifiées (HTTP 200) et la licence du code tiers. Ne pas copier de contenu tiers sous licence incompatible.
4. **Réutiliser l'existant** (sccache, cargo-chef, rust-cache, nextest) : HOPLA est une couche de diagnostic et de connaissance, pas un nouveau système de build.
5. **Audit en lecture seule** : on lit seulement les fichiers de configuration de build ; jamais `.env`, ni secrets, ni code client transmis.
6. **Conformité Anthropic** : ne jamais utiliser l'OAuth Claude personnel du mainteneur dans un traitement automatisé ou au service de clients. L'IA automatisée (CI, enrichissement) passe par une clé API dédiée avec plafond de dépenses, et reste facultative. Chaque client utilise sa propre authentification IA.
7. **Pas de commit ni de push** sans demande explicite.

## Conventions
- Code et commentaires en français ; identifiants en anglais.
- Changement du format de recette : modifier ensemble `recipe.rs`, `schemas/recipe.schema.json` et `SCHEMA_VERSION`. Le test `schema_aligne_sur_struct` doit passer.
- Nouvelle règle d'audit : identifiant stable, preuve dans `evidence`, renvoi vers une recette, et un test sur `tests/fixtures/`.
- Pas de dépendance sans justification (coût, maintenance, sécurité). Versions épinglées dans `Cargo.lock`.
