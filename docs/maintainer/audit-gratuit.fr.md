# Audits gratuits : le test de marché

But : savoir en 2 à 3 semaines si des équipes Rust paient pour HOPLA. Décision fixée **avant** de commencer.

## Critère de décision
- 20 audits proposés, au moins 10 réalisés.
- **Go** : au moins 3 équipes acceptent un prix (mission ou abonnement) après l'audit.
- **Pivot** : 1 ou 2 → changer l'offre (cible, prix, livrable) avant tout nouvel investissement.
- **Stop** : 0 → l'outil reste un projet libre, pas une entreprise.

## Qui contacter
Équipes Rust avec une CI GitHub Actions active : startups et PME Rust, mainteneurs de crates très utilisées, équipes infra/outils. Une personne qui voit la facture CI ou l'attente des développeurs.

## Message (à adapter, jamais en masse)
> Bonjour, je développe HOPLA, un outil qui trouve et applique des réglages de build Rust prouvés (sources officielles, mesures A/B publiques). Sur le projet open source typos, le cache de compilation en CI a réduit le build de 58 à 66 % selon l’outil. Je propose un audit gratuit de votre dépôt : un rapport en 10 minutes, sans rien modifier. Intéressé ?

## Déroulé
1. **Lecture seule, chez eux** : ils lancent `hopla audit --report > audit.md` (aucune donnée ne sort de leur machine). Ou, avec leur accord écrit, sur un clone de leur dépôt public.
2. Lire le rapport ensemble : recettes applicables, statut, meilleur gain mesuré.
3. Proposer d'appliquer : `hopla apply <recette>` (aperçu), puis `--yes --verify` sur une branche.
4. **Mesurer chez eux** : durée de 5 exécutions CI avant / après (onglet Actions). Leur chiffre, pas le nôtre.
5. Annoncer le prix, noter la réponse exacte (oui / non / pourquoi).

## Règles
- Jamais de promesse de gain avant leur mesure.
- Jamais d'accès à leurs secrets ; jamais de push sur leur dépôt sans demande écrite.
- Facturation seulement avec un SIRET.

## Suivi (une ligne par audit)
| Date | Équipe | Recettes applicables | Gain mesuré chez eux | Prix annoncé | Réponse |
|---|---|---|---|---|---|
