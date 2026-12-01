# HANDOFF — état vérifié et reprise

Dernière mise à jour : 2026-12-01 (session Claude, V2 : déjeuner, professeurs, génération
coordonnée).

## État

V2 fonctionnelle, livrée en commits distincts sur `main` :

1. Déjeuner : fenêtre 11h00–13h30, plus de notion de milieu de journée.
2. Professeurs : modèle, SQLite (migration 2), JSON v2, écran.
3. Affectations et services (migration 3), écran « Affectations ».
4. Contraintes obligatoires des professeurs.
5. Générateur coordonné, modes « classes seules » / « avec professeurs ».
6. Interface : vue par professeur, conflits cliquables, mode de génération.
7. Compatibilité V1 et démonstration avec professeurs partagés.
8. Documentation et vérifications.

## Vérifié (réellement exécuté)

| Vérification | Commande | Résultat |
|---|---|---|
| Tests Rust (62) | `cargo test --workspace --exclude edt-college` | tous réussis |
| Typage + build interface | `npm run build` | OK |
| Formatage | `cargo fmt --all --check` | OK |
| Application de bureau (debug) | `cargo build -p edt-college` | OK (Linux) |
| Fenêtre Tauri V2 (debug + `vite` :1420) | `./target/debug/edt-college` | fenêtre ouverte ; projet de démonstration V2 créé via IPC (professeurs affichés dans les cours) |
| Scénario complet dans l'interface (navigateur via `edt-devserver`) | voir ci-dessous | OK |
| Mesures | `cargo run --release -p edt-core --example bench -- 60000` | tableau ci-dessous |

### Scénario d'interface vérifié (navigateur, `edt-devserver`)

Nouveau projet (2 classes de 6e, mercredi après-midi libéré) → création de 3 professeurs
dans l'écran Professeurs (Mme Martin FRA+HG, lundi 8h–10h indisponible ; M. Dupont
MATH+SCI, exception semaine impaire vendredi 15h–16h30 ; Mme Petit LV1+AP+MUS+EPS) →
affectations groupées dans l'écran Affectations (« Affectations complètes », services
15h / 15h / 20h) → génération « avec professeurs », toutes les classes → « Solution
complète valide avec professeurs » → aperçu (vue professeur) → acceptation →
enregistrement → **redémarrage du serveur** → réouverture depuis l'écran Projets :
49 cours, 3 professeurs, disponibilités et 16 affectations relues, état complet, 0 erreur.

Aussi vérifiés : saisie graphique des disponibilités (toutes semaines, exceptions paire et
impaire), affectation incompatible signalée avec boutons de correction, déplacement refusé
avec explication dans la vue professeur, conflit d'indisponibilité créé en modifiant une
disponibilité puis accès au cours depuis l'écran Validation (classe, semaine et cours mis
en évidence), indisponibilités hachurées dans la vue professeur.

Non vérifié : export JSON par la boîte de dialogue native Tauri, `npm run tauri build`
en V2 (le .deb n'a été produit qu'en V1), Windows et macOS.

### Couverture des tests

- `rules.rs` (19) : règles V1 + déjeuner V2 : fenêtre par défaut, trois pauses minimales
  (11h00–12h30, 11h30–13h00, 12h00–13h30 avec reprise à 13h30), pause plus longue, pause
  trop courte, plage libre hors fenêtre, journée 08h00–12h30 invalide, journées
  08h00–12h00 et 13h30–17h00 valides sans bloc affiché, même contrôle dans l'éditeur,
  pause différente selon la semaine, séance 10h00–11h30, refus de 90 min ailleurs.
- `teachers.rs` (8) : services sur deux semaines, affectation incompatible et correction,
  verrou conservant l'affectation, conflit d'un professeur entre deux classes, pair /
  impair compatibles, indisponibilité (dont exception impaire), revalidation après
  changement d'affectation, pause des professeurs désactivée par défaut puis activée.
- `generation_teachers.rs` (8) : génération coordonnée soluble (démo), mode classes
  seules (conflits signalés), affectations manquantes signalées, charge supérieure aux
  disponibilités (impossibilité par contrôle préalable), impossibilité démontrée par la
  recherche coordonnée, délai dépassé sans faux diagnostic (32 classes, 1 ms), cours
  verrouillés incompatibles entre classes, verrous conservés et autres classes respectées.
