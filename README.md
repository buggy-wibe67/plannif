# EDT Collège — emplois du temps de collège

Application de bureau hors ligne pour créer et gérer les emplois du temps des classes d'un
collège français : assistant de création, matières et volumes horaires, horaires et pause
du midi, semaines paires / impaires, **professeurs** (matières, disponibilités,
affectations, services), édition manuelle avec contrôle immédiat des contraintes,
génération automatique coordonnée entre les classes puis amélioration des préférences
(trous, répartition), génération partielle explicite, annuler / rétablir, **salles**
(types, capacités, disponibilités, besoins des matières, génération avec salles),
**groupes** (populations élémentaires sans noms d'élèves, demi-groupes, groupes de
plusieurs classes, cours communs, dédoublements et alignements de séances), exports CSV
et HTML imprimable, sauvegarde locale et échange JSON.

- Moteur métier, validation et génération : **Rust** (`crates/edt-core`)
- Application de bureau : **Tauri 2** (`src-tauri`)
- Interface : **React + TypeScript** (`ui/`)
- Sauvegarde : **SQLite** locale (`crates/edt-store`)

Sans compte, sans service en ligne, sans dépendance payante.

## Limites (V2.3.1)

- Un seul professeur et au plus une salle par enseignement ; pas de co-intervention.
- Parcours simplifié : un professeur créé = une matière ; la répartition automatique
  cherche des services de 18h à 21h (paramètres de planification, pas une règle
  statutaire) et signale ceux qu'elle ne peut pas atteindre ; les installations
  spécialisées (laboratoires, gymnase) ne sont pas créées automatiquement.
- Groupes : les élèves ne sont jamais nommés ; les découpages différents selon les
  matières doivent être décrits par des populations d'intersection (l'application
  n'invente pas qui est avec qui).
- Capacité des salles (contrôles préalables) : condition nécessaire sur le cycle
  (créneaux ouverts, disponibles et libres face aux heures qui ne peuvent utiliser que
  ces salles). Elle démontre les pénuries évidentes (ex. un gymnase pour trop de
  classes) mais pas celles qui tiennent aux horaires (même jour, pause déjeuner,
  professeurs) : celles-là restent détectées par la recherche, ou par la limite de temps
  annoncée comme telle.
- Génération : recherche exacte avec retour arrière (salles comprises) ; une limite de
  temps n'est jamais présentée comme une impossibilité. Les calculs par population
  coûtent environ 10 à 30 % de temps en plus que la V2.2 sur les jeux sans groupes
  (mêmes résultats).
