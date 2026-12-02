# Spécification fonctionnelle (V2.3.1 + parcours simplifié)

Logiciel de création et de gestion des emplois du temps d'un collège français. Hors ligne,
sans compte, interface en français.

## Périmètre

V1 :

- Projet d'établissement (nom, année scolaire), classes par niveau (6e, 5e, 4e, 3e).
- Matières, volumes horaires, durées de séance, couleurs, libellés courts.
- Jours, horaires, créneaux fermés, pause du midi.
- Cycle de deux semaines (paire / impaire).
- Édition manuelle, génération automatique, contrôle des contraintes.
- Sauvegarde, réouverture, duplication, export / import JSON.

V2 :

- Correction de la pause du midi (fenêtre 11h00–13h30, sans notion de milieu de journée).
- Professeurs (matières, disponibilités par semaine, objectif de service informatif,
  salle attitrée facultative).
- Affectation des enseignements (un professeur par matière et par classe), services.
- Contraintes des professeurs ; génération coordonnée entre les classes ; vue par
  professeur.

V2.2 : salles, exports. V2.3 : populations, groupes, cours communs à plusieurs classes,
dédoublements et alignements (voir plus bas).

**Hors périmètre** (affiché dans l'aide) : enseignements partagés entre plusieurs
professeurs (co-intervention), plusieurs salles pour un cours, vacances et dates réelles,
récréations, versions web et mobile.

## Parcours simplifié (préparation rapide)

Public : une gestionnaire de collège qui veut une première version rapidement.
Parcours principal : **Classes → Professeurs et répartition → Emplois du temps** ; les
autres fonctions sont dans « Réglages avancés » (matières et volumes, professeurs et
disponibilités, salles, groupes et alignements, affectations détaillées, paramètres et
poids) : secondaires à l'écran, **toujours appliquées** par la validation et la
génération.

### Création

- « Créer un collège » demande seulement le nom du projet et le nombre de classes de
  6e, 5e, 4e et 3e (0 à 30). Horaires, volumes et paramètres par défaut ; année scolaire
  déduite de la date.
- Récapitulatif avant création : classes, professeurs et salles créés, besoin et
  services proposés par matière, services hors plage, hypothèses. Création en **une
  opération** (projet enregistré, puis ouvert sur la répartition).
- Créés automatiquement : classes (6A, 6B…), professeurs par matière (« Français 1 »,
  « Français 2 »… ; une seule matière chacun, jamais de regroupement artificiel de
  matières), **une salle personnelle par professeur** (« Salle Français 1 », salle
  ordinaire sans capacité connue) rattachée comme **salle attitrée** (préférence, jamais
  imposée à une séance ; un laboratoire ou une installation sportive peut primer),
  première répartition. Mode avec salles activé, sans aucun besoin de salle spécialisée
  (les installations réelles restent à déclarer dans les réglages avancés). Noms
  modifiables.
- Sciences de 6e : le bloc commun de 3h est remplacé par 1h30 de SVT + 1h30 de
  physique-chimie (hypothèse affichée, modifiable dans « Matières ») ; il n'est pas
  compté en plus.

### Calcul des services

- Plage visée : **18h minimum, jusqu'à 21h** avec les heures supplémentaires —
  paramètres de planification de ce parcours (`Settings.staffing`, modifiables), pas une
  règle statutaire.
- Besoin d'une matière = somme des volumes hebdomadaires moyens (cycle paire / impaire)
  de ses enseignements. Un enseignement (classe ou groupe, matière) est un **bloc**
  confié à un seul professeur.
- Pour chaque matière, les nombres de professeurs k tels que 18h·k ≤ besoin ≤ 21h·k sont
  essayés du plus grand au plus petit (services les plus proches de 18h, sans création
  inutile) ; une recherche exacte cherche une répartition réelle des blocs (et des
  souhaits par niveau) avec chaque service dans la plage, en équilibrant les charges et
  en groupant les classes d'un même niveau.
- Plage inatteignable : aucune heure inventée, aucun volume modifié, aucun enseignement
  supprimé, jamais au-delà de 21h. Répartition utilisable proposée (le plus de services
  complets possible) ; services incomplets affichés (« 4h affectées, 14h manquantes pour
  atteindre la cible de 18h ») et expliqués : besoin inférieur à un service ; total qui
  ne se partage pas (« avec 3 professeurs, plus de 21h chacun ; avec 4, moins de 18h ») ;
  blocs qui ne se combinent pas (ex. 90 blocs de 2h30 : seuls 8 blocs = 20h tiennent dans
  la plage) ; limite de recherche atteinte (dit explicitement : ce n'est pas une preuve).
- Un service incomplet ou surchargé est une **alerte de préparation** : il ne bloque ni
  la validation, ni la génération, ni l'enregistrement.
- Distingués à l'écran : besoin total de la matière, service affecté, objectif de
  service, heures réellement placées.

### Répartition et ajustements

- Par professeur : matière, salle personnelle, classes attribuées, résumé par niveau
  (« 2 classes de 6e + 2 classes de 4e »), service, écart à la cible, alerte.
- Attribuer une classe précise (l'attribution devient **fixée**), transférer, retirer,
  fixer / libérer (🔒) ; souhait « n classes d'un niveau » (distinct d'une attribution
  nominative ; vérifié face aux classes disponibles et au maximum, refus expliqué ;
  appliqué au recalcul) ; ajouter un professeur (avec sa salle) ; renommer professeur et
  salle ; supprimer un professeur avec réattribution (à un collègue ou automatique) —
  les cours ne sont jamais effacés.
- Recalcul avec aperçu (attributions modifiées, professeurs à créer, cours déjà placés
  qui changeraient de professeur, explications) puis application ; les attributions
  fixées et celles des cours verrouillés ne changent jamais ; aucun professeur supprimé ;
  pas de doublon (noms « Matière n » uniques, un professeur par enseignement).
- Toutes ces modifications sont annulables.

### Nombre de classes après création

- « Classes » : nouveaux nombres par niveau → aperçu : classes ajoutées (noms suivants)
  ou retirées (les dernières du niveau, avec leurs cours), besoins modifiés, nouvelles
  attributions proposées, professeurs à créer. Application en une action annulable :
  noms, salles et attributions existantes conservés ; aucun professeur supprimé ;
  emplois du temps existants inchangés (les cours des classes retirées sont supprimés
  après confirmation ; refus si des cours verrouillés en dépendent) ; les nouvelles
  classes sont à générer.

### Compatibilité

Les projets existants s'ouvrent sans réorganisation de leurs professeurs ni de leurs
affectations (plage de service par défaut, aucune affectation fixée, aucun souhait) ;
la répartition n'est recalculée que sur demande. Migration SQLite 7, format JSON 7.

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
| `CHEVAUCHEMENT` | Pas de chevauchement pour une même population d'élèves sur une semaine commune (V2.3 : classe entière, groupes). |
| `JOUR_FERME`, `HORS_HORAIRES`, `CRENEAU_FERME`, `HORS_GRILLE` | Jours, horaires, créneaux ouverts, alignement. |
| `DUREE_NON_AUTORISEE`, `FIN_DE_SEANCE_NON_AUTORISEE` | Durées autorisées par matière. |
| `PAUSE_DEJEUNER` | Pause du midi (par population). |
| `VOLUME_DEPASSE` | Volume placé > attendu sur le cycle (par enseignement : classe entière ou groupe). |
| `GROUPE_INVALIDE`, `EFFECTIF_INCOHERENT` | Groupe sans population ou population inexistante ; effectifs connus incohérents (V2.3). |
| `ALIGNEMENT_ROMPU`, `ALIGNEMENT_DEPASSE` | Séance alignée incomplète ou incohérente ; trop de séances alignées (V2.3). |
| `VERROU_NON_RESPECTE` | Cours verrouillés conservés à l'identique par la génération. |
| `REFERENCE_INVALIDE` | Classe / matière / professeur existant. |
| `AFFECTATION_INCOMPATIBLE` | Le professeur affecté enseigne la matière (corrigible depuis « Affectations »). |
| `PROF_CHEVAUCHEMENT` | Un professeur n'assure pas deux cours simultanément (semaines réellement concernées). |
| `PROF_INDISPONIBLE` | Chaque cours respecte les disponibilités de son professeur pour chaque semaine concernée. |
| `PROF_PAUSE_DEJEUNER` | Pause des professeurs, **uniquement si la règle est activée** (désactivée par défaut). |

Incomplétude (`VOLUME_INCOMPLET`, gravité « incomplete ») : volume placé < attendu. Le
planning est alors **incomplet** (enregistrable, signalé comme tel), pas invalide.

Préférences (avertissements, pénalité ; jamais d'invalidité) : `PREF_TROUS` (trous hors
pause), `PREF_EQUILIBRE_SEMAINES` (écart paire / impaire au-delà de la tolérance, 1h par
défaut), `PREF_MATIERE_MEME_JOUR` (plusieurs séances d'une matière le même jour),
`PREF_JOURNEE_ETALEE` (≤ 2h de cours étalées sur ≥ 4h).

État d'un planning : **complet** (aucune erreur, tous volumes placés), **incomplet**,
**invalide**. Si le projet a des professeurs mais que des enseignements n'ont pas de
professeur (ou ont une affectation incompatible), un planning complet est affiché et
enregistré comme **« Complet (classes seules) »**, jamais comme complet avec professeurs.

## Professeurs

- Nom, libellé court unique (1 à 8 caractères), une ou plusieurs matières, objectif de
  service hebdomadaire facultatif (informatif : l'écart est affiché, jamais bloquant).
- Disponibilités saisies graphiquement par créneau (cliquer-glisser) : indisponible
  **toutes les semaines**, **exception en semaine paire**, **exception en semaine impaire**.
  Stockage : créneaux indisponibles de la semaine paire et de la semaine impaire.
- Suppression : confirmation s'il a des affectations (elles sont retirées) ; refusée si
  des cours verrouillés en dépendent.
- Pause des professeurs : règle distincte de celle des élèves, désactivée par défaut,
  durée réglable, même fenêtre que les élèves.

## Affectations et services

- Un enseignement = (classe, matière avec un volume). Il est assuré par **un seul**
  professeur en V2. Aucune affectation n'est créée automatiquement par l'application
  (la démonstration et les mesures utilisent une affectation de démonstration explicite).
- Écran « Affectations » : matrice par classe, affectation groupée (un professeur, une
  matière, plusieurs classes), affectations par professeur, enseignements sans
  professeur, affectations incompatibles avec correction (« ajouter la matière » ou
  « retirer l'affectation »).
- Le professeur d'un cours est celui de l'affectation de sa classe et de sa matière. Un
  changement d'affectation est refusé si des cours verrouillés de cet enseignement
  existent (ils conservent leur affectation) ; sinon il est accepté et revalidé.
- Service d'un professeur : **affecté** = somme des volumes hebdomadaires moyens de ses
  enseignements (cycle = double) ; **placé** = heures présentes en semaine paire, en
  semaine impaire et moyenne. Le service affecté n'est pas réparti par semaine (seul le
  placement le détermine).

## Contraintes des professeurs

- Un cours toutes les semaines entre en conflit avec un cours pair ou impair au même
  horaire ; un cours uniquement pair et un cours uniquement impair au même horaire sont
  compatibles pour le même professeur.
- La pause de 1h30 des élèves ne s'applique pas aux professeurs.
- Une modification de disponibilité ou d'affectation est acceptée et déclenche une
  nouvelle validation (les cours devenus incompatibles sont signalés). Un déplacement
  manuel est refusé s'il crée un conflit de classe **ou** de professeur.
- Un projet incomplet ou comportant des conflits peut être enregistré ; son état est
  clairement signalé (« Incomplet », « Invalide », « Complet (classes seules) »).

## Salles (V2.2)

- Écran « Salles » : nom, libellé court, type (ordinaire, sciences, technologie,
  informatique, arts, musique, installation sportive, autre), capacité facultative,
  disponibilités (toutes semaines, exceptions paire / impaire), activation. Une salle
  désactivée reste référencée par l'historique mais ne doit plus recevoir de cours
  (`SALLE_INACTIVE`). Saisie en série : « Créer plusieurs salles sur ce modèle »
  (préfixe, numéros ; type, capacité et disponibilités copiés).
- Suppression d'une salle utilisée : confirmation citant les cours concernés ; leur salle
  est alors retirée (les cours restent en place) ainsi que des salles autorisées. Aucune
  référence invalide ne subsiste.
- Classes : effectif facultatif ; vide = **inconnu** (jamais 0). La capacité n'est
  bloquante (`SALLE_CAPACITE`) que si l'effectif et la capacité sont connus.
- Besoins : types de salles compatibles par matière (plusieurs = alternatives ; aucun =
  tout type convient ; aucun type spécialisé imposé par défaut) ; salles autorisées
  facultatives pour un enseignement d'une classe ; salle d'un cours (au plus une) et
  **salle imposée** (distincte de la position verrouillée). Une position verrouillée
  n'empêche pas d'affecter ou de changer la salle.
- Contraintes obligatoires (toute salle affectée, quel que soit le mode) : salle
  existante et active, pas deux cours simultanés dans une salle sur une semaine commune
  (`SALLE_CHEVAUCHEMENT`), disponibilités (`SALLE_INDISPONIBLE`), type
  (`SALLE_TYPE_INCOMPATIBLE`), salles autorisées (`SALLE_NON_AUTORISEE`), capacité. Le
  diagnostic précise « salle imposée » le cas échéant. Un déplacement contrôle à la fois
  la classe, le professeur et la salle.
- Deux modes : **sans salles** (défaut, anciens projets) et **avec salles** : un planning
  n'est complet que si chaque cours a une salle valide (`SALLE_MANQUANTE`, incomplet).
- Génération en mode avec salles : chaque séance reçoit pendant la recherche une salle
  compatible, disponible et libre ; classes, professeurs et salles sont contrôlés
  ensemble ; l'amélioration déplace les cours avec leur salle. Des classes sans
  professeur commun mais pouvant partager une salle sont recherchées ensemble ; les cours
  conservés (autres classes, verrouillés, salles imposées, classes exclues d'une
  génération partielle) occupent leurs salles. Preuve avant recherche : aucune salle
  compatible et assez grande pour un enseignement (`SALLE_AUCUNE_COMPATIBLE`). Le choix
  de la salle fait partie du retour arrière : chaque salle compatible, disponible et
  libre est une alternative ; une impossibilité n'est annoncée démontrée que si toutes
  les alternatives (horaires, occurrences, salles) ont été explorées, sinon le
  diagnostic reste « limite de temps » ou « annulé ».
- Salle imposée et position verrouillée sont **indépendantes** :
  | Salle imposée | Position verrouillée | Génération |
  |---|---|---|
  | non | non | horaire et salle peuvent changer |
  | oui | non | horaire peut changer, salle conservée |
  | non | oui | horaire conservé, salle choisie / changée (mode avec salles) |
  | oui | oui | horaire et salle conservés |
  L'optimisation respecte les mêmes règles ; le cours garde son identité.
- **Salle attitrée** d'un professeur (facultative, écran Professeurs) : simple
  préférence. Elle est essayée d'abord quand elle convient ; une séance placée ailleurs
  alors qu'elle convenait coûte `home_room` points (poids réglable, défaut 2). Elle ne
  déplace jamais un autre cours et ne contourne aucune contrainte : type de salle,
  salles autorisées, capacité, disponibilités et salle imposée priment (une salle
  attitrée incompatible n'est pas pénalisée). Plusieurs professeurs peuvent avoir la
  même salle attitrée, jamais en même temps. Indicateur « Hors salle attitrée » dans la
  comparaison.
- Emplois du temps : salle affichée dans les cours (`*` = imposée), vue par salle avec
  indisponibilités et problèmes, accès au cours depuis un conflit de salle.

## Groupes, dédoublements et alignements (V2.3)

### Populations élémentaires (sans données nominatives)

- Aucun nom d'élève n'est demandé. Chaque classe peut être découpée en **populations
  élémentaires disjointes** (ex. 6A = 6A-1 + 6A-2) ; elles forment une partition de la
  classe. Une classe non découpée est une population (même identifiant que la classe) :
  c'est le cas de toutes les classes des projets antérieurs.
- Découper une population (ou une classe) en deux : les groupes qui la contenaient
  contiennent les deux nouvelles (mêmes élèves) ; aucun cours n'est supprimé ni modifié.
  « Réunir » annule le découpage d'une classe, refusé si un groupe n'en contient qu'une
  partie (il faudrait inventer sa composition).
- Pour des découpages différents selon les matières (langues et sciences), l'utilisateur
  découpe les populations jusqu'à leurs **intersections** (6A-1a, 6A-1b…) : l'application
  n'invente jamais quels élèves se recoupent.
- Effectifs facultatifs par population ; vide = inconnu, jamais 0. Si l'effectif de la
  classe et ceux de toutes ses populations sont connus, la somme doit être égale ; des
  effectifs connus supérieurs à celui de la classe sont refusés (`EFFECTIF_INCOHERENT`).

### Groupes

- Un groupe (nom, libellé court) référence une ou plusieurs populations, d'une ou de
  plusieurs classes (ex. groupe d'espagnol = 6A-1 + 6B-2). Une classe entière choisie
  désigne toutes ses populations. Les références (cours, enseignements, alignements)
  utilisent l'identifiant : un renommage les préserve.
- **Deux groupes partagent des élèves si leurs populations se recoupent**, jamais d'après
  leurs noms. L'écran Groupes indique, pour chaque groupe, les élèves, les classes
  d'origine, l'effectif calculé (connu seulement si chaque population l'est ; aucune
  population n'est comptée deux fois) et les groupes qui partagent des élèves.
- Suppression : les enseignements, cours et alignements concernés sont d'abord expliqués
  (`CONFIRMATION_REQUISE`) ; refusée si des cours verrouillés en dépendent. Les cours des
  classes entières ne sont jamais touchés.
- Assistant « dédoubler une classe » : deux populations complémentaires et un groupe pour
  chacune, effectifs facultatifs ; les cours existants restent en place.
- La composition d'un groupe n'impose aucun alignement horaire.

### Enseignements et volumes

- Un enseignement concerne une **classe entière** (affectation de la classe) ou un
  **groupe** (enseignement du groupe) : matière, professeur, salles autorisées, volume
  hebdomadaire moyen (cycle = double).
- Heures reçues par une population dans une matière = somme des enseignements qui la
  contiennent (classe entière + groupes). Exemple : 1h en classe entière + 30 min en
  moyenne en groupe = 1h30 par élève. Deux cours de demi-groupes sont deux séances
  distinctes : leurs durées ne s'additionnent pas pour un même élève.
- Un cours commun à plusieurs classes compte pour chaque population participante, **une
  seule fois** dans le service du professeur et dans l'occupation de sa salle.
- **Répartition explicite** (« Répartir une matière ») : le volume de la classe entière
  est **remplacé** par la valeur saisie et chaque groupe choisi reçoit son volume (et son
  professeur) ; c'est le moyen d'éviter de doubler les heures. Un écart entre les heures
  reçues par une population et le volume prévu au niveau est signalé
  (`POPULATION_VOLUME_ECART`, avertissement sans pénalité : une option peut le justifier).
- Validation : volume placé de chaque enseignement (`VOLUME_INCOMPLET`, `VOLUME_DEPASSE`) ;
  rapport des heures reçues par population ; services des professeurs avec enseignements
  de groupe.

### Contraintes

- Deux cours simultanés (semaine commune) sont **autorisés** si leurs populations sont
  disjointes et leurs ressources compatibles, **interdits** s'ils partagent au moins une
  population (`CHEVAUCHEMENT`), en particulier une classe entière et l'un de ses
  sous-groupes.
- Professeurs et salles inchangés : un professeur n'assure jamais deux séances distinctes
  simultanées, même pour des groupes disjoints ; une salle ne reçoit qu'un cours à la fois.
- Capacité d'une salle : effectif du **public réel** (population comptée une fois), bloquante
  seulement si effectif et capacité sont connus.
- Jours, horaires et créneaux fermés sont communs à l'établissement : un cours de groupe
  respecte donc les créneaux ouverts de toutes ses classes.
- Pause déjeuner (90 min dans 11h00–13h30 par défaut), volumes, trous et charge
  quotidienne sont calculés **par population**, sur les cours qu'elle suit réellement —
  jamais sur l'union des cours de la vue classe. Règles de semaines, durées et verrous
  inchangées.

### Alignements

- Un alignement réunit des enseignements dont des séances doivent avoir le **même jour,
  la même heure de début, la même durée et les mêmes semaines** : nom, enseignements,
  durée, occurrence, nombre de séances sur le cycle. Exemples : groupe 1 en SVT pendant
  que le groupe 2 est en technologie ; groupes de langues de plusieurs classes au même
  horaire. Chaque séance alignée comprend exactement un cours de chaque enseignement
  (`ALIGNEMENT_ROMPU` sinon) ; pas plus de séances que prévu (`ALIGNEMENT_DEPASSE`) ;
  séances manquantes = incomplet (`ALIGNEMENT_INCOMPLET`).
- Contradictions expliquées précisément (`ALIGNEMENT_CONTRADICTOIRE`, à l'enregistrement
  et dans les contrôles préalables) : publics qui partagent des élèves, même professeur,
  durée non autorisée ou sans position ouverte (heures de fin imposées), volume aligné
  supérieur à celui d'un enseignement, enseignement figurant deux fois. Au plus 8
  enseignements.
- Un dédoublement est enregistré comme des enseignements de groupes et des séances
  liées, jamais comme une exception au contrôle des conflits.
- Une séance alignée est ajoutée, déplacée, verrouillée et supprimée **d'un seul
  tenant** ; un déplacement impossible pour l'un de ses cours est refusé avec
  l'explication et rien ne bouge. Son public, sa matière, sa durée et ses semaines sont
  fixés par l'alignement.

### Génération et optimisation

- Occupation par population ; séances alignées recherchées ensemble (une unité de
  recherche par séance alignée, salles choisies pour chacun de ses cours avec retour
  arrière) ; disponibilités des professeurs ; salles attitrées (préférence) ; salles
  imposées indépendantes des positions verrouillées.
- Composantes : classes liées par un groupe, un alignement, un professeur (mode avec
  professeurs) ou une salle compatible (mode avec salles). Le périmètre demandé est
  élargi aux classes liées par des groupes ou des alignements (annoncé dans le message).
- Impossibilité démontrée, limite de temps, annulation, meilleure proposition, aperçu,
  génération partielle et validation indépendante : inchangés.
- L'amélioration déplace une séance alignée en entier (jamais échangée ni fusionnée) et
  conserve les volumes par enseignement et par population.

### Finitions (V2.3.1)

- **Salles autorisées d'un enseignement de groupe** (écran Groupes, enseignements du
  groupe ; même composant pour une classe entière dans l'écran Salles) : choix explicite
  entre « aucune restriction » (toutes les salles compatibles) et « salles choisies »
  (au moins une ; tant qu'aucune n'est cochée, il n'y a pas de restriction). Pour chaque
  salle, le moteur indique les incompatibilités (désactivée, type exigé par la matière,
  capacité face à l'effectif du public réel, jamais disponible) et des informations
  (disponibilités partielles, capacité ou effectif inconnus) ; une salle incompatible
  n'est pas sélectionnable. Une restriction contredite par un cours déjà placé est
  refusée avec l'explication. Annulable, enregistrée.
- **Séance alignée depuis la grille** (« Séance alignée… » ou lien depuis une case libre
  de la vue classe) : choix de l'alignement, du jour, de l'heure et de la salle de chaque
  cours ; aperçu des groupes, classes, matières, professeurs, salles possibles, durée et
  semaines, et **essai réel** de la commande (l'explication d'un refus est affichée avant
  validation). Création atomique (tous les cours ou aucun) en une seule action
  annulable ; conflits de populations, professeurs, salles et cours verrouillés
  respectés.
- **Capacité des salles** (contrôles préalables, mode avec salles) : condition nécessaire
  démontrable (lemme de Hall). Pour chaque ensemble de salles examiné — les salles
  possibles d'un enseignement, toutes les salles actives d'un même type — les
  enseignements qui ne peuvent utiliser **que** ces salles doivent tenir dans leurs
  créneaux ouverts, disponibles et libres (cours conservés déduits) sur le cycle pair /
  impair. Les types autorisés sont des alternatives (un enseignement n'est compté que si
  toutes ses salles possibles sont dans l'ensemble), une salle n'est comptée qu'une fois,
  un cours commun qu'une fois. Demande sous-estimée (tous les cours conservés de
  l'enseignement déduits) et capacité surestimée (pause déjeuner comprise) : le
  contrôle peut laisser passer un cas impossible, jamais refuser un cas soluble.
  - insuffisance démontrée : `SALLE_CAPACITE_INSUFFISANTE`, bloquante pour les classes
    concernées, avec salles, demande, capacité et enseignements ;
  - demande ≥ 90 % de la capacité : `SALLE_CAPACITE_TENDUE`, avertissement non bloquant.
- **Séances alignées et salles simultanées** : en mode avec salles, tout sous-ensemble de
  k cours d'un alignement doit disposer d'au moins k salles possibles distinctes (Hall),
  sinon `ALIGNEMENT_CONTRADICTOIRE` explique le manque.

### Interface

- Écran **Groupes** : modèle expliqué, populations, assistant, groupes et enseignements,
  répartition, alignements (contradictions affichées avant l'enregistrement, placement
  d'une séance), heures reçues par population.
- **Emplois du temps** : vue par groupe ; vue classe avec cours communs et cours de
  groupes, cours parallèles côte à côte (étiquette du groupe, ⇄ séance alignée), filtre
  par population ou groupe, pause et heures par population ; groupes affichés dans les
  vues professeur et salle. Le formulaire de cours permet de choisir le public.
- Toutes ces modifications sont annulables et rétablissables.

## Exports (V2.2, étendus en V2.3)

- CSV : une ligne par cours, sans doublon pour un cours commun ; colonnes classe(s)
  d'origine, professeur, salle, jour, début, fin, matière, occurrence, public (classe
  entière / groupe), groupe, alignement.
- HTML : vue par groupe en plus des vues classe, professeur et salle ; un cours commun
  apparaît dans chaque vue pertinente ; les cours parallèles sont regroupés dans une case
  (un vrai conflit est encadré) ; les séances alignées sont repérées.

## Exports (V2.2)

- CSV : une ligne par cours (classe, professeur, salle, jour, début, fin, matière,
  occurrence), UTF-8 avec BOM, séparateur `;`, guillemets doublés.
- Page HTML autonome imprimable : vue classe, professeur ou salle ; semaine paire,
  impaire ou les deux ; titre, établissement, légende, date d'export ; une grille par
  page (A4 paysage) ; impression ou PDF depuis le navigateur. Données échappées.

## Édition manuelle

- Ajout (clic sur une case ou bouton), modification et suppression par formulaire,
  déplacement par glisser-déposer ou par formulaire (jour, début, durée, occurrence).
- Toute modification est revalidée en Rust ; si elle introduit une nouvelle violation
  obligatoire, elle est **refusée** avec l'explication et la position précédente est
  conservée. Un dépassement de volume est refusé.
- Verrouillage par cours ou pour toute la classe ; un cours verrouillé ne peut être ni
  déplacé ni supprimé avant déverrouillage (`COURS_VERROUILLE`).
- **Annuler / rétablir** (V2.1) : boutons ↶ / ↷ et Ctrl+Z, Ctrl+Maj+Z ou Ctrl+Y (hors
  champs de saisie). Toute modification effective du projet ouvert est une action :
  cours (création, modification, déplacement, suppression), verrouillage et
  déverrouillage, affectations, classes, matières, professeurs, paramètres. L'acceptation
  d'une génération est **une seule** action. Une modification refusée n'est pas une
  action. L'historique (100 actions) est propre au projet ouvert : conservé par
  l'enregistrement, vidé à l'ouverture, la création ou la fermeture d'un projet. Annuler
  restaure l'état complet du projet ; la validation est recalculée ; « non enregistré »
  reflète la différence avec l'état enregistré.

## Génération

- Deux modes explicites : **classes seules** (comme la V1, professeurs ignorés ; les
  conflits de professeurs restants sont signalés) et **avec professeurs** (contraintes
  des professeurs entre toutes les classes ; les classes partageant un professeur sont
  calculées ensemble).
- En mode « avec professeurs », les enseignements sans professeur sont signalés avant le
  lancement (`AFFECTATION_MANQUANTE`) ; ils sont placés sans contrainte de professeur et le
  résultat est intitulé « Solution complète pour les classes — affectations
  incomplètes », jamais « avec professeurs ».
- Périmètre : classe sélectionnée ou toutes les classes ; les autres classes sont
  inchangées et leurs cours bloquent les professeurs partagés. Cours verrouillés
  conservés (position et professeur), cours non verrouillés du périmètre remplacés.
- Contrôles préalables affichés avant le lancement : paramètres, capacités des classes,
  compatibilité volumes / durées, cours verrouillés (y compris conflits entre classes via
  un professeur, `VERROU_INVALIDE`) et, en mode « avec professeurs », affectations
  manquantes ou incompatibles, charge de chaque professeur face à ses disponibilités
  (`CAPACITE_PROFESSEUR`), séance impossible avec ses disponibilités
  (`PROF_AUCUN_CRENEAU`).
- Exécution en arrière-plan, limite de temps configurable (20 s par défaut), annulation.
- Le planning existant reste inchangé jusqu'à **Accepter** ; aperçu possible ; refus si le
  projet a été modifié entre-temps (`PROJET_MODIFIE`).
- Résultats distingués : solution complète valide ; proposition partielle (heures non
  placées, impossibilité démontrée, ou classes exclues d'une génération partielle) ;
  impossibilité démontrée ; limite de temps atteinte sans solution complète (« ce n'est
  pas une preuve d'impossibilité ») ; annulation. Une proposition partielle n'est jamais
  présentée comme une solution complète.
- Toute proposition est vérifiée par le validateur indépendant avant d'être présentée.

### Composantes bloquées et génération partielle (V2.1)

- Une **composante** regroupe les classes liées par des professeurs communs. Les
  contrôles des professeurs (`CAPACITE_PROFESSEUR`, `PROF_AUCUN_CRENEAU`,
  `AFFECTATION_INCOMPATIBLE`) ne bloquent plus toute la génération : ils bloquent la
  composante des classes du professeur. Seules des **preuves** bloquent (charge
  supérieure au nombre de créneaux disponibles et libres, aucune séance possible…) ; une
  charge égale aux disponibilités n'est pas une impossibilité.
- Sans demande explicite, une composante bloquée arrête la génération : aucune
  proposition, le résultat indique les classes et professeurs concernés, la charge
  attendue et les disponibilités (ouvertes, indisponibles, libres), et si d'autres
  composantes sont générables (« Lancer la génération partielle »).
- **Génération partielle** (`allow_partial`) : les autres composantes sont générées ; les
  classes exclues gardent **leur planning actuel à l'identique** (cours verrouillés ou
  non) si la proposition est acceptée. Le résultat est « proposition partielle »,
  avec les classes exclues et les heures non placées.

### Amélioration des préférences (V2.1)

- Après une solution complète (toutes les composantes recherchées), le temps restant de
  la limite sert à l'améliorer : déplacements, échanges et fusions de séances, sans
  jamais violer une contrainte obligatoire ni toucher aux cours verrouillés ou aux
  autres classes. Une séance d'une seule semaine peut passer de paire à impaire (volume
  du cycle inchangé).
- Préférences pondérées (Paramètres, poids entiers ≥ 0) : trous des classes, trous des
  professeurs, journées inutilement étalées, équilibre des journées des élèves, même
  matière le même jour, fractionnements (EPS…), écart paire / impaire au-delà de la
  tolérance. Définitions : voir
  `crates/edt-core/src/metrics.rs` (un trou est une période libre entre deux cours,
  hors pause déjeuner et créneaux fermés ; l'amplitude va du premier au dernier cours ;
  une journée sans cours n'a pas d'amplitude).
- La meilleure solution complète est conservée ; à poids identiques, la proposition
  n'a jamais un score moins bon que la première solution complète (contrôle final,
  sinon la première solution est proposée). Aucun « optimum » n'est annoncé.
- La limite de temps couvre recherche et amélioration. Interrompue par la limite, une
  solution complète reste une solution complète (amélioration « interrompue »). Annulée
  pendant l'amélioration, la meilleure proposition reste consultable, sans être
  appliquée.
- L'aperçu compare le planning actuel et la proposition : erreurs obligatoires, heures
  placées et restantes, trous, amplitudes, journées étalées, répartition, score.
- Changer, fermer ou supprimer le projet ouvert annule et libère les générations ; le
  résultat d'une génération d'un autre projet n'est jamais affiché ni appliqué. Rejeter
  une proposition ne modifie ni le projet ouvert ni les projets enregistrés.

## Données

- Sauvegarde locale SQLite, réouverture, duplication, suppression.
- Export / import JSON versionné (format 6 : populations, groupes, alignements, public et
  alignement des cours ; format 5 : salle attitrée des professeurs et son
  poids ; format 4 : salles, effectifs, besoins en salles,
  salles des cours, mode avec salles ; format 3 : classes, affectations, matières,
  professeurs, paramètres dont poids des préférences, cours, occurrences, verrous). Les
  fichiers au format 1 (V1) sont migrés : aucun professeur, cours et paramètres
  conservés ; format 2 : poids par défaut. Une erreur d'import
  n'écrase pas le projet ouvert ; l'import crée un nouveau projet.
- Base SQLite : migrations 2 (professeurs), 3 (affectations), 4 (salles), 5 (salle
  attitrée), 6 (populations, groupes, alignements) ; les projets antérieurs s'ouvrent sans
  modification de leurs emplois du temps (chaque classe = une population entière) ; une base V1 est migrée à
  l'ouverture, ses projets restent utilisables en mode « classes seules ».
- Démonstration avec groupes (V2.3) : 2 classes de 5e en demi-groupes, dédoublement
  sciences / technologie aligné, barrette de LV2 commune aux deux classes (les volumes
  de langue remplacent ceux de la classe), professeurs et salles partagés, générée.
- Projet de démonstration : une classe par niveau, mercredi après-midi libéré, 11
  professeurs partagés entre les 4 classes, indisponibilités (dont exceptions paire /
  impaire), emploi du temps généré en mode « avec professeurs »
  (`demo/college-demo.edt.json`).
