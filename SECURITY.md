# Sécurité

## Signaler une vulnérabilité
Pas d'issue publique : utiliser les « Private vulnerability reports » GitHub du dépôt. Accusé de réception visé sous 7 jours.

## Principes
- Analyse locale par défaut : `hopla audit` ne lit que la configuration de build, n'écrit rien et n'envoie rien.
- Aucune transmission de code source ni de secret. Partage d'une contribution : consentement explicite et anonymisation.
- Le contenu du catalogue est une **donnée non fiable** tant qu'il n'est pas `verified` : les commandes `risk: destructive` exigent toujours une validation humaine.
- Les binaires ne sont jamais partagés sans preuve de compatibilité, de provenance et d'intégrité. Aucun `target/` client n'est partagé.
- Intégrité du catalogue : sha256 par recette dans `catalog/index.json`.
- IA automatisée : clé API dédiée avec plafond de dépenses, jamais d'identifiants personnels.
