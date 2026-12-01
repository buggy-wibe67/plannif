# Spécification fonctionnelle (V1)

Logiciel de création et de gestion des emplois du temps d'un collège français. Hors ligne,
sans compte, interface en français.

## Périmètre V1

- Projet d'établissement (nom, année scolaire), classes par niveau (6e, 5e, 4e, 3e).
- Matières, volumes horaires, durées de séance, couleurs, libellés courts.
- Jours, horaires, créneaux fermés, pause du midi.
- Cycle de deux semaines (paire / impaire).
- Édition manuelle, génération automatique, contrôle des contraintes.
- Sauvegarde, réouverture, duplication, export / import JSON.

**Hors périmètre V1** (affiché dans l'aide) : professeurs (services, disponibilités),
salles, groupes, cours partagés, vacances et dates réelles, récréations.

## Classes

- Assistant : nom, année, nombre de classes de chaque niveau (0 à 30).
- Noms automatiques : `6A, 6B, 6C… 6Z, 6AA…` ; renommage (nom unique, non vide), ajout,
  suppression. Une suppression qui efface des cours exige une confirmation
  (`CONFIRMATION_REQUISE`).

## Matières et volumes

- Profil de départ modifiable (volumes hebdomadaires moyens) :

| Matière | 6e | 5e | 4e | 3e |
|---|---|---|---|---|
| Français | 4h30 | 4h30 | 4h30 | 4h |
| Mathématiques | 4h30 | 3h30 | 3h30 | 3h30 |
| Histoire-géographie et EMC | 3h | 3h | 3h | 3h30 |
| LV1 | 4h | 3h | 3h | 3h |
| LV2 | — | 2h30 | 2h30 | 2h30 |
| SVT et physique-chimie | 3h | — | — | — |
| SVT | — | 1h30 | 1h30 | 1h30 |
| Physique-chimie | — | 1h30 | 1h30 | 1h30 |
| Technologie | — | 1h30 | 1h30 | 1h30 |
| Arts plastiques | 1h | 1h | 1h | 1h |
| Éducation musicale | 1h | 1h | 1h | 1h |
| EPS | 4h | 3h | 3h | 3h |
| **Total** | **25h** | **26h** | **26h** | **26h** |

- 6e : bloc commun de sciences de 3h, répartissable entre SVT et physique-chimie (écran
  Matières, « Répartir »).
- Modification par niveau, surcharge par classe (0 = non enseignée), ajout de matières ou
  d'accompagnements, couleur, libellé court (1 à 8 caractères).
- Volume hebdomadaire saisi tel que le volume du cycle (×2) soit un multiple du pas.
- Toutes les durées sont stockées en minutes entières.

## Calendrier et horaires

- Grille au pas de 30 minutes (`grid_step`, 15/30/60 acceptés par le modèle ; l'interface
  V1 travaille en 30 min).
- Initial : lundi à vendredi (samedi présent mais désactivé), 08h00–17h00.
- Chaque jour : activé ou non, ouverture, fermeture, créneaux fermés (ex. mercredi
  après-midi). Un cours peut finir exactement à l'heure de fermeture.
- Bornes des cours alignées sur la grille. Pas de récréation.

## Pause du midi

Pour chaque classe, chaque jour et **chaque semaine** comportant au moins un cours :

- il doit exister une plage libre continue d'au moins `min_duration` (90 min par défaut)
  **entièrement comprise** dans `[window_start, window_end]` (11h00–13h30 par défaut) ;
  aucun cours ne la chevauche ;
- cette plage peut se situer entre deux cours, **avant le premier cours** ou **après le
  dernier cours** (demi-journée travaillée) ; il n'y a plus de notion de « milieu de
  journée » (règle V2, remplace la convention V1) ;
- au pas de 30 min, pauses minimales possibles : 11h00–12h30, 11h30–13h00, 12h00–13h30 ;
  une pause plus longue est permise dans la fenêtre ; une reprise exactement à 13h30 est
  autorisée ;
- exemples valides : journée 08h00–12h00 seule (pause 12h00–13h30 après le dernier
  cours) ; journée 13h30–17h00 seule (pause avant le premier cours) ;
- exemples invalides : 11h30–12h30 seulement de libre ; journée 08h00–12h30 (il ne reste
  que 12h30–13h30) ;
- la pause **affichée** est la plus longue plage libre dans la fenêtre, uniquement
  lorsqu'elle sépare deux cours (journée complète) ; aucune pause n'est affichée pour
  une demi-journée ; elle peut différer selon la classe et la semaine ;
- le générateur, l'éditeur manuel et le validateur appliquent la même règle.

Projets V1 : les paramètres enregistrés (par ex. fenêtre 11h00–13h00) sont conservés tels
quels et restent modifiables dans « Paramètres et contraintes ». Avec la nouvelle règle,
une demi-journée finissant à 12h00 et une fenêtre 11h00–13h00 laisse moins de 90 min :
élargir la fenêtre à 13h30 si nécessaire.

Paramètres : durée minimale, début et fin de la fenêtre. Si la fenêtre est plus courte que
la durée minimale, l'écran Paramètres et les contrôles préalables l'expliquent avant toute
génération (`PARAM_DEJEUNER`).

## Durées des séances

- Distinctes du pas de grille ; définies par matière (`DurationRule` : durée, autorisée,
  heures de fin imposées).
- Profil initial : 60 min ; 90 min uniquement si la séance se termine à 11h30 ; 120 min
  pour l'EPS ; 30 min désactivées (activables par matière).
- Ex. : 10h00–11h30 (90 min) valide, suivi d'une pause 11h30–13h00 (ou plus longue) ; 08h00–09h30 refusé
  (`FIN_DE_SEANCE_NON_AUTORISEE`).
- Le générateur ne crée jamais de séance de 30 min si cette durée n'est pas autorisée.

## Semaines paires et impaires

- Occurrence d'un cours : toutes les semaines (même jour et horaire les deux semaines),
  semaine paire uniquement, semaine impaire uniquement.
- Les volumes sont des moyennes hebdomadaires : attendu sur le cycle = 2 × volume
  (4h30 → 9h ; 1h30 → 3h ; 2h30 → 5h). 1h30 peut s'obtenir avec 1h chaque semaine + 1h
  une semaine sur deux.
- Affichés : volume semaine paire, semaine impaire, moyenne, attendu et placé sur le cycle,
  restant.
- Les conflits sont vérifiés sur les semaines réellement concernées.
- Cycle abstrait : pas de dates réelles ni de vacances.

## Contraintes

Obligatoires (erreur, code stable, message en français, classes / cours / créneaux) :

| Code | Règle |
|---|---|
| `CHEVAUCHEMENT` | Pas de chevauchement pour une même classe sur une semaine commune. |
| `JOUR_FERME`, `HORS_HORAIRES`, `CRENEAU_FERME`, `HORS_GRILLE` | Jours, horaires, créneaux ouverts, alignement. |
| `DUREE_NON_AUTORISEE`, `FIN_DE_SEANCE_NON_AUTORISEE` | Durées autorisées par matière. |
| `PAUSE_DEJEUNER` | Pause du midi. |
| `VOLUME_DEPASSE` | Volume placé > attendu sur le cycle. |
| `VERROU_NON_RESPECTE` | Cours verrouillés conservés à l'identique par la génération. |
| `REFERENCE_INVALIDE` | Classe / matière existante. |

Incomplétude (`VOLUME_INCOMPLET`, gravité « incomplete ») : volume placé < attendu. Le
planning est alors **incomplet** (enregistrable, signalé comme tel), pas invalide.

Préférences (avertissements, pénalité ; jamais d'invalidité) : `PREF_TROUS` (trous hors
pause), `PREF_EQUILIBRE_SEMAINES` (écart paire / impaire au-delà de la tolérance, 1h par
défaut), `PREF_MATIERE_MEME_JOUR` (plusieurs séances d'une matière le même jour),
`PREF_JOURNEE_ETALEE` (≤ 2h de cours étalées sur ≥ 4h).

État d'un planning : **complet** (aucune erreur, tous volumes placés), **incomplet**,
**invalide**.

## Édition manuelle

- Ajout (clic sur une case ou bouton), modification et suppression par formulaire,
  déplacement par glisser-déposer ou par formulaire (jour, début, durée, occurrence).
- Toute modification est revalidée en Rust ; si elle introduit une nouvelle violation
  obligatoire, elle est **refusée** avec l'explication et la position précédente est
  conservée. Un dépassement de volume est refusé.
- Verrouillage par cours ou pour toute la classe ; un cours verrouillé ne peut être ni
  déplacé ni supprimé avant déverrouillage (`COURS_VERROUILLE`).

## Génération

- Périmètre : classe sélectionnée ou toutes les classes ; les autres classes sont
  inchangées. Cours verrouillés conservés, cours non verrouillés du périmètre remplacés.
- Contrôles préalables (paramètres, capacités, durées, verrous) affichés avant le lancement.
- Exécution en arrière-plan, limite de temps configurable (20 s par défaut), annulation.
- Le planning existant reste inchangé jusqu'à **Accepter** ; aperçu possible ; refus si le
  projet a été modifié entre-temps (`PROJET_MODIFIE`).
- Résultats distingués : solution complète valide ; proposition partielle (heures non
  placées, impossibilité démontrée) ; impossibilité démontrée ; limite de temps atteinte
  sans solution complète (« ce n'est pas une preuve d'impossibilité ») ; annulation.
- Toute proposition est vérifiée par le validateur indépendant avant d'être présentée.

## Données

- Sauvegarde locale SQLite, réouverture, duplication, suppression.
- Export / import JSON versionné (classes, matières, paramètres, cours, occurrences,
  verrous). Une erreur d'import n'écrase pas le projet ouvert ; l'import crée un nouveau
  projet.
- Projet de démonstration : une classe par niveau, mercredi après-midi libéré, emploi du
  temps généré (`demo/college-demo.edt.json`).
