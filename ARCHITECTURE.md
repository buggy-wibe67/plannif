# Architecture

## Vue d'ensemble

```
┌──────────────────────────── ui/ (React + TypeScript) ────────────────────────────┐
│ écrans : Projets · Classes · Groupes · Matières · Professeurs · Salles · … · EDT   │
│ ui/src/api/backend.ts : call(method, params)                                       │
└───────────────┬───────────────────────────────────────────┬──────────────────────┘
                │ Tauri : invoke("api", {method, params})   │ Navigateur : POST /api/<method>
┌───────────────▼──────────────┐              ┌─────────────▼──────────────┐
│ src-tauri (coquille, ~30 l.) │              │ crates/edt-devserver       │
└───────────────┬──────────────┘              └─────────────┬──────────────┘
                └──────────────┬───────────────────────────┘
                ┌──────────────▼──────────────┐
                │ crates/edt-app              │  AppService::dispatch(method, JSON)
                │ projet ouvert, révisions,   │  tâches de génération (fil dédié,
                │ génération en arrière-plan  │  annulation, proposition à accepter)
                └───────┬──────────────┬──────┘
          ┌─────────────▼───┐   ┌──────▼───────────┐
          │ crates/edt-core │   │ crates/edt-store │  SQLite (rusqlite, « bundled »),
          │ moteur métier   │◄──│ persistance      │  migrations PRAGMA user_version
          └─────────────────┘   └──────────────────┘
```

### Décisions

| Décision | Raison |
|---|---|
| Moteur `edt-core` sans dépendance Tauri, SQLite ni interface (seulement `serde`). | Réutilisable tel quel pour une version web (WASM ou serveur) ou mobile. Testable isolément. |
| Une **commande Tauri unique** `api(method, params)` qui délègue à `AppService::dispatch`. | La coquille Tauri reste triviale ; le même répartiteur sert le serveur HTTP (`edt-devserver`) et servira une future version web. Ajouter une commande ne touche pas `src-tauri`. |
| L'interface n'accède jamais à SQLite ; elle ne contient aucune règle métier. | Exigence ; une seule source de vérité pour la validation (Rust). |
| `edt-devserver` (HTTP local, `tiny_http`, 127.0.0.1 uniquement). | Tester l'interface dans un navigateur sans WebKitGTK ; préfigure la version web. |
| Projet en mémoire dans `AppService`, sauvegarde explicite (bouton / Ctrl+S). | Un planning incomplet peut être enregistré ; indicateur « Non enregistré ». |
| Révision incrémentée à chaque modification. | Une proposition générée n'est acceptée que si le projet n'a pas changé depuis son lancement. |
| Identifiants entiers propres au projet (`next_id`). | Simples à stocker, stables à l'export JSON. |
| Minutes entières partout (`u32`). | Exigence ; aucune erreur d'arrondi. |

## edt-core

