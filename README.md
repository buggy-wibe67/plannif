# EDT Collège — emplois du temps de collège (V2)

Application de bureau hors ligne pour créer et gérer les emplois du temps des classes d'un
collège français : assistant de création, matières et volumes horaires, horaires et pause
du midi, semaines paires / impaires, **professeurs** (matières, disponibilités,
affectations, services), édition manuelle avec contrôle immédiat des contraintes,
génération automatique coordonnée entre les classes, sauvegarde locale et échange JSON.

- Moteur métier, validation et génération : **Rust** (`crates/edt-core`)
- Application de bureau : **Tauri 2** (`src-tauri`)
- Interface : **React + TypeScript** (`ui/`)
- Sauvegarde : **SQLite** locale (`crates/edt-store`)

Sans compte, sans service en ligne, sans dépendance payante.

## Limites de la V2

- Un seul professeur par enseignement d'une classe ; pas encore de salles, de groupes,
  d'enseignements partagés entre professeurs ni de cours communs à plusieurs classes.
- L'objectif de service des professeurs est informatif (écarts affichés, non bloquants).
- La pause des professeurs est une règle distincte, désactivée par défaut.
- Cycle abstrait de deux semaines (paire / impaire) : pas de dates réelles ni de vacances.
- Pas de récréations ; grille au pas de 30 minutes.
- Plateformes : **seul Linux (Debian 13, x86_64) a été testé** (voir `HANDOFF.md`).
  Windows et macOS sont des cibles prévues mais **non vérifiées**.

## Prérequis

- Rust ≥ 1.92 (testé avec 1.93.1) — <https://rustup.rs>
- Node.js ≥ 20.19 (testé avec 20.19.2) et npm
- Dépendances système de Tauri 2 : <https://tauri.app/start/prerequisites/>
  - Debian / Ubuntu :

    ```bash
    sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
    ```

  - Windows : WebView2 (inclus dans Windows 10/11 récents) et Visual Studio Build Tools (C++).
  - macOS : Xcode Command Line Tools (`xcode-select --install`).

## Installation

```bash
npm ci
```

## Lancer l'application de bureau

```bash
npm run tauri dev
```

Version optimisée et paquets d'installation (dans `target/release/bundle/`) :

```bash
npm run tauri build
```

Sous Linux, seul le paquet Debian a été produit et testé jusqu'au lancement de
l'exécutable :

```bash
npm run tauri build -- --bundles deb
```

Les projets sont enregistrés dans une base SQLite du dossier de données de l'application
(Linux : `~/.local/share/fr.edtcollege.app/edt-college.sqlite`).

## Lancer l'interface dans un navigateur (développement)

Sans WebKitGTK, l'interface peut être utilisée dans un navigateur, branchée sur le même
moteur Rust via un serveur HTTP local (127.0.0.1 uniquement, base dans `data/`) :

```bash
npm run build
```

```bash
cargo run -p edt-devserver
```

puis ouvrir <http://127.0.0.1:1421>. Pour le rechargement à chaud : `cargo run -p
edt-devserver` dans un terminal et `npm run dev:web` dans un autre (<http://localhost:1420>).

## Tests

```bash
cargo test --workspace --exclude edt-college
```

```bash
npm run build
```

Mesure des performances du générateur :

```bash
cargo run --release -p edt-core --example bench
```

## Démarrage rapide

1. **Projets** → « Projet de démonstration » (une classe par niveau, 11 professeurs
   partagés, emploi du temps généré) ou « Nouveau projet » (assistant).
2. **Matières et volumes**, **Classes**, **Paramètres et contraintes** : ajuster le profil.
3. **Professeurs** (matières, disponibilités) puis **Affectations** (aucune affectation
   n'est créée automatiquement).
4. **Emplois du temps** (vue par classe ou par professeur) : cliquer pour ajouter,
   glisser pour déplacer, « Générer… » (mode « classes seules » ou « avec professeurs »)
   pour une proposition à accepter ou rejeter.
5. **Validation** : erreurs, conflits de professeurs (cliquables), heures restantes,
   préférences. **Ctrl+S** pour enregistrer.

Un fichier de démonstration est aussi fourni : `demo/college-demo.edt.json` (Projets →
Importer).

## Performances mesurées du générateur (V2)

Mesures réelles du 2026-12-01 (`cargo run --release -p edt-core --example bench`), profil
horaire par défaut, mercredi après-midi libéré sauf mention, limite de 60 s, sur un
portable AMD Ryzen 5 PRO 3500U (4 cœurs / 8 fils), Debian 13. Les professeurs sont
créés par l'affectation **de démonstration** (`demo_staffing` : par matière, classes
données à un professeur jusqu'à 18h de service). Avec ce schéma, toutes les classes
partagent au moins un professeur : chaque configuration forme **une seule composante**
résolue globalement.

| Mode | Classes | Professeurs | Résultat | Temps |
|---|---|---|---|---|
| classes seules | 4 | — | solution complète | 0,10 s |
| classes seules | 16 | — | solution complète | 0,44 s |
| classes seules | 40 | — | solution complète | 1,05 s |
| avec professeurs | 4 | 11 | solution complète | 0,15 s |
| avec professeurs | 16 | 25 | solution complète | 0,70 s |
| avec professeurs | 24 | 41 | solution complète | 1,05 s |
| avec professeurs | 32 | 49 | solution complète | 1,42 s |
| avec professeurs | 40 | 64 | solution complète | 1,83 s |
| avec professeurs + ½ journée indisponible par professeur | 16 | 25 | solution complète | 1,05 s |
| avec professeurs + ½ journée indisponible par professeur | 40 | 64 | solution complète | 1,88 s |

Une part importante du temps va à l'amélioration des préférences (budget borné). Ces
chiffres ne valent que pour ces configurations : des services très chargés, des
disponibilités réduites ou de nombreux cours verrouillés peuvent rendre la recherche
beaucoup plus longue et atteindre la limite de temps — le résultat l'indique alors
explicitement, **sans** le présenter comme une impossibilité. La qualité des
préférences (trous, répartition) est nettement moins bonne en mode « avec professeurs »
(pénalité ×5 environ). Le tableau complet est dans `HANDOFF.md`.

## Documentation

- [SPEC.md](SPEC.md) — règles fonctionnelles et hypothèses
- [ARCHITECTURE.md](ARCHITECTURE.md) — organisation et décisions techniques
- [AGENTS.md](AGENTS.md) — conventions de développement (Codex, Claude)
- [HANDOFF.md](HANDOFF.md) — état vérifié, commandes de test, points à reprendre
- [TODO.md](TODO.md) — tâches restantes et évolutions
