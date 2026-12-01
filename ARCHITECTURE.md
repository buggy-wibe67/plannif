# Architecture

## Vue d'ensemble

```
┌──────────────────────────── ui/ (React + TypeScript) ────────────────────────────┐
│ écrans : Projets · Classes · Matières · Paramètres · Emplois du temps · Validation │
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
| `generator` | Moteur de recherche (ci-dessous). |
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

Résultats : `complete`, `partial` (impossibilité démontrée + heures non placées),
`infeasible`, `time_limit` (jamais présenté comme une preuve), `cancelled`,
`internal_error`.

Exécution : `AppService::start_generation` lance un fil dédié ; l'interface interroge
`generation_status` toutes les 250 ms ; `cancel_generation` positionne un drapeau
atomique consulté tous les 128 nœuds. Le projet n'est modifié que par
`accept_proposal`.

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
- Export / import JSON versionné (`format_version` = 2 ; migration 1 → 2 : aucun
  professeur, paramètres conservés). L'import crée **un nouveau projet**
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

## Préparation web / mobile (non développée)

- Web : servir `dist/` + un serveur exposant `AppService::dispatch` (prototype :
  `edt-devserver`), ou compiler `edt-core` en WebAssembly (aucune dépendance système).
- Mobile : Tauri 2 cible Android/iOS avec la même interface ; icônes déjà générées.
