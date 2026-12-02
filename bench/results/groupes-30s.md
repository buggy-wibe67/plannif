# Mesures V2.3 — groupes, dédoublements, alignements (limite 30 s)

Mesures du 2026-12-02 sur le poste **ServeurIA** (Debian 13, Intel(R) Core(TM) i7-4710HQ CPU @ 2.50GHz, 8 fils),
Rust 1.99.0, profil `--release`. Une seule exécution par ligne : les temps varient
d'une exécution à l'autre (les résultats et scores sont reproductibles, graines fixes).

## Jeux avec groupes

`cargo run --release -p edt-core --example groups_bench -- 30000`

Jeux `defaults::groups_project(paires)` : paires de classes de 5e découpées en
demi-groupes (12 + 13 élèves), dédoublement sciences / technologie aligné (deux
alignements par classe : SVT ∥ technologie puis technologie ∥ SVT), 30 min de chaque
matière en classe entière, barrette de LV2 (espagnol ∥ allemand) commune à chaque paire
de classes (2 séances alignées + 1h libre), professeurs partagés (`demo_staffing`,
18h max), salles partagées (laboratoires et ateliers de 28 places, un gymnase pour 4
paires), mode avec professeurs et avec salles. « Amélioration non » = effort 0
(première solution complète seulement).

| Jeu | Classes | Groupes | Alignements | Amélioration | Résultat | 1re solution (ms) | Total (ms) | Erreurs | Incomplets | Score |
|---|---|---|---|---|---|---|---|---|---|---|
| groupes-2 | 2 | 6 | 5 | non | Complete | 6 | 7 | 0 | 0 | 330 |
| groupes-2 | 2 | 6 | 5 | oui | Complete | 7 | 1656 | 0 | 0 | 20 |
| groupes-4 | 4 | 12 | 10 | non | Complete | 20 | 21 | 0 | 0 | 897 |
| groupes-4 | 4 | 12 | 10 | oui | Complete | 20 | 2900 | 0 | 0 | 56 |
| groupes-8 | 8 | 24 | 20 | non | Complete | 72 | 74 | 0 | 0 | 1872 |
| groupes-8 | 8 | 24 | 20 | oui | Complete | 72 | 5413 | 0 | 0 | 153 |
| groupes-16 | 16 | 48 | 40 | non | Complete | 288 | 295 | 0 | 0 | 4035 |
| groupes-16 | 16 | 48 | 40 | oui | Complete | 287 | 9871 | 0 | 0 | 362 |

Tous les résultats sont des solutions complètes, revalidées par le validateur
indépendant (0 erreur, 0 incomplétude : volumes par enseignement et par population,
séances alignées complètes).

Constat pendant la mise au point : avec un **seul gymnase** pour 16 classes (48h d'EPS
par semaine pour ≈ 31h30 ouvertes), la génération atteint la limite de 30 s et
l'annonce comme « limite de temps atteinte » (69 incomplétudes), **jamais** comme une
impossibilité démontrée. Aucun contrôle préalable ne mesure encore la capacité totale
d'une salle face aux enseignements qui ne peuvent utiliser qu'elle (voir TODO).

## Non-régression sur les jeux sans groupes (même poste, V2.2 contre V2.3)

V2.2 = commit `8368d80` compilé dans un arbre de travail séparé ; V2.3 = cette branche.

`cargo run --release -p edt-core --example rooms_bench -- 30000`

| Jeu | V2.2 1re sol. / total (ms) | V2.3 1re sol. / total (ms) | Score V2.2 | Score V2.3 |
|---|---|---|---|---|
| salles-8 | 54 / 2840 | 60 / 3117 | 73 | 73 |
| salles-16 | 221 / 5584 | 258 / 6485 | 157 | 157 |
| salles-24 | 1517 / 10205 | 1917 / 11882 | 277 | 277 |

`cargo run --release -p edt-core --example quality -- 30000` (jeux de `bench/datasets`)

| Jeu | V2.2 1re sol. / total (ms) | V2.3 1re sol. / total (ms) | Score V2.2 | Score V2.3 |
|---|---|---|---|---|
| specialises-4 | 6 / 1525 | 7 / 1707 | 34 | 34 |
| specialises-16 | 27 / 4789 | 32 / 5777 | 213 | 213 |
| specialises-36 | 66 / 10703 | 84 / 12964 | 424 | 424 |
| impossible-16 | — / 1 | — / 2 | 48 | 48 |
| impossible-16 (partielle) | 13 / 2611 | 16 / 3031 | 98 | 98 |

Tous les indicateurs de qualité (trous, amplitudes, écarts, répétitions,
fractionnements, score, pénalité du validateur) sont **identiques** entre V2.2 et
V2.3 sur ces jeux : une classe non découpée est une population, les mêmes solutions
sont trouvées. Le coût est en temps : environ +10 à +30 % (calculs par population
et par cours d'unité, même pour une seule population). Aucune capacité au-delà de
ces jeux n'est annoncée.
