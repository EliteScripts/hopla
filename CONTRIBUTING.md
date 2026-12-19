# Contribuer

1. Chercher un doublon : `hopla catalog search "<mots>" --all`.
2. Écrire `catalog/recipes/<id>.json` selon `schemas/recipe.schema.json`, avec `status: proposed`. La Skill `/hopla-contribute` guide la rédaction.
3. Joindre les preuves : sources https, tests de validation, et benchmarks bruts sous `catalog/benchmarks/<id>/` si une économie est déclarée `measured` (méthode : `docs/benchmark-methodology.md`).
4. `hopla catalog validate && hopla catalog index`, puis ouvrir une PR.

Seul un mainteneur passe une recette en `verified`, après reproduction des mesures.
Ne pas soumettre : de code client, de secrets, de chemins ou noms internes, de chiffres non mesurés présentés comme acquis.

La réputation des contributeurs (prévue) dépendra de la validation, de la reproductibilité, de la réutilisation réelle et des économies mesurées, jamais du volume. Elle n'est ni monétaire ni transférable.
