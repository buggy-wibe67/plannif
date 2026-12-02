# Banc d'essai de qualité (V2.1)

Jeux de données **reproductibles** pour mesurer la rapidité et la qualité du générateur en
mode « avec professeurs ». Ils sont construits par `edt_core::benchsets` (graine fixe) et
exportés dans `datasets/` (un test vérifie que les fichiers correspondent au code).

| Jeu | Classes | Professeurs | Particularités |
|---|---|---|---|
| `specialises-4` | 4 | 11 | professeurs spécialisés partagés (≤ 18h), mercredi après-midi fermé, demi-journées indisponibles, exceptions paire/impaire, 4 séances d'EPS verrouillées |
| `specialises-16` | 16 | 25 | idem |
| `specialises-36` | 36 | 56 | idem |
| `impossible-16` | 16 | 33 | deux équipes indépendantes (6e+5e, 4e+3e) ; un professeur de mathématiques de la seconde n'est disponible que le lundi matin : impossibilité démontrée pour 8 classes |

Ces jeux sont distincts du projet de démonstration (professeurs plus polyvalents).

## Reproduire les mesures

```bash
# Mesures (limite de 30 s couvrant recherche + amélioration)
EDT_QUALITY_JSON=bench/results/mesure.json cargo run --release -p edt-core --example quality -- 30000

# Un seul jeu, ou un autre effort d'amélioration (itérations par séance, défaut 50000)
EDT_EFFORT=20000 cargo run --release -p edt-core --example quality -- 30000 specialises-16

# Régénérer les fichiers de données
cargo run --release -p edt-core --example quality -- --export bench/datasets
```

Le résultat est déterministe tant que la limite de temps n'interrompt pas l'amélioration
(graines fixes ; seule l'horloge peut écourter la recherche). Les indicateurs sont définis
dans `crates/edt-core/src/metrics.rs`.

## Résultats enregistrés

- `results/avant-propositions/` : propositions du générateur V2 (commit `37450cc`, avant
  modification, limite de 30 s), avec leurs temps.
- `results/avant-30s.*` : ces propositions évaluées avec les indicateurs actuels
  (`--evaluate results/avant-propositions`), pour comparer à définitions identiques.
- `results/apres-30s.*` : générateur V2.1 (mêmes jeux, même limite de 30 s).

Mesures effectuées dans l'environnement cloud de la session Claude (Intel Xeon, 2 vCPU,
Ubuntu 24.04, Rust 1.97), **pas** sur le poste de développement.