- Exports : CSV et page HTML imprimable (PDF via l'impression du navigateur) ; pas de
  PDF natif.
- L'objectif de service des professeurs est informatif (écarts affichés, non bloquants).
- La pause des professeurs est une règle distincte, désactivée par défaut.
- Cycle abstrait de deux semaines (paire / impaire) : pas de dates réelles ni de vacances.
- Pas de récréations ; grille au pas de 30 minutes.
- Plateformes : **seul Linux (Debian 13, x86_64) a été testé** (voir `HANDOFF.md`).
  Windows et macOS sont des cibles prévues mais **non vérifiées**.

## Prérequis

- Rust ≥ 1.92 (V2.3 testée avec 1.99.0 ; si la chaîne par défaut est plus ancienne :
  `rustup override set stable` dans le dossier du projet) — <https://rustup.rs>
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
cargo fmt --all --check
cargo test --workspace --exclude edt-college
npm run build
```

Tests automatisés de l'interface (Playwright, dans un navigateur, contre `edt-devserver`
avec une base **temporaire** distincte : aucune donnée utilisateur n'est touchée) :

```bash
npx playwright install chromium        # une fois (ou EDT_E2E_CHANNEL=chrome si Google Chrome est installé)
npm run test:e2e
EDT_E2E_EXECUTABLE=/usr/bin/chromium npm run test:e2e   # Chromium du système (Debian)
```

Mesures du générateur :

```bash
cargo run --release -p edt-core --example quality -- 30000   # qualité, jeux reproductibles (bench/)
cargo run --release -p edt-core --example bench              # rapidité, configurations V2
cargo run --release -p edt-core --example rooms_bench        # salles (V2.2)
cargo run --release -p edt-core --example groups_bench       # groupes et alignements (V2.3)
```

## Démarrage rapide

### Parcours simplifié (recommandé)

1. **Projets → Créer un collège** : nom du projet et nombre de classes par niveau ;
   récapitulatif, puis création : classes, professeurs par matière avec leur salle
   personnelle, première répartition.
2. **Professeurs et répartition** : services visés 18h–21h (paramètres modifiables),
   alertes de services incomplets, ajustements (attribuer, fixer, transférer, souhaits
   par niveau, renommer, ajouter, supprimer), recalcul avec aperçu.
3. **Emplois du temps → Générer…**, accepter, enregistrer.

Les autres réglages (matières, disponibilités, salles spécialisées, groupes, alignements,
poids) sont sous « Réglages avancés » et restent appliqués.

### Parcours détaillé

1. **Projets** → « Projet de démonstration » (une classe par niveau, 11 professeurs
   partagés, emploi du temps généré) ou « Nouveau projet » (assistant).
2. **Matières et volumes**, **Classes**, **Paramètres et contraintes** : ajuster le profil.
3. **Professeurs** (matières, disponibilités) puis **Affectations** (aucune affectation
   n'est créée automatiquement).
4. **Emplois du temps** (vue par classe ou par professeur) : cliquer pour ajouter,
   glisser pour déplacer, « Générer… » (mode « classes seules » ou « avec professeurs »)
   pour une proposition à accepter ou rejeter.
5. **Salles** (facultatif) : salles (saisie en série possible), types de salles par
   matière, effectifs dans **Classes**, puis « Mode avec salles ». La salle d'un cours se
   choisit dans son formulaire (salles compatibles et libres listées) ; vue par salle
   dans **Emplois du temps** ; « Exporter… » pour le CSV ou la page imprimable. Projets →
   « Démonstration avec salles » pour un exemple (8 classes, salles spécialisées
   partagées).
6. **Groupes** (facultatif) : découper une classe (assistant « dédoubler »), créer des
   groupes d'une ou plusieurs classes (ex. langues), leur donner des enseignements
   (volume, professeur, salles autorisées), « Répartir une matière » entre classe
   entière et groupes sans doubler les heures, créer des **alignements** (dédoublement,
   barrette) et placer leurs séances depuis la grille (« Séance alignée… »). Projets →
   « Démonstration avec groupes » pour un exemple complet. Dans **Emplois du temps**,
   vue par groupe et filtre par population.
7. **Validation** : erreurs, conflits de professeurs et de salles (cliquables), heures restantes,
   préférences. **Ctrl+S** pour enregistrer, **Ctrl+Z** / **Ctrl+Maj+Z** pour annuler /
   rétablir.

Un fichier de démonstration est aussi fourni : `demo/college-demo.edt.json` (Projets →
Importer).

## Groupes et alignements : mesures (V2.3)

`cargo run --release -p edt-core --example groups_bench -- 30000`, 2026-12-02, poste
Debian 13 (Intel Core i7-4710HQ, 8 fils), jeux reproductibles (paires de 5e en
demi-groupes, dédoublement sciences / technologie aligné, barrette de LV2 commune à deux
classes, professeurs et salles partagés, mode avec professeurs et avec salles). Détail et
comparaison avec la V2.2 : `bench/results/groupes-30s.md`.

| Classes | Groupes | Alignements | 1re solution | Total avec amélioration | Score (sans → avec) |
|---|---|---|---|---|---|
| 2 | 6 | 5 | 7 ms | 1,7 s | 330 → 20 |
| 4 | 12 | 10 | 20 ms | 2,9 s | 897 → 56 |
| 8 | 24 | 20 | 72 ms | 5,4 s | 1 872 → 153 |
| 16 | 48 | 40 | 0,29 s | 9,9 s | 4 035 → 362 |

Toutes complètes et revalidées (0 erreur, volumes par population exacts). Aucune autre
taille n'a été mesurée.

## Qualité des propositions (V2.1)

Jeux reproductibles de `bench/` (professeurs spécialisés partagés, mercredi après-midi
fermé, indisponibilités, exceptions paire/impaire, cours verrouillés), mode « avec
professeurs », **même limite de 30 s** avant et après. Mesures du 2026-12-02 dans
l'environnement cloud de développement (Intel Xeon 2 vCPU) — à refaire sur le poste
cible. Détail : `bench/results/`.

| Jeu | Version | 1re solution | Total | Trous classes | Trous profs | Amplitude moy. classes | Écart paire/impaire | Même matière même jour | Fractionnements | Score |
|---|---|---|---|---|---|---|---|---|---|---|
| 4 classes | V2 | 2 ms | 0,07 s | 5 (3h) | 44 (51h) | 6h18 | 2h | 12 | 5 | 800 |
| 4 classes | V2.1 | 3 ms | 0,87 s | 0 | 0 | 6h36 | 3h | 1 | 3 | 34 |
| 16 classes | V2 | 12 ms | 0,36 s | 29 (29h30) | 128 (160h) | 6h18 | 33h | 80 | 32 | 2 769 |
| 16 classes | V2.1 | 13 ms | 2,7 s | 0 | 5 (3h30) | 6h33 | 9h | 13 | 16 | 213 |
| 36 classes | V2 | 31 ms | 0,78 s | 50 (47h30) | 317 (347h) | 6h15 | 74h | 181 | 80 | 5 580 |
| 36 classes | V2.1 | 31 ms | 5,9 s | 0 | 10 (6h30) | 6h31 | 18h | 26 | 25 | 424 |
| 16 classes, 1 professeur surchargé | V2 | — | 0 s | génération entièrement bloquée, aucune proposition | | | | | | |
| 16 classes, 1 professeur surchargé | V2.1 (partielle) | 6 ms | 1,5 s | 8 classes générées complètes, 8 exclues (planning actuel conservé) | | | | | | |

Trous et écarts cumulés sur toutes les classes (ou tous les professeurs) et les deux
semaines du cycle. Les propositions V2 ont été réévaluées avec les mêmes définitions
(`--evaluate`). L'amplitude moyenne des classes, qui n'est pas dans le score, augmente
légèrement (≈ +15 min). Le score pondéré n'est pas une preuve d'optimalité.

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

Mesures V2 (avant l'amélioration V2.1). Ces
chiffres ne valent que pour ces configurations : des services très chargés, des
disponibilités réduites ou de nombreux cours verrouillés peuvent rendre la recherche
beaucoup plus longue et atteindre la limite de temps — le résultat l'indique alors
explicitement, **sans** le présenter comme une impossibilité. La qualité des
préférences mesurée alors est remplacée par la section « Qualité des propositions
(V2.1) » ci-dessus.

## Documentation

- [SPEC.md](SPEC.md) — règles fonctionnelles et hypothèses
- [ARCHITECTURE.md](ARCHITECTURE.md) — organisation et décisions techniques
- [AGENTS.md](AGENTS.md) — conventions de développement (Codex, Claude)
- [HANDOFF.md](HANDOFF.md) — état vérifié, commandes de test, points à reprendre
- [TODO.md](TODO.md) — tâches restantes et évolutions
