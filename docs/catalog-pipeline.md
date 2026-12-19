# Alimenter le catalogue intelligemment

Principe : **partir de la demande, pas de l'offre.** On écrit d'abord les recettes que les audits réclament, et on n'en publie aucune sans preuve.

## Le circuit

```mermaid
flowchart LR
  subgraph E["1 - Entrées"]
    V["Veille auto<br/>GitHub Actions<br/>versions, changelogs, liens"]
    S["Tes sessions Claude Code<br/>problème réel résolu"]
    A["Audits hopla<br/>constat sans recette = trou"]
  end
  subgraph T["2 - Tri"]
    D{"Doublon ?<br/>catalog search"}
    P["Backlog priorisé<br/>fréquence x gain / effort"]
  end
  subgraph F["3 - Fabrication"]
    R["Rédaction<br/>/hopla-contribute<br/>status proposed"]
    B["Preuve<br/>bench.py sur 3 projets réf.<br/>tests OK, status testing"]
    H{"Ta revue<br/>gain > bruit ?"}
  end
  subgraph U["4 - Distribution"]
    C[("Catalogue<br/>verified + sha256")]
    X["Abonnés<br/>CLI, Skills, MCP"]
  end
  V --> D
  S --> D
  A --> D
  D -- oui --> M["Enrichir la recette existante"]
  D -- non --> P
  P --> R --> B --> H
  H -- oui --> C --> X
  H -- non --> J["rejected<br/>la raison est gardée"]
  X -. "réutilisations, économies mesurées" .-> P
  V -. "nouvelle version rustc ou outil" .-> B
```

## Les statuts d'une recette

```mermaid
stateDiagram-v2
  [*] --> proposed: rédigée et sourcée
  proposed --> testing: benchmarks lancés
  testing --> verified: gain prouvé, tests OK, revue humaine
  testing --> rejected: pas de gain ou régression
  verified --> testing: nouvelle version majeure, re-benchmark
  verified --> deprecated: obsolète
```

## Qui fait quoi
| Étape | Qui | Coût |
|---|---|---|
| Veille : versions, liens, recettes périmées | GitHub Actions, déterministe | gratuit |
| Repérer les trous | `hopla audit` (constats sans recette) | gratuit |
| Rédiger | toi, en session Claude Code interactive | ton abonnement, usage autorisé |
| Prouver | `bench.py`, en local ou en CI | CPU |
| Valider | toi, revue de PR | 15 min par recette |
| IA automatisée (facultatif, plus tard) | clé API dédiée et plafonnée, sortie = PR `proposed` | budget fixé |

## Routine réaliste (5 à 10 h par semaine)
- **Lundi (automatique)** : issues ouvertes par la veille, à lire en 10 minutes.
- **1 session** : rédiger 1 ou 2 recettes en tête du backlog.
- **1 session** : benchmarker et passer en `verified` ce qui est prouvé.
- Objectif : **1 recette vérifiée par semaine**, soit environ 50 par an, toutes prouvées. Mieux que 500 recettes non prouvées.