- `generation.rs` (10), `demo_file.rs` (2), `compat_v1.rs` (2 : import JSON V1, génération
  classes seules), `edt-store` (4 : dont ouverture d'une base SQLite V1), `edt-app` (5 :
  dont import V1 sans modifier le projet ouvert), tests unitaires (4).

## Mesures (2026-12-01, Ryzen 5 PRO 3500U, release, limite 60 s)

| Mode | Configuration | Classes | Professeurs | Résultat | Temps (ms) | Nœuds | Pénalité |
|---|---|---|---|---|---|---|---|
| classes seules | 1/niveau, mer. a.-m. libre | 4 | 11 | complète | 104 | 2 685 | 19 |
| classes seules | 1/niveau, mercredi entier | 4 | 11 | complète | 130 | 2 977 | 28 |
| classes seules | 4/niveau | 16 | 25 | complète | 440 | 11 673 | 79 |
| classes seules | 6/niveau | 24 | 41 | complète | 685 | 18 000 | 136 |
| classes seules | 8/niveau | 32 | 49 | complète | 873 | 23 309 | 177 |
| classes seules | 10/niveau | 40 | 64 | complète | 1 052 | 28 919 | 212 |
| avec professeurs | 1/niveau, mer. a.-m. libre | 4 | 11 | complète | 152 | 4 022 | 42 |
| avec professeurs | 1/niveau, mercredi entier | 4 | 11 | complète | 161 | 3 062 | 45 |
| avec professeurs | 4/niveau | 16 | 25 | complète | 698 | 22 546 | 472 |
| avec professeurs | 6/niveau | 24 | 41 | complète | 1 050 | 30 608 | 674 |
| avec professeurs | 8/niveau | 32 | 49 | complète | 1 418 | 40 603 | 1 040 |
| avec professeurs | 10/niveau | 40 | 64 | complète | 1 825 | 54 438 | 1 286 |
| + ½ journée indisponible / prof. | 1/niveau, mer. a.-m. libre | 4 | 11 | complète | 151 | 4 214 | 101 |
| + ½ journée indisponible / prof. | 4/niveau | 16 | 25 | complète | 1 046 | 42 319 | 627 |
| + ½ journée indisponible / prof. | 6/niveau | 24 | 41 | complète | 1 545 | 52 556 | 897 |
| + ½ journée indisponible / prof. | 8/niveau | 32 | 49 | complète | 1 470 | 72 398 | 1 120 |
| + ½ journée indisponible / prof. | 10/niveau | 40 | 64 | complète | 1 878 | 79 474 | 1 492 |

Professeurs créés par `demo_staffing` (≤ 18h par professeur et par matière) : chaque
configuration forme une seule composante. Aucune autre configuration n'a été mesurée.

## Plateformes

- **Linux (Debian 13, x86_64, X11)** : testé (tests, navigateur, fenêtre Tauri debug).
- **Windows, macOS : non testés.**

## Environnement de cette session

Pas de `sudo` : les en-têtes WebKitGTK ont été extraits dans un dossier temporaire
(`apt-get download` + `PKG_CONFIG_SYSROOT_DIR`) pour compiler Tauri. Sur une machine
normale, installer les prérequis du README. Versions : Rust 1.93.1, Node 20.19.2 ;
`tauri-plugin-dialog` 2.8.0 / `tauri` 2.12.x (les versions suivantes exigent Rust 1.94).

Incident pendant les tests : lors d'un lancement automatisé de la fenêtre Tauri, la
fenêtre n'a pas été trouvée à temps et deux clics `xdotool` ont été envoyés à la position
courante de la souris sur le bureau, hors de l'application.

## Commandes utiles

```bash
cargo test --workspace --exclude edt-college
npm run build
npm run tauri dev
cargo run -p edt-devserver          # http://127.0.0.1:1421 après npm run build
cargo run --release -p edt-core --example bench -- 60000
cargo run --release -p edt-core --example export_demo -- demo/college-demo.edt.json
```

## Points à reprendre

1. `npm run tauri build` et tests sous Windows / macOS.
2. Qualité des propositions avec professeurs (pénalité ~5× le mode classes seules) ;
   préférences propres aux professeurs.
3. Le contrôle `CAPACITE_PROFESSEUR` est global : il bloque toute la génération ; le
   rendre propre à la composante concernée.
4. Robustesse de la recherche sur des établissements réels très contraints (pas
   d'apprentissage de conflits) ; envisager CP-SAT avant les salles et les groupes.
5. Pas de tests automatisés de l'interface.