| Module | Contenu |
|---|---|
| `model` | `Project`, `Settings` (`DayConfig`, `LunchSettings`, `TeacherLunchSettings`…), `Subject` (`volumes` par niveau, `DurationRule`), `Class` (`overrides`, `assignments` matière → professeur), `Lesson` (`WeekPattern` : both / even / odd, `locked`), `Teacher` (matières, objectif de service, créneaux indisponibles par semaine), `GenerationMode`. Le professeur d'un cours est **déduit** de l'affectation (pas stocké dans le cours). |
| `defaults` | Profil de départ (matières, volumes, durées, horaires), assistant de création, noms automatiques (6A, 6B…), projet de démonstration et affectation de démonstration (`demo_staffing`, réservée à la démo et aux mesures). |
| `constraints` | Trait `Constraint` + `registry()`. Obligatoires (`hard.rs`) : références, grille/jours/créneaux, durées, chevauchements, déjeuner, volumes. Professeurs (`teachers.rs`) : affectations compatibles, chevauchements, disponibilités, pause des professeurs (si activée). Préférences (`soft.rs`) : trous, équilibre des semaines, répartition des matières, journées étalées. |
| `validate` | `validate(&Project) -> Report` : problèmes, état (complet / incomplet / invalide), volumes par classe et matière (paire, impaire, moyenne, cycle, restant), pauses déjeuner affichées (journées complètes seulement), pénalité de préférences, services des professeurs (affecté / placé), enseignements sans professeur, `teachers_ready`. `check_locked_preserved`. |
| `ops` | Opérations d'édition. Les modifications de cours passent par `guarded()` : appliquées sur une copie, revalidées, **refusées si une nouvelle violation obligatoire apparaît** (le projet reste intact). |
| `precheck` | Contrôles préalables (`precheck_mode`) : paramètres, matières sans durée, volumes non alignés ou non atteignables, capacité d'une matière à fin imposée, capacité horaire de la classe, cours verrouillés incohérents (aussi entre classes) ; en mode professeurs : affectations manquantes / incompatibles, charge face aux disponibilités, séances impossibles. |
| `generator` | Moteur de recherche (ci-dessous) : phase 1 recherche, phase 2 amélioration, assemblage et vérification. |
| `metrics` | Indicateurs de qualité (trous, amplitude, étalement, équilibre, répétitions, fractionnements) et score pondéré par `PreferenceWeights`. Fonctions par journée partagées avec `optimize`. |
| `optimize` | Recuit simulé à graine fixe sur une solution complète d'une composante (déplacement, échange, fusion), contraintes obligatoires vérifiées à chaque mouvement sur masques de bits, meilleure solution conservée. |
| `rooms` | Salles possibles pour un cours (`room_options`, raisons des refus) et affectation gloutonne des salles à des cours placés (`assign_rooms`, sans déplacer de cours). |
| `export` | CSV et page HTML autonome imprimable (échappement, couleurs filtrées). |
| `benchsets` | Jeux de mesure reproductibles (`bench/`). Réservé aux mesures et aux tests. |
| `format` | JSON versionné (`format`, `format_version`, `project`), migrations, contrôle d'intégrité à l'import. |

### Ajouter une contrainte

1. Créer un type implémentant `Constraint` (`id`, `label`, `kind`, `check`).
2. L'ajouter à `registry()`.
3. Elle s'applique automatiquement à l'édition manuelle (refus), à l'écran Validation et à
   la vérification des propositions. Si le générateur doit la respecter pendant la
   recherche, ajouter l'élagage correspondant dans `generator.rs` (sinon le validateur
   rejettera les propositions qui la violent : `InternalError`, jamais de faux succès).

## Générateur (V2)

**Méthode : recherche arborescente complète avec retour arrière** (programmation par
contraintes « à la main », sans bibliothèque externe), documentée en tête de
`crates/edt-core/src/generator.rs`.

### Choix et compromis

La V1 résolvait chaque classe séparément ; avec les professeurs, les classes sont
couplées. Options étudiées :

| Option | Avantages | Inconvénients | Décision |
|---|---|---|---|
| Classe par classe puis réparation des conflits | simple, rapide | incomplet : ni preuve d'impossibilité, ni garantie de solution | rejetée |
| Solveur externe (CP-SAT, SAT, MIP) | apprentissage de conflits, très robuste sur gros problèmes | dépendance native lourde (C++), compilation multiplateforme et WebAssembly compliquée, licences et taille | reportée (piste si les salles et groupes rendent la recherche trop lente) |
| **Recherche exacte globale par composantes** (retenue) | aucune dépendance, réutilise la V1, preuve d'impossibilité conservée, compilable en WebAssembly | retour arrière chronologique : peut s'enliser sur de grandes composantes très contraintes | **retenue** pour la V2 |

- **Composantes** : en mode « avec professeurs », deux classes du périmètre sont dans la
  même composante si un professeur y enseigne (fermeture transitive, union-find). Chaque
  composante est résolue **globalement** ; les composantes indépendantes l'une après
  l'autre, avec une part du temps proportionnelle à leur taille, puis un second passage
  avec le reliquat. En mode « classes seules », une classe = une composante (V1).
  Avec des professeurs réels, toutes les classes forment souvent une seule composante.
- **Variables** : pour chaque enseignement (classe, matière), séances (durée, occurrence
  toutes/paire/impaire, jour, début) jusqu'au volume exact du cycle (une séance
  hebdomadaire compte double).
- **Choix de variable** : MRV global ; nombre de placements possibles mis en cache par
  enseignement et recalculé uniquement pour les enseignements de la classe et du
  professeur touchés par le dernier placement (ou son annulation).
