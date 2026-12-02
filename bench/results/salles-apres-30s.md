Limite : 30000 ms — après correction 2 (retour arrière sur les salles) et salles attitrées,
même machine, mêmes jeux que salles-avant-30s.md (aucune salle attitrée dans ces jeux).
Score = pénalité des préférences (plus bas = mieux). Mesures ponctuelles, non garanties.

Version livrée (5 premiers tours courts sans alternative de salle, puis toutes les alternatives) :

| Jeu | Classes | Salles | Résultat | 1re solution (ms) | Total (ms) | Cours sans salle | Erreurs | Score |
|---|---|---|---|---|---|---|---|---|
| salles-8 | 8 | 16 | Complete | 27 | 1608 | 0 | 0 | 73 |
| salles-16 | 16 | 28 | Complete | 111 | 3272 | 0 | 0 | 157 |
| salles-24 | 24 | 38 | Complete | 816 | 5892 | 0 | 0 | 277 |

Variantes intermédiaires mesurées (1re solution / total / score) :
- alternatives de salles dès le premier tour, triées par score de position :
  salles-8 286/2155/54, salles-16 10677/14157/155, salles-24 13468/18585/272 ;
- alternatives dès le premier tour, salle préférée d'abord pour toutes les positions :
  salles-8 64/1720/73, salles-16 2946/6262/222, salles-24 5665/10792/349.
