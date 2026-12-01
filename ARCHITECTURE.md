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
| `model` | `Project`, `Settings` (`DayConfig`, `LunchSettings`…), `Subject` (`volumes` par niveau, `DurationRule`), `Class` (`overrides`), `Lesson` (`WeekPattern` : both / even / odd, `locked`). |
| `defaults` | Profil de départ (matières, volumes, durées, horaires), assistant de création, noms automatiques (6A, 6B…), projet de démonstration. |
| `constraints` | Trait `Constraint` + `registry()`. Obligatoires (`hard.rs`) : références, grille/jours/créneaux, durées, chevauchements, déjeuner, volumes. Préférences (`soft.rs`) : trous, équilibre des semaines, répartition des matières, journées étalées. |
| `validate` | `validate(&Project) -> Report` : problèmes, état (complet / incomplet / invalide), volumes par classe et matière (paire, impaire, moyenne, cycle, restant), pauses déjeuner calculées pour l'affichage, pénalité de préférences. `check_locked_preserved`. |
| `ops` | Opérations d'édition. Les modifications de cours passent par `guarded()` : appliquées sur une copie, revalidées, **refusées si une nouvelle violation obligatoire apparaît** (le projet reste intact). |
| `precheck` | Contrôles préalables : paramètres (grille, jours, fenêtre déjeuner), matières sans durée, volumes non alignés ou non atteignables avec les durées (somme de pièces), capacité d'une matière à fin imposée, capacité horaire de la classe (borne supérieure tenant compte du déjeuner), cours verrouillés incohérents. |
| `generator` | Moteur de recherche (ci-dessous). |
| `format` | JSON versionné (`format`, `format_version`, `project`), migrations, contrôle d'intégrité à l'import. |

### Ajouter une contrainte

1. Créer un type implémentant `Constraint` (`id`, `label`, `kind`, `check`).
2. L'ajouter à `registry()`.
3. Elle s'applique automatiquement à l'édition manuelle (refus), à l'écran Validation et à
   la vérification des propositions. Si le générateur doit la respecter pendant la
   recherche, ajouter l'élagage correspondant dans `generator.rs` (sinon le validateur
   rejettera les propositions qui la violent : `InternalError`, jamais de faux succès).

## Générateur

**Méthode : recherche arborescente complète avec retour arrière** (programmation par
contraintes « à la main », sans bibliothèque externe), documentée en tête de
`crates/edt-core/src/generator.rs`.

- En V1, les classes sont **indépendantes** (pas de professeurs ni de salles partagés) :
  chaque classe est résolue séparément, les plus chargées d'abord, avec une part équitable
  du temps restant ; les classes ayant atteint leur part sont retentées avec le reliquat.
- **Variables** : séances (durée, occurrence toutes/paire/impaire, jour, début) à ajouter
  pour chaque matière jusqu'à atteindre exactement le volume du cycle (une séance « toutes
  les semaines » compte double).
- **Choix de variable** : MRV (matière ayant le moins de placements possibles).
- **Choix de valeur** : score heuristique traduisant les préférences (séances hebdomadaires
  d'abord, séance d'une seule semaine pour le reliquat, semaine la moins chargée,
  répartition sur plusieurs jours, compacité, journées commençant tôt).
- **Élagage valide** (ne supprime aucune solution) : masques de bits `u128` par semaine et
  jour (chevauchements, créneaux fermés) ; durées et heures de fin autorisées ; pause
  déjeuner (propriété monotone) ; atteignabilité exacte du reste (programmation dynamique) ;
  capacité libre restante.
- **Brisure de symétrie** : séances d'une même matière dans un ordre canonique strict.
- **Redémarrages** : limite de nœuds doublée à chaque tour, ordre légèrement perturbé ;
  chaque tour est complet, donc un tour terminé sans solution **démontre**
  l'impossibilité.
- **Amélioration** : une fois une solution trouvée, jusqu'à 24 solutions complètes
  supplémentaires (≤ 150 ms par classe) ; on garde celle de plus faible pénalité selon le
  validateur.
- **Proposition partielle** : après une preuve d'impossibilité, recherche bornée maximisant
  le volume placé.
- **Vérification** : la proposition complète du projet est revalidée par `validate` et
  `check_locked_preserved` ; en cas d'écart, résultat `InternalError` sans proposition.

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
  `subject_volumes`, `classes`, `class_overrides`, `lessons`.
- Enregistrement = transaction qui remplace le projet complet.
- Migrations : liste ordonnée `MIGRATIONS`, version dans `PRAGMA user_version` ; une base
  créée par une version plus récente est refusée.
- Export / import JSON versionné (`format_version` = 1). L'import crée **un nouveau projet**
  enregistré ; il ne touche jamais le projet ouvert.

## Interface

- `ui/src/api/` : types miroirs, transport (`backend.ts` : Tauri ou HTTP), commandes typées.
- `ui/src/store.tsx` : état global (projet, écran, notifications, confirmations, tâche).
- Glisser-déposer implémenté avec les événements pointeur (fiable dans les webviews ;
  `dragDropEnabled: false` dans `tauri.conf.json`).
- Aucun appel réseau externe ; fonctionne hors ligne.

## Préparation web / mobile (non développée)

- Web : servir `dist/` + un serveur exposant `AppService::dispatch` (prototype :
  `edt-devserver`), ou compiler `edt-core` en WebAssembly (aucune dépendance système).
- Mobile : Tauri 2 cible Android/iOS avec la même interface ; icônes déjà générées.