- **Choix de valeur** : score des préférences (séances hebdomadaires, reliquat sur une
  semaine, semaine la moins chargée, répartition, compacité, charge journalière du
  professeur).
- **Élagage valide** : masques `u128` par semaine et jour pour chaque classe et chaque
  professeur (chevauchements, créneaux fermés, indisponibilités par semaine) ; durées et
  heures de fin ; pause des classes et, si activée, des professeurs (monotones) ;
  atteignabilité exacte du reste ; capacité libre de la classe et du professeur touchés.
- **Cours conservés** : cours des classes hors périmètre et cours verrouillés occupent la
  classe et le professeur (via l'affectation).
- **Brisure de symétrie**, **redémarrages** (limite de nœuds doublée ; tour complet sans
  solution = impossibilité **démontrée**), **amélioration** (solutions supplémentaires,
  budget ≤ 150 ms par classe et ≤ ¼ de la part de temps), **proposition partielle** après
  preuve : identiques à la V1, étendus aux composantes.
- **Vérification** : la proposition est revalidée par `validate` ; seules les violations
  **nouvelles** par rapport aux cours conservés sont imputées au générateur (les conflits
  préexistants entre classes hors périmètre ne bloquent pas). En mode « classes seules »,
  les codes professeurs sont ignorés et signalés dans le message.
- `teachers_complete` n'est vrai qu'en mode « avec professeurs » avec des affectations
  complètes et compatibles pour le périmètre.

Résultats : `complete`, `partial` (impossibilité démontrée + heures non placées, ou
classes exclues d'une génération partielle), `infeasible`, `time_limit` (jamais présenté
comme une preuve), `cancelled` (avec la meilleure proposition si l'annulation a lieu
pendant l'amélioration), `internal_error`.

### V2.1 : composantes bloquées, amélioration

- `precheck` range les problèmes des professeurs par professeur (`per_teacher`) et
  détaille les surcharges (`TeacherCapacity`). Une composante est **bloquée** si une de
  ses classes ou un de ses professeurs a une erreur de contrôle préalable. Sans
  `allow_partial`, le résultat liste `excluded` et `partial_available` ; avec, les
  composantes bloquées ne sont pas recherchées et leurs cours actuels sont conservés
  (`kept`).
- **Phase 1** : recherche d'une solution complète par composante (inchangée, sans
  l'ancienne boucle d'amélioration par redémarrages). `first_complete_ms` mesure le temps
  jusqu'à la première solution complète.
- **Phase 2** : `optimize` sur chaque composante complète, avec une part du temps restant
  proportionnelle à sa taille et un budget d'itérations (`optimization_effort`,
  50 000 par séance par défaut). Le refroidissement suit le budget, ou le temps si la
  limite est plus contraignante. Le score interne est exactement celui de
  `metrics::quality` (test `amelioration_conserve_la_meilleure_solution…`). En mode
  « classes seules », les professeurs sont ignorés (ni contraintes, ni préférences).
- **Garde-fou** : la proposition améliorée est revalidée ; si elle introduit une
  violation ou un score supérieur à la première solution, la première solution est
  proposée (`optimization.reverted`).
- `comparison` (actuel / proposition) est calculée par le moteur pour l'aperçu.
- `edt-core` est compilé en `opt-level = 3` même en profil de développement (tests,
  `tauri dev`).

Exécution : `AppService::start_generation_with` lance un fil dédié ; l'interface
interroge `generation_status` toutes les 250 ms (phase `search` / `optimize`) ;
`cancel_generation` positionne un drapeau atomique consulté tous les 128 nœuds (1 024
itérations en amélioration). Le projet n'est modifié que par `accept_proposal`.

Cycle de vie (V2.1) : une seule génération à la fois ; toutes les tâches sont annulées et
libérées à l'ouverture, la création, la fermeture ou la suppression du projet ouvert et
au lancement d'une nouvelle génération. `generation_status` et `accept_proposal`
refusent une tâche d'un autre projet (`GENERATION_AUTRE_PROJET`) et la libèrent ;
`accept_proposal` refuse aussi un projet modifié depuis le lancement (`PROJET_MODIFIE`,
y compris après annuler / rétablir). L'interface oublie la tâche au changement de
projet.

