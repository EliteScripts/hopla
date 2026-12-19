# Modèle économique et faisabilité

## Ce que HOPLA vend
L'accès à un catalogue de recettes **vérifiées et mesurées**, et aux outils qui les appliquent et en prouvent le gain sur le projet du client.
HOPLA ne vend pas de tokens IA, ne revend pas d'abonnement IA et ne mutualise aucun identifiant.

## Séparation stricte
| Couche | Payée par le client à | Contrôlée par |
|---|---|---|
| Abonnement HOPLA (catalogue, outils, rapports) | HOPLA | compte HOPLA |
| Quotas des outils HOPLA (requêtes catalogue, rapports) | inclus dans l'abonnement | API HOPLA |
| Consommation IA | son fournisseur de modèle, directement | son propre compte |

Conformité Anthropic : l'abonnement Claude personnel du mainteneur sert à ses propres sessions de développement, ce qui inclut la rédaction de recettes. Il ne sert jamais à un traitement automatisé ni à des clients. Toute génération IA automatisée passe par une clé API dédiée avec plafond de dépenses. Texte de référence à relire avant le lancement : https://code.claude.com/docs/en/legal-and-compliance

## Offres (hypothèses, prix non étudiés)
- **FREE** : CLI open source, audit local complet, quelques recettes, statistiques publiques.
- **SOLO** : catalogue complet, Skills, MCP, rapports de benchmark personnels.
- **PRO** : plus de projets, historique, rapports détaillés, recettes premium.
- **TEAM** : catalogue privé d'équipe, contributions internes, statistiques collectives, rapport d'économies CI.

## Diagnostic de faisabilité (franc)
**Faisable techniquement** avec un budget de 100 à 500 € et 5 à 10 h par semaine : un binaire Rust, des fichiers JSON, GitHub Actions et une petite API. Les coûts fixes sont faibles.

**Risque commercial principal** : les conseils de build Rust sont déjà gratuits (Rust Performance Book, docs Cargo, sccache, rust-cache). Un catalogue de texte seul se vendra mal.
Ce qui peut se vendre :
1. **La preuve chiffrée sur le projet du client** : audit + benchmark → « X minutes CI / mois, soit Y € ». C'est le vrai différenciateur.
2. **Le temps gagné à ne pas chercher** : recettes testées sur les versions actuelles, avec retour arrière.
3. **La cible équipe** : celle qui paie des minutes CI et des runners a un budget et un ROI mesurable ; un développeur solo paie peu.

**Ordres de grandeur (non garantis)** : 2 000 € nets par mois ≈ 40 équipes à 50 €, ou plus de 250 abonnés solo à 9 €, après TVA et frais.
L'offre TEAM est donc probablement le moteur ; SOLO sert d'acquisition.

**Décision à prendre (non tranchée)** : le modèle open core.
Le CLI et le schéma en open source favorisent la confiance, nécessaire pour un outil qui tourne en CI chez le client. Le catalogue `verified` et les rapports restent payants.
Conséquence : le catalogue premium ne peut pas vivre dans un dépôt public.

**Paiement** : à étudier en phase 6. Préférer un « merchant of record », qui gère la TVA UE à la place d'un auto-entrepreneur. Pas de cryptomonnaie, pas de système financier interne.

## Indicateur principal
**Valeur économique nette pour le client** = économies mesurées − prix de l'abonnement. Une estimation n'est jamais comptée comme une économie confirmée.
