Limite : 30000 ms — après correction 2 (retour arrière sur les salles), même machine, même jeu que salles-avant-30s.md.
Score = pénalité des préférences (plus bas = mieux). Mesures ponctuelles, non garanties.

| Jeu | Classes | Salles | Résultat | 1re solution (ms) | Total (ms) | Cours sans salle | Erreurs | Score |
|---|---|---|---|---|---|---|---|---|
| salles-8 | 8 | 16 | Complete | 64 | 1720 | 0 | 0 | 73 |
| salles-16 | 16 | 28 | Complete | 2946 | 6262 | 0 | 0 | 222 |
| salles-24 | 24 | 38 | Complete | 5665 | 10792 | 0 | 0 | 349 |

Variante intermédiaire (alternatives de salles triées d'abord par score de position) :
salles-8 286/2155/54, salles-16 10677/14157/155, salles-24 13468/18585/272 (1re solution/total/score).
Version retenue : salle préférée d'abord pour toutes les positions, alternatives ensuite (1re solution plus rapide).