### V2.2 : salles

- Modèle : `Room`, `RoomKind`, `Class.headcount` (`Option`), `Class.allowed_rooms`,
  `Subject.room_kinds`, `Lesson.room_id` / `room_fixed`, `Settings.rooms.enabled`
  (format JSON 4, migration SQLite 4 : table `rooms`, colonnes ajoutées).
  `Project::compatible_rooms` centralise types + salles autorisées + activation.
- Contraintes `constraints/rooms.rs` (registre) : `RoomAssignment`, `RoomOverlap`.
- Recherche (mode avec salles) : masques `u128` d'occupation et de disponibilité par
  salle. Pour l'enseignement choisi (MRV sur les placements), chaque placement faisable
  donne un mouvement par salle libre (`free_rooms`, ordre de préférence : salle
  attitrée convenable, puis salles ordinaires pour les matières sans exigence, puis plus
  petite capacité) ; les salles « jumelles » (`room_class` : mêmes disponibilités et
  mêmes enseignements candidats) de même occupation ne sont essayées qu'une fois, sans
  perte de solution. Tri : salle préférée de chaque placement d'abord, alternatives
  ensuite. Les `GREEDY_ROOM_ROUNDS` (5) premiers tours de redémarrage n'essaient que la
  première salle libre (`room_alts = false`) ; un épuisement y est ignoré comme preuve.
  Ensuite `Exhausted` ⇒ `ClassStatus::Infeasible` (preuve). Les composantes
  (professeurs) sont fusionnées si leurs salles compatibles se recoupent ; les classes
  exclues d'une génération partielle restent des cours conservés (`kept_search`).
- Cours replacés (`is_replaced`) : salle imposée non verrouillée (toutes positions de
  sa durée, salle unique) ou position verrouillée sans salle imposée en mode avec
  salles (position unique, salles compatibles). Une unité par cours (`origin` = id),
  reconstruite à partir du cours d'origine pour préserver son identité.
- Optimisation : chaque séance choisit à sa nouvelle position la salle attitrée si
  libre, sinon la sienne si libre, sinon la première libre (`fits`) ; `pos_fixed` :
  jamais déplacée ni échangée ; salle imposée : liste réduite à cette salle. Clé de
  score `HomeRoom(i)` = poids si la séance n'est pas dans sa salle attitrée convenable,
  identique à `metrics::is_home_room_miss`.
- `check_locked_preserved` : un cours verrouillé sans salle peut en recevoir une ; une
  salle imposée doit être conservée (même cours, même salle).
- Salle attitrée : `Teacher.home_room` (format JSON 5, migration SQLite 5 :
  `teachers.home_room`), `Project::home_room_for` (convenance), poids
  `PreferenceWeights.home_room` (`serde(default)`).

### V2.3 : populations, groupes, alignements

