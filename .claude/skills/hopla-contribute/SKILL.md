---
name: hopla-contribute
description: Transforme une optimisation découverte et vérifiée en recette standardisée du catalogue HOPLA (JSON conforme au schéma), anonymisée, sourcée et validée. À utiliser quand l'utilisateur veut ajouter une solution au catalogue.
---

# HOPLA — contribuer

## Conditions préalables, sinon refuser poliment
- La solution vient d'une source vérifiable en https : documentation officielle, dépôt, issue.
- Elle a été appliquée au moins une fois, avec tests passés.
- Le contributeur consent explicitement au partage.

## Étapes
1. Partir d'une recette existante comme modèle : `catalog/recipes/rust-dev-debuginfo-reduce.json`. Le format est défini par `schemas/recipe.schema.json`.
2. Remplir : l'id en kebab-case, égal au nom de fichier ; le problème ; le diagnostic ; la solution ; les étapes ; les commandes avec leur `risk` ; `rollback_instructions` ; `validation_tests` ; `source_urls` ; la licence (et celle du code tiers cité).
3. Économies : `measured` uniquement avec des benchmarks avant/après (voir /hopla-benchmark). `estimated` exige la méthode dans `note`. Sinon `unknown` avec `value: null`. **Ne jamais inventer un chiffre.**
4. `status: proposed`. Seul un mainteneur passe une recette en `verified`.
5. Anonymiser : aucun chemin personnel, nom d'hôte, nom de dépôt privé, secret ou extrait de code client.
6. Vérifier : `hopla catalog validate`, puis `hopla catalog index` et `hopla catalog index --check`.
7. Avant d'écrire, chercher un doublon : `hopla catalog search "<mots>" --all`. S'il existe, enrichir la recette existante.
8. Proposer une PR. Ne pas committer ni pousser sans demande explicite.
