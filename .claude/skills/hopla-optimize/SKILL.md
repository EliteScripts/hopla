---
name: hopla-optimize
description: Cherche dans le catalogue HOPLA la recette adaptée à un constat d'audit ou à un problème de compilation Rust, puis l'applique avec accord, retour arrière et vérification. À utiliser après /hopla-audit ou quand l'utilisateur demande d'accélérer ses builds.
---

# HOPLA — optimiser

Le catalogue d'abord, l'analyse coûteuse ensuite.

## Étapes
1. Chercher, sans charger tout le catalogue :
   `hopla catalog search "<mots>" --language rust` (ou via le MCP `hopla_search` s'il est connecté).
   Sans `hopla` : lire `catalog/index.json`, puis seulement la recette retenue.
2. `hopla catalog get <id>`. Vérifier : `compiler_version`, `operating_system`, `dependencies`, `status`.
   - `verified` : appliquer selon la recette.
   - `proposed` ou `testing` : le dire à l'utilisateur ; l'appliquer comme expérience, avec mesure avant/après.
   - `deprecated` ou `rejected` : ne pas appliquer.
3. Avant toute modification : montrer les changements et la procédure de retour arrière (`rollback_instructions`), puis attendre l'accord.
   Une commande `risk: destructive` exige toujours un accord explicite, même si un accord général a été donné.
4. Appliquer, puis lancer les `validation_tests` (au minimum `cargo build` et `cargo test`).
5. Proposer `/hopla-benchmark` pour chiffrer le gain. Sans mesure, parler d'un gain **attendu**, jamais obtenu.

## Aucune recette ne correspond
Le dire. Diagnostiquer normalement ; si une solution est trouvée et vérifiée, proposer `/hopla-contribute`.
