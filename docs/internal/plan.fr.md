# Plan du mainteneur

Document interne, en français. Remplace `business-model.md`, `roadmap.md` et `maintainer/audit-gratuit.fr.md`.

## Ce que HOPLA vend
Du temps de build gagné, prouvé : des recettes **vérifiées et mesurées**, et l'outil qui les applique et en mesure le gain sur le projet du client.
La valeur est le temps passé à trouver, tester et mesurer chaque recette. HOPLA ne vend pas de tokens IA et ne mutualise aucun identifiant.

## Offre
| | Gratuit | Premium (en préparation) |
|---|---|---|
| Binaire | `audit`, `compare`, `apply`, `rollback`, `new`, `mcp` | le même binaire |
| Recettes | les recettes de base prouvées, intégrées au binaire | toutes les recettes, dès qu'elles sont prouvées |
| Livraison | téléchargement | un fichier signé Ed25519, `hopla premium install` ; aucun appel réseau |

Chaque recette premium devient gratuite à la date inscrite dans `catalog/premium.toml` (6 mois). Prix : non fixé.

Conformité (HCS-051) : l'abonnement Claude personnel du mainteneur sert à ses propres sessions de développement. Il ne sert jamais à un traitement automatisé ni à des clients. Toute IA automatisée passe par une clé API avec plafond de dépenses. À relire avant le lancement : https://code.claude.com/docs/en/legal-and-compliance

## Diagnostic franc
- Les conseils de build Rust sont déjà gratuits (Cargo book, Rust Performance Book, sccache, rust-cache). Un catalogue de texte se vendrait mal.
- Ce qui se vend : la **mesure sur le projet du client** (`hopla compare`, puis la CI avant / après) et le **temps gagné à ne pas chercher**.
- La cible qui paie : les équipes qui paient des minutes de CI. Un développeur solo paie peu.
- Le catalogue premium ne peut pas vivre dans un dépôt public : à séparer au renommage.

## Avant le lancement (mainteneur)
1. Choisir le nom, renommer le dépôt GitHub (ne pas le supprimer : les preuves CI pointent vers ses runs Actions).
2. Créer la vraie clé premium : `hopla catalog keygen <fichier>`, la garder hors du dépôt ; mettre la clé publique dans la variable `HOPLA_PREMIUM_PUBKEY` du dépôt.
3. Choisir la distribution du fichier premium (par exemple un palier GitHub Sponsors qui donne accès à un dépôt privé) et le lien `HOPLA_UPGRADE_URL`.
4. Statut micro-entreprise, puis paiement par un « merchant of record » qui gère la TVA UE.

## Test de marché : audits gratuits
But : savoir en 2 à 3 semaines si des équipes paient. Décision fixée **avant** de commencer.
- 20 audits proposés, au moins 10 réalisés.
- **Go** : au moins 3 équipes acceptent un prix. **Pivot** : 1 ou 2, changer l'offre. **Stop** : 0, l'outil reste un projet libre.

Déroulé, toujours chez eux, rien ne sort de leur machine :
1. `hopla audit --report > audit.md`, lu ensemble.
2. `hopla compare --runs 3` : leur gain, sur leur machine.
3. `hopla apply <recette>` (diff), puis `--yes` sur une branche (compile et teste, annule en cas d'échec).
4. CI : durée de 5 exécutions avant / après (onglet Actions). Leur chiffre, pas le nôtre.
5. Annoncer le prix, noter la réponse exacte.

Règles : jamais de promesse de gain avant leur mesure ; jamais d'accès à leurs secrets ; jamais de push sans demande écrite ; facturation seulement avec un SIRET. Message de contact : jamais en masse.

| Date | Équipe | Recettes applicables | Gain mesuré chez eux | Prix annoncé | Réponse |
|---|---|---|---|---|---|

## Recettes : état et pistes
Le statut réel est calculé par `hopla catalog status` ; ce tableau ne fait que résumer les décisions.

| Piste | Résultat |
|---|---|
| `rust-sccache-local`, `rust-dev-debuginfo-reduce`, `rust-ci-rust-cache`, `rust-ci-sccache` | verified, gratuites |
| `rust-dev-deps-no-debuginfo`, `rust-ci-debuginfo-off` | tested, premium ; 2e relecture (Gemini) à refaire |
| `rust-dev-split-debuginfo` | tested, premium ; gardée tested : 1 mesure significative sur 8 |
| cargo-chef (Docker) | étude : −27,5 % en CI, mais réécrire un Dockerfile n'est pas une modification déclarative sûre |
| `CARGO_INCREMENTAL=0` en CI | abandonnée : Cargo le fait déjà quand `CI` est défini |
| `build-override` opt-level | rejetée : builds à froid +80 à +151 % |
| linker rapide | lld est le défaut sur x86_64 Linux depuis Rust 1.90 ; l'audit signale seulement un override |
| à explorer | doublons de dépendances, cargo-nextest, unification des features d'un workspace, `cargo build --timings` |

Écartées par principe : tout réglage qui rend le binaire de release plus lent (codegen-units, incremental en release).
