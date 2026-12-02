# AGENTS.md — conventions communes (Codex, Claude et contributeurs)

Ce fichier est la **référence commune** de développement. `CLAUDE.md` y renvoie sans
dupliquer son contenu. Les règles fonctionnelles sont dans `SPEC.md`, les choix techniques
dans `ARCHITECTURE.md`, l'état vérifié dans `HANDOFF.md`, les tâches dans `TODO.md`.

## Avant toute modification

1. Lire `AGENTS.md`, `HANDOFF.md`, puis `SPEC.md` / `ARCHITECTURE.md` selon la tâche.
2. Examiner l'état du dépôt : `git status`, `git diff`, `git log --oneline -10`.
3. **Préserver le travail existant** : ne pas écraser ni annuler des modifications non
   commitées que l'on n'a pas faites ; les signaler.
4. Ne jamais lancer deux agents (Codex et Claude) **en écriture simultanée** dans la même
   copie de travail. Utiliser des branches ou des copies séparées (`git worktree`).

## Organisation

| Dossier | Rôle | Dépendances autorisées |
|---|---|---|
| `crates/edt-core` | Modèle, règles, validation, contrôles préalables, générateur, format JSON | `serde`, `serde_json` uniquement. **Jamais** Tauri, SQLite ni code d'interface. |
| `crates/edt-store` | Sauvegarde SQLite + migrations | `edt-core`, `rusqlite` |
| `crates/edt-app` | Service applicatif (état du projet ouvert, commandes, tâches de génération) | `edt-core`, `edt-store` |
| `crates/edt-devserver` | Serveur HTTP local (dev / future version web) | `edt-app`, `tiny_http` |
| `src-tauri` | Coquille de bureau : une seule commande `api` → `AppService::dispatch` | `edt-app`, `tauri` |
| `ui/` | Interface React + TypeScript | Parle au moteur **uniquement** via `ui/src/api/` |

## Règles de code

- **Toute la validation métier est en Rust** (`edt-core`). L'interface n'implémente aucune
  règle : elle affiche les `Issue` renvoyées par le moteur.
- Les modifications manuelles et la vérification des résultats générés utilisent **le même
  validateur** (`edt_core::validate`).
- Durées et heures : **minutes entières** (`u32`), jamais de flottants.
- Chaque problème a un **code stable** (`edt_core::issues::codes`) et un message en français.
  Ne jamais renommer un code existant (l'interface et les tests s'y réfèrent).
- Nouvelle contrainte : implémenter `Constraint` (`crates/edt-core/src/constraints/`), l'ajouter
  au `registry()`, ajouter un test. Une préférence (`Soft`) ne doit jamais produire de
  `Severity::Error`.
- Nouvelle commande : l'ajouter dans `AppService::dispatch` (`crates/edt-app`), puis dans
  `ui/src/api/client.ts`. Rien à modifier dans `src-tauri`. Une commande qui modifie le
  projet passe par `state_json(libellé, …)` : elle devient une action annulable.
- Préférences : définies une seule fois dans `edt_core::metrics` (indicateurs et score),
  utilisées par l'optimisation (`optimize`) avec les mêmes fonctions par journée. Une
  nouvelle préférence pondérée : poids dans `PreferenceWeights`, calcul dans `metrics`
  **et** clé correspondante dans `optimize`, test de cohérence du score.
- Le générateur ne doit jamais présenter une proposition partielle comme complète, ni
  une estimation comme une preuve d'impossibilité ; une composante n'est bloquée que par
  une preuve.
- Schéma SQLite : **ajouter** une migration à la fin de `MIGRATIONS` (`crates/edt-store`) ;
  ne jamais modifier une migration publiée.
- Format JSON : incrémenter `FORMAT_VERSION` et ajouter une étape dans `format::migrate`.
- Interface **entièrement en français**. Textes courts, écrans sobres.
- Le générateur ne doit **jamais** présenter une limite de temps comme une preuve
  d'impossibilité, ni proposer une solution non vérifiée par le validateur.
- Le professeur d'un cours est **déduit** de l'affectation (classe, matière) ; ne pas le
  stocker dans le cours. L'application ne crée jamais d'affectation automatiquement
  (`demo_staffing` est réservé à la démonstration et aux mesures).
- Deux modes de génération (`GenerationMode`) : toute évolution du générateur doit
  préserver le mode « classes seules » (V1) et ne jamais qualifier de « complet avec
  professeurs » un résultat sans affectations complètes (`teachers_complete`).
- Codes liés aux salles : préfixe `SALLE_`. Un placement « avec salles » non trouvé n'est
  jamais une preuve d'impossibilité tant que le choix de salle n'est pas exhaustif.
- Codes liés aux professeurs : préfixe `PROF_` ou `AFFECTATION_` (voir
  `precheck::is_teacher_code`).

## Vérifications avant de rendre la main

```bash
cargo fmt --all
cargo test --workspace --exclude edt-college
npm run build
npm run test:e2e        # interface (Playwright, base temporaire)
```

`src-tauri` (`edt-college`) nécessite les bibliothèques système WebKitGTK sous Linux
(voir `README.md`) : `cargo build -p edt-college` quand elles sont disponibles.

Mettre à jour `HANDOFF.md` (état vérifié, commandes exécutées, points à reprendre) et
`TODO.md` à la fin de chaque session. Ne déclarer « testé » que ce qui a été exécuté.

## Langue et style

- Code, identifiants : anglais ; commentaires, documentation, messages : français.
- Rust : `cargo fmt` (configuration `rustfmt.toml`). TypeScript : `strict`.
- Verrouillage des dépendances : `Cargo.lock` et `package-lock.json` sont versionnés ;
  versions exactes dans `package.json`.
