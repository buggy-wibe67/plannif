# EDT Collège — emplois du temps de collège (V1)

Application de bureau hors ligne pour créer et gérer les emplois du temps des classes d'un
collège français : assistant de création, matières et volumes horaires, horaires et pause
du midi, semaines paires / impaires, édition manuelle avec contrôle immédiat des
contraintes, génération automatique, sauvegarde locale et échange JSON.

- Moteur métier, validation et génération : **Rust** (`crates/edt-core`)
- Application de bureau : **Tauri 2** (`src-tauri`)
- Interface : **React + TypeScript** (`ui/`)
- Sauvegarde : **SQLite** locale (`crates/edt-store`)

Sans compte, sans service en ligne, sans dépendance payante.

## Limites de la V1

- La génération concerne **uniquement les classes** : professeurs (services,
  disponibilités), salles, groupes et cours partagés seront ajoutés plus tard.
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

1. **Projets** → « Projet de démonstration » (une classe par niveau, emploi du temps
   généré) ou « Nouveau projet » (assistant).
2. **Matières et volumes**, **Classes**, **Paramètres et contraintes** : ajuster le profil.
3. **Emplois du temps** : cliquer pour ajouter, glisser pour déplacer, « Générer… » pour
   une proposition à accepter ou rejeter.
4. **Validation** : erreurs, heures restantes, préférences. **Ctrl+S** pour enregistrer.

Un fichier de démonstration est aussi fourni : `demo/college-demo.edt.json` (Projets →
Importer).

## Performances mesurées du générateur

Mesures réelles (`cargo run --release -p edt-core --example bench`), profil horaire par
défaut, mercredi après-midi libéré sauf mention, sur un portable AMD Ryzen 5 PRO 3500U
(4 cœurs / 8 fils), Debian 13. Les classes sont résolues indépendamment (V1).

| Configuration | Classes | Résultat | Temps |
|---|---|---|---|
| 1 classe par niveau | 4 | solution complète | ≈ 0,15 s |
| 1 classe par niveau, mercredi entier travaillé | 4 | solution complète | ≈ 0,11 s |
| 4 classes par niveau | 16 | solution complète | ≈ 0,65 s |
| 6 classes par niveau | 24 | solution complète | ≈ 0,9 s |
| 8 classes par niveau | 32 | solution complète | ≈ 1,4 s |
| 10 classes par niveau | 40 | solution complète | ≈ 1,6 s |

L'essentiel du temps est consacré à l'amélioration des préférences (≤ 150 ms par classe) ;
la première solution est trouvée en quelques millisecondes par classe. Aucune autre
configuration n'a été mesurée : ces chiffres ne garantissent rien pour des paramètres très
contraints, qui peuvent atteindre la limite de temps (le résultat l'indique alors
explicitement, sans le présenter comme une impossibilité).

## Documentation

- [SPEC.md](SPEC.md) — règles fonctionnelles et hypothèses
- [ARCHITECTURE.md](ARCHITECTURE.md) — organisation et décisions techniques
- [AGENTS.md](AGENTS.md) — conventions de développement (Codex, Claude)
- [HANDOFF.md](HANDOFF.md) — état vérifié, commandes de test, points à reprendre
- [TODO.md](TODO.md) — tâches restantes et évolutions