- **Modèle** (`model.rs`) : `Population` (partie disjointe d'une classe), `Group`
  (clés de population, enseignements `GroupTeaching` : volume, professeur, salles),
  `Audience` (`Class` | `Group`), `TeachingRef` (public + matière), `Alignment`
  (membres, durée, occurrence, nombre de séances) ; `Lesson.group_id` /
  `align_id` (absents = classe entière / non aligné). **Clé de population** : identifiant
  d'une population, ou identifiant d'une classe non découpée (les identifiants sont
  uniques dans le projet) — ainsi un projet V2.2 n'a rien à migrer et ses résultats sont
  identiques. `Lesson.class_id` d'un cours de groupe = première classe du groupe
  (`normalize_group_lessons`), pour l'affichage et le tri. Aides : `class_pops`,
  `expand_pops`, `audience_pops`, `audience_classes`, `audience_headcount` (chaque
  population comptée une fois, inconnu si une population l'est), `teaching_teacher`,
  `teaching_weekly`, `teachings`, `alignment_instances`, `aligned_with`.
- **Validation** (`constraints/`) : `Context.by_pop` (cours suivis par chaque population),
  `pops_of`, `share_pops`, `pops_label`. Chevauchements, déjeuner et préférences par
  population (problèmes identiques de plusieurs populations regroupés) ; volumes par
  enseignement ; professeurs et salles : un cours = une occupation ; « déjà signalé »
  remplacé par « population commune » (deux demi-groupes d'une classe avec le même
  professeur sont bien signalés). `constraints/groups.rs` : `GroupIntegrity`,
  `Alignments` (obligatoires), `PopulationVolumes` (avertissement). Rapport :
  `groups`, `populations`, `LunchBlock.pop`, `ClassReport.groups_remaining`.
- **Édition** (`group_ops.rs`) : découpage / réunion de populations, groupes (référence
  stable, suppression expliquée), enseignements de groupe, `split_teaching`
  (remplacement explicite), `split_class_in_two`, alignements (`alignment_problems` :
  explications), séances alignées (`add_aligned_session`, `move_aligned` atomique) ;
  `ops` : séance alignée déplacée / verrouillée / supprimée en entier, public d'un cours
  (`LessonDraft.group_id`). Tout passe par `guarded` (refus si nouvelle violation).
- **Recherche** (`generator.rs`) : l'unité de recherche a des **membres** (un cours
  chacun : public, populations, professeur, salles, cours d'origine). Une unité
  ordinaire = un enseignement ; une unité alignée = une séance alignée (durée et
  occurrence fixées, position valable pour tous ses membres). Occupation par population
  (`pocc`, capacité restante `prem`), professeurs et salles inchangés. Salles : une
  affectation **distincte** par membre, énumérée avec retour arrière (`room_combos`),
  salles interchangeables dédupliquées au niveau (unité, membre) — exhaustivité
  conservée ; chemin rapide sans allocation pour un seul membre. Membres incompatibles
  (population ou professeur communs) : `impossible`, l'épuisement reste une preuve.
  Volume libre d'un enseignement = attendu − cours conservés / replacés − séances
  alignées restantes. Devenir d'un cours (`fate`) : une séance alignée est conservée,
  replacée ou régénérée **en entier**. Composantes : groupes et alignements lient leurs
  classes (`linked_classes`), puis professeurs et salles ; `expand_scope` élargit le
  périmètre demandé.
- **Contrôles préalables** : par enseignement (classe entière ou groupe rattaché à sa
  première classe), capacité par population, `alignment_checks` (bloque la composante).
- **Amélioration** (`optimize.rs`) : `PlacedLesson` structuré ; clés de score par
  population (`ClassDay`, `ClassWeek`, `ClassBalance`) et par enseignement
  (`ClassSubject`) — identiques à `metrics::quality` (calculé lui aussi par population) ;
  blocs alignés déplacés ensemble (toutes les positions vérifiées pour chaque membre),
  jamais échangés ni fusionnés.
- **Persistance** : migration SQLite 6 (`populations`, `student_groups`, `alignments`,
  colonnes `lessons.group_id`, `lessons.align_id`), format JSON 6 (champs absents si
  vides : un projet sans groupes exporte le même JSON qu'en V2.2, au numéro de format
  près). **Exports** : une ligne CSV par cours avec classes d'origine ; vue HTML par
  groupe ; cours superposés regroupés en un bloc.
- **Interface** : `ui/src/util/groups.ts` (lecture du modèle, sans règle métier),
  `GroupsScreen`, vue groupe et filtre par population dans `TimetableScreen`, cours
  parallèles en colonnes dans `TimetableGrid`, public dans `LessonForm`.
- Coût mesuré (`bench/results/groupes-30s.md`) : mêmes solutions que la V2.2 sur les
  jeux sans groupes, temps +10 à +30 %.

### Parcours simplifié : `staffing.rs`

- Données : `Settings.staffing` (plage de service), `Class.fixed_assignments`,
  `Teacher.level_wishes` (migration SQLite 7, format JSON 7).
- Répartition matière par matière : blocs = enseignements (volume moyen) ; professeurs
  de la matière = « bacs » avec leur charge conservée (autres matières, attributions
  fixées ou des cours verrouillés, ou toutes en mode `keep_existing`). Nombres de
  professeurs essayés de ⌊T/18h⌋ à ⌈T/21h⌉ (jamais moins que les professeurs existants).
  **Solveur exact par motifs** : les blocs ne prennent que quelques sortes (volume, et
  niveau seulement s'il existe des souhaits) ; pour chaque professeur, un motif (nombre
  de blocs de chaque sorte) dans [min, max] et conforme aux souhaits ; professeurs
  identiques en ordre non croissant (pas de symétrie), états réfutés mémorisés, motifs
  proches de la charge moyenne d'abord, budget de 200 000 nœuds (au-delà : explication
  « limite de recherche », jamais une fausse preuve). Puis les blocs de chaque sorte sont
  distribués par niveau et dans l'ordre des classes.
- Repli : remplissage glouton qui complète d'abord les services presque pleins, ne
  dépasse jamais le maximum et crée un professeur seulement si un bloc ne tient nulle
  part.
- `plan_staffing` (aperçu, rien n'est modifié), `apply_plan` (crée professeurs + salles
  personnelles, affectations hors attributions fixées), `staffing_report` (bilan),
  `simple_project` / `simple_preview`, ajustements, `class_count_preview` /
  `apply_class_counts`. Interface : `ProjectsScreen` (assistant et tableau de bord),
  `StaffingScreen`, `ClassesScreen` (nombre de classes), `Steps`, navigation en deux
  groupes dans `App.tsx`.

## Historique (annuler / rétablir)

`edt-app` conserve, pour le projet ouvert, deux piles d'états complets du projet
(`HistoryEntry` : libellé + projet avant l'action), limitées à 100 entrées. Toute
commande passant par `mutate` (avec un libellé) et `accept_proposal` empile l'état
précédent si le projet change ; une nouvelle action vide « rétablir ». `undo` / `redo`
échangent l'état et incrémentent `revision`. `dirty` = projet différent du dernier état
enregistré ou ouvert (`saved`). Choix d'instantanés complets plutôt que d'opérations
inverses : simple, sûr (toute commande est couverte, validation recalculée), coût
mémoire acceptable (quelques Mo pour 100 états d'un collège de 40 classes).

## Persistance

- Base unique `edt-college.sqlite` : dossier de données de l'application (Tauri :
  `app_data_dir`, ex. `~/.local/share/fr.edtcollege.app/` sous Linux) ; `data/` pour
  `edt-devserver` (variable `EDT_DATA_DIR`).
- Tables normalisées : `projects` (paramètres en JSON), `subjects` (durées en JSON),
  `subject_volumes`, `classes`, `class_overrides`, `lessons` (schéma 1) ; `teachers`
  (matières et indisponibilités en JSON, schéma 2) ; `class_assignments` (schéma 3).
- Enregistrement = transaction qui remplace le projet complet.
- Migrations : liste ordonnée `MIGRATIONS`, version dans `PRAGMA user_version` ; une base
  créée par une version plus récente est refusée.
- Export / import JSON versionné (`format_version` = 3 ; migration 1 → 2 : aucun
  professeur, paramètres conservés ; 2 → 3 : poids des préférences par défaut). L'import crée **un nouveau projet**
  enregistré ; il ne touche jamais le projet ouvert.

## Interface

- `ui/src/api/` : types miroirs, transport (`backend.ts` : Tauri ou HTTP), commandes typées.
- `ui/src/store.tsx` : état global (projet, écran, notifications, confirmations, tâche,
  vue classe / professeur, accès à un problème : `focusIssue`).
- Écrans V2 : `TeachersScreen` (+ `AvailabilityEditor`), `AssignmentsScreen`
  (+ `TeacherServicePanel`) ; `TimetableScreen` gère les deux vues.
- Glisser-déposer implémenté avec les événements pointeur (fiable dans les webviews ;
  `dragDropEnabled: false` dans `tauri.conf.json`).
- Aucun appel réseau externe ; fonctionne hors ligne.
- Tests d'interface : Playwright (`e2e/`, `playwright.config.ts`) contre `edt-devserver`
  avec une base temporaire (`EDT_DATA_DIR` dans `os.tmpdir()`).

## Préparation web / mobile (non développée)

- Web : servir `dist/` + un serveur exposant `AppService::dispatch` (prototype :
  `edt-devserver`), ou compiler `edt-core` en WebAssembly (aucune dépendance système).
- Mobile : Tauri 2 cible Android/iOS avec la même interface ; icônes déjà générées.
