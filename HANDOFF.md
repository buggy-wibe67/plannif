# HANDOFF — état vérifié et reprise

Dernière mise à jour : 2026-12-01 (session Claude, création de la V1).

## État

V1 fonctionnelle : moteur Rust (modèle, contraintes, validation, contrôles préalables,
générateur), sauvegarde SQLite avec migrations, service applicatif commun, coquille
Tauri 2, interface React complète (6 écrans + aide), projet de démonstration.

Dépôt git : commit initial de la V1 sur `main`.

## Vérifié (réellement exécuté)

| Vérification | Commande | Résultat |
|---|---|---|
| Tests Rust (37) | `cargo test --workspace --exclude edt-college` | tous réussis |
| Typage + build interface | `npm run build` | OK |
| Formatage | `cargo fmt --all` | appliqué |
| Compilation application de bureau (debug) | `cargo build -p edt-college` | OK (Linux) |
| Lancement de la fenêtre Tauri (debug + `vite` sur :1420) | `./target/debug/edt-college` | fenêtre ouverte ; création du projet de démonstration via IPC, base SQLite créée dans le dossier de données, glisser-déposer fonctionnel dans WebKitGTK |
| Interface dans un navigateur via `edt-devserver` | `cargo run -p edt-devserver` | projets, démo, glisser-déposer (refus expliqué + déplacement valide), formulaire (refus 1h30 à 14h00), génération → aperçu → acceptation, validation, paramètres, matières, classes, enregistrement |
| Performances générateur | `cargo run --release -p edt-core --example bench` | voir README (4 à 40 classes : 0,1 à 1,6 s) |

| Version finale + paquet Debian | `npm run tauri build -- --bundles deb` | OK : `target/release/edt-college` et `target/release/bundle/deb/EDT Collège_0.1.0_amd64.deb` (4,5 Mo) |
| Lancement de la version finale (interface embarquée, sans Vite) | `./target/release/edt-college` | fenêtre ouverte, projet de démonstration créé via IPC et enregistré en SQLite |

Non testé : installation du `.deb`, AppImage, boîte de dialogue native d'export dans la
fenêtre Tauri (testée seulement en navigateur, par téléchargement).

### Couverture des tests (crates)

- `edt-core/tests/rules.rs` : volumes sur deux semaines (1h + 1h une semaine sur deux =
  1h30), exemples 4h30→9h / 2h30→5h, chevauchements selon les occurrences, bornes 08h00 /
  17h00 (fin exacte à 17h00), créneau fermé, séance 10h00–11h30 + pause affichée,
  refus de 90 min à un autre horaire, 30 min et 120 min hors EPS refusées, pauses valides
  et invalides, pause différente selon la semaine, verrous, déplacement refusé sans
  modification, statut incomplet, suppression avec confirmation, surcharge par classe,
  ajout de matière.
- `edt-core/tests/generation.rs` : démo soluble, 10 classes, configuration manifestement
  impossible (capacité), pause impossible expliquée avant génération, impossibilité
  démontrée par recherche exhaustive, **pas de faux succès après délai** (40 classes,
  1 ms), annulation, verrous conservés, génération d'une seule classe.
- `edt-core/tests/demo_file.rs` : fichier de démo importable et complet, import invalide.
- `edt-store` : sauvegarde / réouverture (mémoire et fichier), migrations idempotentes,
  base plus récente refusée.
- `edt-app` : cycle complet via le répartiteur (création, génération en arrière-plan,
  acceptation, enregistrement, réouverture, duplication), import en erreur sans écraser le
  projet ouvert, déplacement refusé, proposition refusée si le projet a changé.

## Plateformes

- **Linux (Debian 13, x86_64, X11)** : testé (voir ci-dessus).
- **Windows, macOS : non testés.** Aucun code spécifique, mais rien n'a été compilé ni
  exécuté sur ces systèmes.

## Particularité de l'environnement de cette session

La machine n'avait pas les en-têtes WebKitGTK (`libwebkit2gtk-4.1-dev`…) et pas d'accès
`sudo`. Pour compiler Tauri, les paquets `-dev` ont été téléchargés (`apt-get download`)
et extraits dans un dossier temporaire, utilisé via `PKG_CONFIG_PATH` /
`PKG_CONFIG_SYSROOT_DIR`. Sur une machine normale, installer les prérequis du README
(`sudo apt install libwebkit2gtk-4.1-dev …`) suffit.

Versions : Rust 1.93.1, Node 20.19.2. `tauri-plugin-dialog` est fixé à 2.8.0 (et `tauri`
2.12.x dans `Cargo.lock`) car les versions plus récentes exigent Rust 1.94 ; les paquets
npm `@tauri-apps/*` sont alignés (api 2.12.5, cli 2.12.6, plugin-dialog 2.8.4).

## Commandes utiles

```bash
cargo test --workspace --exclude edt-college     # tests du moteur, de la base, du service
npm run build                                     # typage TypeScript + build de l'interface
npm run tauri dev                                 # application de bureau (nécessite WebKitGTK)
cargo run -p edt-devserver                        # interface sur http://127.0.0.1:1421 (après npm run build)
cargo run --release -p edt-core --example bench   # mesures du générateur
cargo run --release -p edt-core --example inspect # emploi du temps de démo + avertissements
cargo run --release -p edt-core --example export_demo -- demo/college-demo.edt.json
```

## Points à reprendre

1. Tester `npm run tauri build` sous Windows et macOS (et la boîte de dialogue d'export).
2. Qualité des propositions : quelques préférences non satisfaites subsistent (trous d'1h,
   séances d'EPS fractionnées). Piste : recherche locale après génération (TODO.md).
3. Préparer le passage à des ressources partagées (professeurs, salles) : le générateur
   suppose des classes indépendantes (`generate` résout classe par classe).
4. Les tâches de génération terminées non acceptées restent en mémoire jusqu'à
   acceptation / rejet (sans gravité ; nettoyage possible).
5. Pas de tests automatisés de l'interface (TypeScript strict + tests manuels seulement).
