# HANDOFF — état vérifié et reprise

Dernière mise à jour : 2026-12-02 en soirée (session Claude, **parcours simplifié de
configuration**, branche `simplification-configuration`, créée depuis
`v2.3.1-finitions` à `192f615` — branche locale, non publiée sur GitHub).

## Parcours simplifié de configuration

### Environnement

Machine ServeurIA (Debian 13), compte `ia`, `/home/ia/Musique/plannif`, Rust 1.99.0
(surcharge `stable` du dossier), Node 22.23.2, Chromium Debian 156. `Cargo.lock` et
`package-lock.json` inchangés. Aucun nouvel import / export.

### Nouveau parcours

1. **Projets → Créer un collège** : nom + nombre de classes de 6e, 5e, 4e, 3e →
   récapitulatif (classes, professeurs, salles, besoins et services par matière,
   hypothèses) → création en une opération (`create_simple_project`).
2. **Professeurs et répartition** (`StaffingScreen`) : indicateurs, plage de service,
   par matière besoin / attribué / explication, par professeur classes, résumé par
   niveau, service, écart, alerte, heures placées ; attribuer (fixe), fixer, transférer,
   retirer, souhait par niveau, renommer professeur et salle, ajouter, supprimer avec
   réattribution ; recalcul avec aperçu.
3. **Emplois du temps** : génération inchangée.
- « Réglages avancés » dans la navigation : matières, professeurs (disponibilités),
  salles, groupes, affectations, paramètres — contraintes toujours appliquées.
- Tableau de bord sur l'écran Projets ; nombre de classes modifiable dans « Classes »
  (aperçu puis application).

### Hypothèses de calcul (voir SPEC « Parcours simplifié »)

- Plage 18h–21h = paramètres de planification (`Settings.staffing`), pas une règle
  statutaire ; heures = moyennes hebdomadaires sur le cycle paire / impaire.
- Un enseignement (classe, matière) = un bloc, un seul professeur ; un professeur créé =
  une matière ; sciences de 6e = 1h30 SVT + 1h30 physique-chimie (bloc commun retiré).
- Nombres de professeurs essayés de ⌊T/18h⌋ à ⌈T/21h⌉ ; solveur exact par motifs ; repli
  sans jamais dépasser 21h ; explications des services hors plage.
- Une salle personnelle par professeur créé (ordinaire, sans capacité), en salle
  attitrée ; aucune salle spécialisée exigée ; mode avec salles activé.

### Exceptions impossibles à satisfaire (affichées, jamais masquées)

- Besoin inférieur à un service (arts plastiques, musique, technologie, sciences pour
  peu de classes) : « 4h affectées, 14h manquantes pour atteindre la cible de 18h ».
- Total qui ne se partage pas (ex. Français 70h : 3 professeurs > 21h, 4 < 18h).
- Blocs qui ne se combinent pas (ex. LV2 225h en blocs de 2h30 : seuls 8 blocs = 20h
  tiennent dans la plage ; 90 n'est pas un multiple de 8).
- Souhaits impossibles (plus de classes que disponibles, au-delà de 21h) : refusés.
- Exemples mesurés (`cargo run -p edt-core --example staffing_demo -- 4 4 4 4`) :
  16 classes → 25 professeurs, 9 services incomplets ; 6/5/5/4 → 29, 6 incomplets ;
  10/10/9/9 → 50, 1 incomplet ; 30×4 → 165 professeurs, 1 incomplet, en quelques ms.

### Tests réellement exécutés (ServeurIA, 2026-12-02)

| Vérification | Commande | Résultat |
|---|---|---|
| Formatage | `cargo fmt --all --check` | OK |
| Tests Rust | `cargo test --locked --workspace --exclude edt-college` | **157 réussis** (142 avant) |
| Clippy edt-core | `cargo clippy -p edt-core` | 15 avertissements (inchangé) |
| Interface | `npm run build` | OK |
| Tests d'interface | `RUSTUP_TOOLCHAIN=stable EDT_E2E_EXECUTABLE=/usr/bin/chromium npm run test:e2e` | **23 réussis** (19 + 4 `e2e/simplification.spec.ts`) |
| Application de bureau | `cargo build --locked -p edt-college` | OK (compilation seulement) |
| Navigateur (serveur de développement, base temporaire) | assistant, récapitulatif, écran de répartition | vérifiés à l'écran ; deux retouches de mise en page |

Tests ajoutés : `tests/staffing.rs` (12 : besoins sans double comptage et sciences de
6e ; services 18–21h quand c'est possible, dont 76h de maths en blocs 4h30/3h30 ; cas
impossible malgré un total suffisant ; petite matière ; exemple français 6A, 6B, 4A, 4B
= 18h ; une salle personnelle par professeur ; affectations fixées conservées et pas de
doublons après recalcul ; souhaits et demandes incompatibles ; suppression avec
réattribution sans perte de cours ; changement du nombre de classes ; génération
complète depuis le projet créé (4 et 8 classes, salles personnelles utilisées) ; anciens
projets non réorganisés) ; test unitaire du solveur ; SQLite (affectations fixées,
souhaits, plage) ; répartiteur (aperçu sans création, création en une opération,
attribution fixée, recalcul, nombre de classes, annuler, réouverture) ;
`e2e/simplification.spec.ts` (création → attribution → recalcul → génération →
enregistrement → réouverture → nombre de classes).

### Limites / à faire

- Fenêtre Tauri : seulement compilée ; contenu jamais vu sur ce poste (capture
  impossible sous Wayland). À faire devant la fenêtre : « Créer un collège »,
  répartition, génération, enregistrement, réouverture.
- Professeurs multi-matières non créés par le parcours ; la répartition ne tient pas
  compte des disponibilités des professeurs (services seulement).
- Imports CSV / JSON simplifiés : prévus à l'étape suivante.

### Livraison

- Branche locale `simplification-configuration` ; `main` non modifiée ; aucun push forcé.
- **Push impossible depuis ServeurIA** (`could not read Username for
  'https://github.com'`) : bundle complet vérifié
  `/home/ia/Musique/plannif-simplification-configuration.bundle` (historique de
  `simplification-configuration`, `v2.3.1-finitions`, `v2.3-groupes`, `v2.2-salles`).

```bash
git fetch /chemin/plannif-simplification-configuration.bundle simplification-configuration:simplification-configuration
git push -u origin simplification-configuration
```

## V2.3.1 — finitions des groupes

### Environnement

Machine ServeurIA (Debian 13), compte `ia`, `/home/ia/Musique/plannif`, Rust 1.99.0
(surcharge `stable` du dossier), Node 22.23.2, Chromium Debian 156. `Cargo.lock` et
`package-lock.json` inchangés.

### Fait

1. **Salles autorisées des enseignements de groupe** dans l'écran Groupes (et même
   composant pour les classes entières dans l'écran Salles) : « aucune restriction » ou
   « salles choisies », incompatibilités expliquées par le moteur
   (`rooms::teaching_room_options` : désactivée, type, capacité face au public réel,
   jamais disponible ; disponibilités partielles et valeurs inconnues signalées),
   salles incompatibles non sélectionnables, refus expliqué si un cours placé est
   contredit (`group_ops::set_group_allowed_rooms`), annuler / rétablir, enregistrement.
2. **Séance alignée depuis la grille** (`AlignedSessionDialog`) : alignement, jour,
   heure, salle de chaque cours ; aperçu (groupes, classes, matières, professeurs,
   salles possibles, durée, semaines) et essai réel de la commande
   (`preview_aligned_session`, qui exécute `add_aligned_session` sur une copie) ;
   création atomique, une seule action annulable. Commande métier réutilisée
   (`add_aligned_session`, désormais avec les salles).
3. **Capacité des salles** (`precheck::room_capacity_checks`) : condition de Hall sur le
   cycle (voir SPEC), `SALLE_CAPACITE_INSUFFISANTE` bloquante / `SALLE_CAPACITE_TENDUE`
   avertissement, détail `Precheck::room_capacity` ; alignements : salles distinctes
   simultanées (Hall sur les membres) dans `alignment_problems`.

### Tests réellement exécutés (ServeurIA, 2026-12-02)

| Vérification | Commande | Résultat |
|---|---|---|
| Formatage | `cargo fmt --all --check` | OK |
| Tests Rust | `cargo test --locked --workspace --exclude edt-college` | **142 réussis** (133 avant) |
| Clippy edt-core | `cargo clippy -p edt-core` | 15 avertissements (inchangé) |
| Interface | `npm run build` | OK |
| Tests d'interface | `RUSTUP_TOOLCHAIN=stable EDT_E2E_EXECUTABLE=/usr/bin/chromium npm run test:e2e` | **19 réussis** (16 + 3 `e2e/finitions.spec.ts`) |
| Application de bureau | `cargo build --locked -p edt-college` | OK (compilation ; fenêtre non relancée pour cette étape) |
| Navigateur (serveur de développement, base temporaire) | démonstration avec groupes | dialogue « Séance alignée » (aperçu, refus expliqué) et choix des salles d'un groupe (explications) vérifiés à l'écran ; largeur du menu des salles corrigée |

Tests ajoutés : `tests/room_capacity.rs` (manque de gymnase : 96h pour 80h, arrêt
immédiat par preuve ; types alternatifs réalisables puis pénurie avec un seul type ;
cours commun compté une fois ; séances alignées et salles simultanées ; aucune fausse
pénurie sur la démonstration avec groupes, `groups_project` 1/2/4/8 et `rooms_project`
2/4/6) ; `tests/rooms.rs` : deux tests adaptés (pénurie désormais démontrée dès les
contrôles préalables) et un nouveau cas d'impossibilité que seule la recherche
démontre ; `tests/groups.rs` (+2 : salles d'un groupe expliquées et appliquées ;
séance alignée avec salles atomique, cours verrouillé, aperçu) ; `edt-app` (+1 : salles
d'un groupe et séance alignée par le répartiteur, une action, annuler, réouverture) ;
`e2e/finitions.spec.ts` (3).

Vérifications demandées, couvertes par les suites exécutées : ancien projet sans
groupes (`compat_v1`, `json_aller_retour_et_ancien_format`, base V1, `e2e/app.spec.ts`,
`e2e/salles.spec.ts`) ; démonstration avec groupes (génération complète, réouverture,
`e2e/finitions.spec.ts`) ; volumes reçus par population (`groups_generation`,
`e2e/groupes.spec.ts`) ; services des professeurs (`volumes_eleves_et_service_professeur`,
`demonstration_groupes_generee_complete`) ; exports (`exports_avec_groupes`,
`e2e/salles.spec.ts`) ; sauvegarde et réouverture (SQLite, répartiteur, e2e).

### Restant / limites

- Fenêtre Tauri : seulement compilée pour cette étape ; son contenu n'a jamais été vu sur
  ce poste (capture impossible sous Wayland). À faire devant la fenêtre native : ouvrir
  la démonstration avec groupes, écran Groupes → enseignements → salles autorisées,
  Emplois du temps → « Séance alignée… », génération, export JSON par la boîte native,
  fermeture et réouverture.
- Capacité des salles : condition globale sur le cycle ; les pénuries liées aux
  horaires (même jour, déjeuner, professeurs) ne sont pas démontrées à l'avance.
- Pas de contrôle analogue pour les professeurs au-delà de la charge totale.

### Livraison

- Branche locale `v2.3.1-finitions` ; `main` non modifiée ; aucun push forcé.
- **Push impossible depuis ServeurIA** : `git push -u origin v2.3.1-finitions` →
  « could not read Username for 'https://github.com' » (aucun identifiant).
- Bundle complet vérifié : `/home/ia/Musique/plannif-v2.3.1-finitions.bundle`
  (historique complet de `v2.3.1-finitions`, `v2.3-groupes` et `v2.2-salles`) ; pour
  publier depuis un poste authentifié :

```bash
git fetch /chemin/plannif-v2.3.1-finitions.bundle v2.3.1-finitions:v2.3.1-finitions
git push -u origin v2.3.1-finitions
```

## V2.3 — groupes, dédoublements et alignements

### Environnement réellement utilisé

Machine **ServeurIA** (Debian 13, Intel Core i7-4710HQ, 8 fils), compte `ia`, dépôt
`/home/ia/Musique/plannif`. Rust 1.99.0 (`stable`, surcharge rustup limitée au dossier ;
défaut 1.85.1 inchangé), Node 22.23.2, Chromium Debian 156 pour les tests d'interface.
Rien n'a été exécuté sur le poste `/home/ghost`. `Cargo.lock` et `package-lock.json` :
inchangés depuis la V2.2.

### Commits (sur `v2.3-groupes`)

1. `8652adf` Modèle et validation : populations, groupes, publics, alignements ;
   validation par population ; opérations ; migration SQLite 6 ; format JSON 6.
2. `9e67095` Générateur : populations, séances alignées (unités à plusieurs cours,
   salles avec retour arrière par cours), contrôles préalables, amélioration par blocs,
   démonstration avec groupes.
3. `8376a0b` Commandes de l'application, exports, persistance testée.
4. `6beb3b1` Interface : écran Groupes, vue par groupe, filtre par population, cours
   parallèles, formulaire (public), tests d'interface du scénario complet.
5. `41555c6` Mesures (jeux reproductibles avec groupes, non-régression V2.2).
6. Documentation (ce commit).

### Utilisable

- Populations élémentaires disjointes par classe (sans noms), découpage d'une population
  ou d'une classe (les groupes suivent), réunion (refusée si un groupe n'a qu'une partie
  de la classe), effectifs facultatifs (inconnu ≠ 0) et cohérents.
- Groupes d'une ou plusieurs classes : création, modification (références conservées),
  suppression expliquée puis confirmée, effectif calculé, groupes partageant des élèves ;
  assistant de dédoublement ; enseignements de groupe (volume, professeur) ; répartition
  explicite classe entière / groupes (remplacement, aperçu des heures par élève).
- Contraintes : chevauchement par population (classe entière contre sous-groupe,
  groupes qui se recoupent), groupes disjoints simultanés autorisés, professeur et salle
  uniques, capacité selon le public réel, déjeuner / trous / charge / volumes par
  population, écart de volume par population signalé.
- Alignements : création avec contradictions expliquées (élèves ou professeur communs,
  durée, positions, volume), séances alignées ajoutées, déplacées, verrouillées,
  supprimées d'un seul tenant (refus expliqué, rien ne bouge).
- Génération et amélioration : séances alignées placées ensemble, salles choisies avec
  retour arrière pour chaque cours, salles attitrées, salles imposées indépendantes,
  composantes liées par groupes / alignements / professeurs / salles, périmètre élargi
  aux classes liées (annoncé), impossibilité démontrée distincte de la limite de temps,
  annulation, aperçu, validation indépendante.
- Interface : écran Groupes, vue par groupe, vue classe (cours communs, cours parallèles
  côte à côte, filtre par population ou groupe), public dans le formulaire ; tout est
  annulable. Exports CSV (une ligne par cours, classes d'origine, public, groupe,
  alignement) et HTML (vue par groupe, cours parallèles regroupés).
- Données : migration SQLite 6, format JSON 6 ; anciens projets ouverts sans
  modification (chaque classe = une population entière). Démonstration avec groupes.

### Tests réellement exécutés (ServeurIA, 2026-12-02)

| Vérification | Commande | Résultat |
|---|---|---|
| Formatage | `cargo fmt --all --check` | OK |
| Tests Rust | `cargo test --locked --workspace --exclude edt-college` | **133 réussis** (107 avant ; +14 `tests/groups.rs`, +9 `tests/groups_generation.rs`, +1 SQLite, +2 répartiteur) |
| Clippy edt-core | `cargo clippy -p edt-core` | 15 avertissements (16 avant ; aucun nouveau) |
| Interface | `npm run build` | OK |
| Tests d'interface | `RUSTUP_TOOLCHAIN=stable EDT_E2E_EXECUTABLE=/usr/bin/chromium npm run test:e2e` | **16 réussis** (11 + 5 `e2e/groupes.spec.ts`) |
| Application de bureau | `cargo build --locked -p edt-college` | OK |
| Fenêtre de développement | `GDK_BACKEND=x11 RUSTUP_TOOLCHAIN=stable XDG_DATA_HOME=<temporaire> npm run tauri dev` | fenêtre « Emplois du temps – Collège » affichée, interface V2.3 chargée (écran Groupes compris), base créée au schéma 6 (tables `populations`, `student_groups`, `alignments`) ; contenu visuel non capturé (Wayland) |
| Mesures | `cargo run --release -p edt-core --example groups_bench -- 30000` ; `rooms_bench` et `quality` en V2.2 et V2.3 | `bench/results/groupes-30s.md` |
| Interface dans le navigateur | serveur de développement (base temporaire), démonstration avec groupes | vue classe (complet, cours parallèles côte à côte, étiquettes de groupes) et écran Groupes vérifiés visuellement |

Tests ajoutés : `tests/groups.rs` (groupes disjoints simultanés, groupes qui se
recoupent, classe entière contre sous-groupe, regroupement de plusieurs classes et jour
fermé, volumes élèves et service, doublement signalé, capacité d'un regroupement sans
double comptage, effectifs, déjeuner et trous par population, alignement valide et
contradictions, déplacement atomique, renommage et suppression, découpage sans perte) ;
`tests/groups_generation.rs` (démonstration complète, amélioration préservant
alignements et volumes, périmètre élargi, impossibilité d'alignement démontrée,
contradiction bloquante, annulation, 4 classes, exports, JSON et ancien format 5) ;
`edt-store` (aller-retour groupes / alignements / cours alignés verrouillés) ; `edt-app`
(répartiteur : dédoublement, groupe commun, cours, annuler / rétablir, sauvegarde,
réouverture, duplication, suppression expliquée ; démonstration) ;
`e2e/groupes.spec.ts` (création des groupes → répartition / affectations → alignement →
génération → validation → sauvegarde → réouverture).

Mesures (limite 30 s) : jeux avec groupes 2 / 4 / 8 / 16 classes tous complets (1re
solution 7 / 20 / 72 / 288 ms). Sans groupes, mêmes solutions et scores qu'en V2.2, temps
+10 à +30 % (calculs par population).

### Limites connues / reste à faire

- Salles autorisées d'un enseignement de groupe : non modifiables dans l'interface
  (modèle, validation, génération prêts).
- Séance alignée : placement depuis l'écran Groupes ou la génération, pas par clic dans
  la grille.
- Pas de contrôle préalable de capacité des salles : un manque de salle donne une limite
  de temps annoncée comme telle (constaté sur un jeu à un seul gymnase pour 16 classes).
- Surcoût de temps de 10 à 30 % sur les projets sans groupes.
- Fenêtre Tauri : lancée (fenêtre, chargement, base au schéma 6) mais contenu visuel
  non vérifié sur ce poste (capture impossible sous Wayland) ; à regarder à l'écran.
- Établissements réels avec options multiples : non mesurés.

### Livraison

- Branche `v2.3-groupes` (locale) ; `main` non modifiée ; aucun push forcé.
- **Push impossible depuis ServeurIA** : `git push -u origin v2.3-groupes` → « could not
  read Username for 'https://github.com' » (aucun identifiant GitHub ni `gh`).
- Bundle Git complet (historique de `v2.3-groupes` et `v2.2-salles`) :
  `/home/ia/Musique/plannif-v2.3-groupes.bundle`, vérifié par `git bundle verify` et
  par un clone de contrôle (même commit que la branche). Pour publier depuis un poste
  authentifié :

```bash
git fetch /chemin/plannif-v2.3-groupes.bundle v2.3-groupes:v2.3-groupes
git push -u origin v2.3-groupes
```

### Commandes

```bash
rustup override set stable            # si la chaîne par défaut est < 1.92
npm ci
cargo test --locked --workspace --exclude edt-college
npm run build
EDT_E2E_EXECUTABLE=/usr/bin/chromium npm run test:e2e
cargo run --release -p edt-core --example groups_bench -- 30000
npm run tauri dev
```

## Préparation du poste « ServeurIA » (2026-12-02 soir)

### Environnement réellement utilisé

Les commandes de cette session ont été exécutées sur la machine **ServeurIA**
(Debian 13 trixie, noyau 6.12, x86_64), compte `ia`, dépôt
`/home/ia/Musique/plannif`, session GNOME Wayland (`DISPLAY=:0`). Ce n'est **pas** le
terminal de l'utilisateur (`/home/ghost/Musique/plannif`), qui n'existe pas sur cette
machine : rien n'a été exécuté dans l'environnement `/home/ghost`.

| Outil | Version observée |
|---|---|
| Git | 2.47.3 |
| Rust (défaut rustup) | 1.85.1 — **trop ancien** (`rust-version` 1.89, 1.92 pour `src-tauri`) |
| Rust utilisé | `stable` = **1.99.0**, par surcharge rustup limitée au dossier (`rustup override set stable`, enregistrée dans `~/.rustup/settings.toml`, hors dépôt) ; défaut 1.85.1 inchangé pour les autres projets ; `cargo` lancé en sous-processus (Playwright, `tauri dev`) depuis le dépôt utilise aussi 1.99.0 ; `RUSTUP_TOOLCHAIN=stable` passé en plus explicitement |
| Node / npm | 22.23.2 / 10.9.8 |
| WebKitGTK 4.1, libxdo, ayatana-appindicator, librsvg (`-dev`) | installés (absents en début de session, installés ensuite par l'utilisateur) |
| Navigateur e2e | Chromium Debian 156 (`/usr/bin/chromium`), pas de Chromium Playwright téléchargé |

### Correction du test e2e `salles.spec.ts` (« génération en mode avec salles et contrôle »)

- **Symptôme** : 1 échec, 3 tests suivants non lancés (mode série). L'assertion globale
  `.issue-error .issue-code` /^SALLE_/ → 0 trouvait `SALLE_AUCUNE_COMPATIBLE`.
- **Comportement réel vérifié** (instantané de la page) : après acceptation de la
  proposition partielle, « Contraintes obligatoires » = 0 violation (aucune erreur de
  salle dans le planning) ; `SALLE_AUCUNE_COMPATIBLE` (6A, SVT, labo de 24 places pour 28
  élèves) apparaît **uniquement** dans « Contrôles avant génération », ce qui est attendu.
  Le moteur était correct ; le test mélangeait planning actuel et contrôles préalables, et
  ne passait que si la vérification précédait la réponse asynchrone de `precheck`.
- **Interface** (`ValidationScreen.tsx`) : sections nommées (`aria-label`) ; contrôles
  préalables avec état de chargement explicite (`aria-busy`, « Vérification… »), erreur
  affichée (« Contrôles indisponibles ») au lieu d'une section vide, réponse périmée
  ignorée, mention « Concernent une nouvelle génération, pas le planning actuel ».
- **Test** : assertions ciblées — planning : message « toutes les contraintes
  obligatoires… respectées » et aucun code `SALLE_` ; contrôles : attente de
  `aria-busy="false"`, exactement un problème `SALLE_`, code `SALLE_AUCUNE_COMPATIBLE`,
  pour 6A et SVT. Aucun délai fixe.
- `playwright.config.ts` : `EDT_E2E_EXECUTABLE` pour utiliser un Chromium du système.

### Vérifications réellement exécutées sur ServeurIA

| Vérification | Commande | Résultat |
|---|---|---|
| Dépendances front | `npm ci` | OK (lockfile respecté, 0 vulnérabilité) |
| Formatage | `cargo fmt --all --check` | OK |
| Tests Rust | `cargo test --locked --workspace --exclude edt-college` (1.99.0) | **107 réussis** |
| Interface | `npm run build` | OK |
| Tests e2e (avant correction) | Chromium système | 7 réussis, 1 échec, 3 non lancés |
| Tests e2e (après correction) | `RUSTUP_TOOLCHAIN=stable EDT_E2E_EXECUTABLE=/usr/bin/chromium npm run test:e2e` | **11 réussis**, puis 11 / 11 sur deux relances |
| Application de bureau | `cargo +stable build --locked -p edt-college` | OK (3 min 33 s) |
| Fenêtre de développement | `RUSTUP_TOOLCHAIN=stable XDG_DATA_HOME=<temporaire> npm run tauri dev` (Wayland, puis `GDK_BACKEND=x11`) | processus lancé sans erreur ; base SQLite créée dans le dossier temporaire ; fenêtre « Emplois du temps – Collège » 1360×860 affichée (XWayland) ; la WebView a chargé l'interface depuis Vite (cache WebKit) |

Données utilisateur : `~/.local/share/fr.edtcollege.app` non créé ni modifié (dossier
de données temporaire pour `tauri dev`, base temporaire pour les e2e).

### Non vérifié (à faire par l'utilisateur, devant l'écran)

- **Contenu visuel** de la fenêtre Tauri : la capture d'écran sous GNOME Wayland renvoie
  une image uniforme (rendu WebKit composité) ; ni l'affichage de l'interface ni une
  interaction (créer le projet de démonstration, générer, enregistrer, rouvrir) n'ont
  été observés.
- Boîtes de dialogue natives (export / import JSON), `npm run tauri build -- --bundles
  deb`, lancement de l'exécutable release.
- Tout ce qui concerne le poste `/home/ghost` (autre machine ou compte) : versions des
  outils, tests, fenêtre.

## V2.2 — corrections du générateur (salle imposée, retour arrière) et salles attitrées

### Commits de cette étape (sur `v2.2-salles`, après `027aae2`)

1. `40b66c0` Correction 1 — salle imposée et position verrouillée indépendantes.
2. `7f4c5f4` Correction 2 — retour arrière sur le choix des salles (preuve rétablie).
3. `d2163b0` Salle attitrée des professeurs (préférence).
4. `17c408f` Correction 2 (performances) — tours initiaux gloutons sur les salles.
5. Documentation (ce commit).

### Terminé

- **Quatre combinaisons** : salle imposée seule → le cours peut changer de jour /
  heure et garde sa salle ; position verrouillée seule → horaire conservé, salle
  choisie ou changée (mode avec salles) ; les deux → tout conservé ; aucun → tout peut
  changer. Le cours replacé garde son identité (id, matière, occurrence, drapeaux). Une
  salle imposée est respectée aussi en mode sans salles. Validateur
  (`check_locked_preserved` + contrôle de la salle imposée), recherche (une unité par
  cours replacé), optimisation (séance à position verrouillée jamais déplacée ni
  échangée ; salle imposée seule autorisée) et libellé du formulaire adaptés.
- **Retour arrière sur les salles** : chaque placement est essayé avec chaque salle
  compatible, disponible et libre (salles jumelles — même type d'usage, mêmes
  disponibilités, même occupation — essayées une seule fois, sans perte de solution).
  Les 5 premiers tours courts n'essaient que la première salle libre (rapide) ; un
  épuisement y est sans valeur de preuve et fait passer aux alternatives ; ensuite la
  recherche est exhaustive : `Exhausted` ⇒ impossibilité démontrée (`Infeasible`).
  MRV inchangée ; limite de temps et annulation testées à chaque 128 nœuds, y compris
  dans les alternatives. `ClassStatus::Unproven` n'est plus produit.
- **Salle attitrée** (`Teacher.home_room`, facultative) : préférence seulement. Essayée
  d'abord quand elle convient (type, salles autorisées, capacité, active) ; pénalité
  configurable `weights.home_room` (défaut 2) par séance placée ailleurs alors qu'elle
  convenait ; jamais de déplacement d'un autre cours ni de contrainte ignorée ; salle
  imposée et type de salle priment ; plusieurs professeurs peuvent la partager, jamais
  simultanément. Écran Professeurs (sélection + colonne), Paramètres (poids),
  comparaison (« Hors salle attitrée »). Format JSON 5, migration SQLite 5 ; suppression
  d'une salle → préférence retirée ; salle inconnue refusée à la saisie.

### Tests réellement exécutés (environnement cloud, 2026-12-02 ~15h40)

| Vérification | Commande | Résultat |
|---|---|---|
| Tests Rust | `cargo test --workspace --exclude edt-college` | **107 réussis** |
| Formatage | `cargo fmt --all` (appliqué) | OK |
| Clippy edt-core | `cargo clippy -p edt-core` | 16 avertissements, identiques avant / après |
| Interface | `npm run build` | OK |
| Tests d'interface | `EDT_E2E_CHANNEL=chrome npx playwright test` | **11 réussis** (dont salle attitrée + réouverture) |
| Mesures salles | `cargo run --release -p edt-core --example rooms_bench` | voir `bench/results/salles-avant-30s.md` et `salles-apres-30s.md` |

Tests ajoutés : `tests/rooms.rs` — quatre combinaisons (efforts d'optimisation 0 et
3000 ; un cours à salle imposée doit être déplacé), salle imposée en mode sans salles,
salle saturée démontrée, **choix B forcé alors que A est examinée en premier**, petite
impossibilité démontrée ; `tests/home_rooms.rs` — salle attitrée disponible, occupée
(cours verrouillé non déplacé), incompatible (le laboratoire prime), partagée par deux
professeurs, sauvegarde / import / export / migration V4 / suppression ;
`edt-store` — aller-retour SQLite avec salle attitrée ; e2e — saisie dans l'écran
Professeurs et conservation après réouverture.

Mesures (limite 30 s, mêmes jeux, aucune salle attitrée dans ces jeux ; 1re solution /
total / score, plus bas = mieux) : avant 24/1613/73, 99/3220/157, 746/5888/277 ;
après 27/1608/73, 111/3272/157, 816/5892/277 (8, 16, 24 classes) — tous complets,
0 erreur, budget respecté. Aucun optimum n'est promis ; pas de seuil de temps dans les
tests automatisés.

### Reste / limites

- Rétablir la recherche exhaustive peut coûter cher sur un problème réellement
  impossible et grand : la limite de temps s'applique alors (diagnostic « limite de
  temps », jamais une fausse preuve).
- Pas de préférence « même salle pour une classe » ; groupes et dédoublements non
  commencés (hors périmètre de cette étape).
- Vérifications sur le poste Debian 13 non faites ; push GitHub : voir livraison.

## V2.2 — salles et exports

### Point de départ et dépendance

- Partie de `origin/v2.1-consolidation` (`3a7929e`), poussée par l'utilisateur.
  **La V2.1 n'est pas fusionnée dans `main`** (`main` = `eeed46e`) : `v2.2-salles`
  dépend de `v2.1-consolidation` ; fusionner d'abord la V2.1.
- Comme en V2.1 : travail dans un clone de l'environnement cloud (Ubuntu 24.04,
  Rust 1.97, Node 22) ; pas de terminal sur le poste ; **push GitHub refusé (403)** :
  commits livrés sous forme de *git bundle* vérifié.

### Commits

1. `068342e` Salles : modèle, persistance, validation, affectation manuelle et automatique.
2. `c03dd69` Interface des salles : écran Salles, effectifs, salle des cours, vue par salle.
3. `b23f0ef` Génération avec salles intégrée à la recherche et à l'optimisation.
4. `75ec576` Exports CSV et HTML imprimable des emplois du temps.
5. `b1ca0cf` Exemple d'export HTML (vérification visuelle).
6. Documentation et HANDOFF (ce commit).

### Terminé et utilisable

- Salles : création / modification / suppression sûre (confirmation, retrait des
  affectations), saisie en série, désactivation, types, capacité facultative,
  disponibilités paire / impaire.
- Effectif facultatif des classes (inconnu ≠ 0) ; capacité bloquante seulement si les
  deux sont connus.
- Besoins : types par matière (alternatives), salles autorisées par enseignement, salle
  d'un cours et salle imposée (distincte du verrou de position ; une position verrouillée
  peut recevoir une salle).
- Validation : conflits de salle (semaines communes), disponibilités, types,
  restrictions, capacité, salle inactive / inconnue ; mode avec salles = salle exigée.
  Les déplacements contrôlent classe, professeur et salle ; refus expliqués.
- Génération : mode sans salles inchangé ; mode avec salles intégré à la recherche et à
  l'amélioration, composantes fusionnées par salles partagées, cours conservés hors
  périmètre respectés, preuve `SALLE_AUCUNE_COMPATIBLE`, jamais de fausse preuve
  (résultat « aucune solution trouvée avec les salles »). Démonstration avec salles :
  solution complète avec professeurs et salles.
- Interface : écran Salles, effectifs dans Classes, salle dans le formulaire du cours
  (salles compatibles et libres pour le créneau, raisons sinon), salle affichée dans les
  cours, vue par salle, mode salles affiché dans la génération, annuler / rétablir pour
  toutes les opérations de salles.
- Données : migration SQLite 4, format JSON 4 ; anciens projets ouverts sans salles en
  mode sans salles, cours et paramètres conservés.
- Exports : CSV UTF-8 et page HTML imprimable (classe / professeur / salle, semaines).

### Tests réellement exécutés (environnement cloud)

| Vérification | Commande | Résultat |
|---|---|---|
| Tests existants (point de départ `3a7929e`) | `cargo test --workspace --exclude edt-college` | 80 réussis en fin de session V2.1 ; **non relancés** avant les premières modifications de cette session |
| Tests Rust | `cargo test --workspace --exclude edt-college` | **99 réussis** |
| Formatage | `cargo fmt --all --check` | OK |
| Interface | `npm run build` | OK |
| Tests d'interface | `EDT_E2E_CHANNEL=chrome npx playwright test` | **10 réussis** (5 V2.1 + 5 salles/exports) |
| Paquet / fenêtre Tauri | voir ci-dessous | voir ci-dessous |

Tests ajoutés : `tests/rooms.rs` (15 : conflit entre classes, paire/impaire,
capacité connue / inconnue, indisponibilité, type et salle imposée, position
verrouillée avec salle libre, suppression et désactivation, saisie en série, ancien
projet et format, mode avec salles, génération avec salles partagées, salle imposée et
verrou conservés, classes reliées uniquement par une salle, salle saturée sans fausse
preuve, aucune salle compatible, mode sans salles inchangé), `tests/exports.rs` (2),
test unitaire d'échappement, service (persistance, annuler / rétablir, suppression,
export / import JSON avec salles), `e2e/salles.spec.ts` (création des salles → besoins →
affectation (capacité refusée) → génération (impossibilité démontrée pour une classe puis
génération partielle) → contrôle → sauvegarde → réouverture → exports CSV et HTML).

### Reste à faire / limites

- (Corrigé ensuite : retour arrière sur les salles, voir plus haut.)
- Une salle par cours ; pas de ressources multiples, regroupements, dédoublements.
- (Corrigé ensuite : salle imposée et position verrouillée indépendantes.)
- PDF : via l'impression du navigateur (pas de PDF natif).
- Vérifications sur le poste Debian 13 et avec Rust 1.93.1 non faites.

### Commandes

```bash
git fetch <bundle> v2.2-salles:v2.2-salles && git checkout v2.2-salles
npm ci
cargo test --workspace --exclude edt-college
npm run test:e2e
npm run tauri dev
npm run tauri build -- --bundles deb
```

---

# Historique : V2.1


Dernière mise à jour : 2026-12-02 (session Claude, consolidation V2.1, branche
`v2.1-consolidation`).

## Point de départ constaté

- `main` local = `origin/main` = `eeed46e` (« Documentation V2… »), aucun fichier suivi
  modifié après ce commit sur le poste (comparaison des dates de modification ; la session
  n'avait pas de terminal sur le poste).
- Aucune branche `v2.1-consolidation`, ni locale ni distante.
- Les commits **13eaabe, 2953d70, b9d7939** annoncés par une session précédente
  **n'existent pas** (ni dans `.git` du poste, ni sur GitHub). Les corrections
  correspondantes ont été réalisées et testées dans cette branche.

## Où le travail a été fait (important)

La session n'avait **pas de terminal sur le poste** (seulement lecture/écriture de
fichiers) et **pas d'accès en écriture à GitHub** (compte non connecté à Claude). Tout a
été fait dans un clone du dépôt public, dans l'environnement cloud de la session :
Ubuntu 24.04, Intel Xeon 2 vCPU, Rust **1.97.0**, Node **22.23.5**, Google Chrome for
Testing 158, WebKitGTK 4.1 2.52. Les commits sont livrés sous forme de *git bundle*
(voir la réponse de la session) ; **rien n'a été poussé**.

## Commits de la branche

1. `37450cc` Mesure : indicateurs de qualité, jeux reproductibles, mesures avant V2.1.
2. `f8741ef` Génération partielle par composantes, amélioration des préférences, cycle de vie.
3. `4f9d48c` Interface : comparaison dans l'aperçu, capacité, génération partielle, annuler/rétablir.
4. Équilibre paire/impaire dans le score, réévaluation des mesures, documentation.

## Vérifié (réellement exécuté, environnement cloud)

| Vérification | Commande | Résultat |
|---|---|---|
| Base de départ (avant modification) | `cargo fmt --all --check` ; `cargo test --workspace --exclude edt-college` ; `npm ci` ; `npm run build` | OK ; 62 tests réussis |
| Formatage | `cargo fmt --all --check` | OK |
| Tests Rust (80) | `cargo test --workspace --exclude edt-college` | tous réussis |
| Typage + build interface | `npm run build` | OK |
| Tests d'interface (5) | `EDT_E2E_CHANNEL=chrome npm run test:e2e` | 5 réussis (base temporaire `/tmp/edt-e2e-*`) |
| Application de bureau (debug) | `cargo build --locked -p edt-college` | OK |
| Paquet Linux | `npm run tauri build -- --bundles deb` | OK : `target/release/bundle/deb/EDT Collège_0.1.0_amd64.deb` (4,5 Mo) |
| Lancement Tauri (release) | `target/release/edt-college` sous Xvfb, `HOME` temporaire, pilotage `xdotool` | fenêtre affichée ; projet de démonstration créé et généré via IPC (112 cours, « Complet ») |
| Export JSON natif puis réimportation | « Exporter en JSON » → boîte d'enregistrement GTK → fichier écrit (39 Ko) ; « Importer (JSON) » → boîte d'ouverture GTK | nouveau projet importé (112 cours, « Complet ») |
| Redémarrage et réouverture | relance de `edt-college` sur la même base | les deux projets relus depuis SQLite |
| Mesures avant / après | `cargo run --release -p edt-core --example quality -- 30000` (et `--evaluate`) | `bench/results/` |
| Clippy | `cargo clippy --workspace --exclude edt-college` | seulement des avertissements préexistants (`is_multiple_of`, types complexes) |

### Non vérifié (à faire sur le poste)

- **Sur le poste Debian 13** : rien n'a été exécuté sur le poste (tests, fenêtre,
  paquet). Commandes au § « Commandes ».
- **Rust 1.93.1** (version du poste) : compilation faite uniquement avec 1.97
  (téléchargement de la chaîne 1.93.1 bloqué dans l'environnement cloud). Aucune API
  récente n'a été utilisée volontairement ; `Cargo.lock` inchangé (tauri 2.12.x,
  tauri-plugin-dialog 2.8.0 conservés).
- Fenêtre Tauri, export natif, réimport et relance : vérifiés **dans l'environnement
  cloud** (Ubuntu 24.04, écran virtuel), pas sur le poste Debian 13.
- Windows, macOS.
- Le paquet n'a pas été installé (consigne respectée).

## Ce qui a changé en V2.1

### Fiabilité

- **Composantes bloquées** : les contrôles des professeurs (`CAPACITE_PROFESSEUR`,
  `PROF_AUCUN_CRENEAU`, `AFFECTATION_INCOMPATIBLE`) sont rangés par professeur
  (`Precheck::per_teacher`) et ne bloquent que la composante de ses classes. Détail de
  capacité (`TeacherCapacity` : charge, disponibles, ouvertes, indisponibles,
  enseignements). Seules des preuves bloquent ; test : charge égale aux disponibilités →
  solution complète.
- **Génération partielle explicite** (`allow_partial`, bouton « Lancer la génération
  partielle ») : composantes indépendantes générées, planning actuel des classes exclues
  conservé à l'identique ; résultat `partial`, `proposal_complete = false`. Sans elle :
  `infeasible`, aucune proposition, `excluded` et `partial_available`.
  **Changement de comportement** : une classe bloquée par les contrôles préalables
  (ex. `CAPACITE_INSUFFISANTE`) n'est plus remplie « au mieux » ; elle est exclue (test
  `configuration_manifestement_impossible` adapté). Les impossibilités démontrées par la
  recherche donnent toujours une proposition partielle maximale.
- **Cycle de vie** : tâches annulées et libérées à l'ouverture, la création, la fermeture
  ou la suppression du projet et au lancement d'une génération ; `generation_status` /
  `accept_proposal` refusent une tâche d'un autre projet (`GENERATION_AUTRE_PROJET`) ;
  l'interface oublie la tâche au changement de projet. Rejeter ne touche pas aux cours.

### Qualité

- `edt_core::metrics` : définitions (trou, amplitude, étalement, équilibre, répétitions,
  fractionnements) et score pondéré ; poids dans `settings.preferences.weights`
  (format JSON v3), réglables dans Paramètres.
- `edt_core::optimize` : recuit simulé à graine fixe après la première solution complète
  (déplacement, changement paire ↔ impaire, échange, fusion de séances), contraintes
  obligatoires vérifiées à chaque mouvement, verrous et autres classes intouchés,
  meilleure solution conservée, garde-fou final (validateur + score jamais supérieur à la
  première solution). Limite de temps = recherche + amélioration. Annulation pendant
  l'amélioration : `cancelled` avec la meilleure proposition (non appliquée).
- Effort par défaut : 50 000 itérations par séance (≈ 6 s pour 36 classes dans
  l'environnement cloud) ; `optimization_effort` dans `GenerationRequest`.
- `edt-core` compilé en `opt-level = 3` en profil de développement (sinon tests et
  `tauri dev` très lents).

### Interface

- Résultat explicite (complète / partielle / impossibilité / limite / annulation), phase
  recherche / amélioration, bouton « Arrêter (garder la meilleure proposition) ».
- Comparaison actuel / proposition (fenêtre de résultat et aperçu) avec unités et
  explications ; tableau de capacité ; ce que l'acceptation conserve.
- Annuler / rétablir : boutons ↶ ↷ (libellé de l'action en infobulle), Ctrl+Z,
  Ctrl+Maj+Z, Ctrl+Y ; historique de 100 actions par projet ouvert, vidé au changement
  de projet, conservé par l'enregistrement ; acceptation = une action.

## Mesures (2026-12-02, environnement cloud, limite 30 s, mode avec professeurs)

Avant = propositions du commit `37450cc` réévaluées avec les indicateurs actuels ;
après = V2.1. Détail complet : `bench/results/avant-30s.md`, `bench/results/apres-30s.md`.

| Jeu | Version | 1re sol. (ms) | Total (ms) | Trous classes nb / min | Trous profs nb / min | Ampl. classes moy. / max | Écart jours (min) | Écart semaines (min) | Même mat. même jour | Fract. | Étalées | Score | Pénalité validateur |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| specialises-4 | V2 | 2 | 69 | 5 / 180 | 44 / 3060 | 378 / 510 | 1950 | 120 | 12 | 5 | 26 | 800 | 66 |
| specialises-4 | V2.1 | 3 | 870 | 0 / 0 | 0 / 0 | 396 / 510 | 630 | 180 | 1 | 3 | 0 | 34 | 4 |
| specialises-16 | V2 | 12 | 361 | 29 / 1770 | 128 / 9600 | 378 / 540 | 9870 | 1980 | 80 | 32 | 47 | 2769 | 577 |
| specialises-16 | V2.1 | 13 | 2689 | 0 / 0 | 5 / 210 | 393 / 510 | 2760 | 540 | 13 | 16 | 0 | 213 | 52 |
| specialises-36 | V2 | 31 | 776 | 50 / 2850 | 317 / 20820 | 375 / 540 | 22080 | 4440 | 181 | 80 | 103 | 5580 | 1209 |
| specialises-36 | V2.1 | 31 | 5941 | 0 / 0 | 10 / 390 | 391 / 540 | 6180 | 1080 | 26 | 25 | 0 | 424 | 100 |
| impossible-16 | V2 | — | 0 | génération bloquée en entier | | | | | | | | | |
| impossible-16 | V2.1 (partielle) | 6 | 1531 | 0 / 0 | 0 / 0 | 375 / 510 | 2220 | 180 | 0 | 8 | 0 | 98 | 0 |

L'amplitude moyenne des classes (hors score) augmente d'environ 15 min. Mesures
reproductibles (graines fixes) tant que la limite de temps n'interrompt pas
l'amélioration.

## Tests ajoutés

- `edt-core/tests/v21.rs` (6) : composante bloquée par un professeur et génération
  partielle (classes exclues conservées à l'identique) ; capacité juste suffisante non
  déclarée impossible ; meilleure solution conservée, score interne = indicateurs,
  reproductibilité ; verrous et contraintes du profil (08h–17h, 90 min → 11h30, mercredi
  après-midi, pause) après amélioration ; limite de temps pendant l'amélioration ;
  annulation pendant l'amélioration.
- `edt-core/tests/benchsets.rs` (2), tests unitaires `metrics` (4).
- `edt-app` (+6) : résultat d'un ancien projet jamais appliqué ; tâche d'un autre projet
  refusée ; fermeture annule la génération et rejet conserve les cours (y compris
  enregistrés) ; annuler / rétablir (cours, verrou, affectation, refus non enregistré,
  validation cohérente, `dirty`) ; acceptation annulable en une action et historique
  vidé à la réouverture ; génération partielle par le service.
- `e2e/app.spec.ts` (5, Playwright) : création et affectation d'un professeur ;
  génération, aperçu comparatif et acceptation ; déplacement invalide refusé (glisser) ;
  annuler / rétablir (boutons et raccourcis) ; sauvegarde, fermeture, réouverture et
  rechargement.

## Commandes

```bash
cargo fmt --all --check
cargo test --workspace --exclude edt-college
npm ci
npm run build
npx playwright install chromium     # une fois ; ou EDT_E2E_CHANNEL=chrome
npm run test:e2e
npm run tauri dev                   # fenêtre de développement
npm run tauri build -- --bundles deb
cargo run --release -p edt-core --example quality -- 30000
cargo run -p edt-devserver          # http://127.0.0.1:1421 après npm run build
```

## Points à reprendre

1. Vérifier sur le poste : Rust 1.93.1, tests, `npm run test:e2e`, fenêtre Tauri, export
   par la boîte native et réimport, relance, `npm run tauri build` (tout cela n'a été
   exécuté que dans l'environnement cloud).
2. Pousser la branche `v2.1-consolidation` (depuis le bundle) et ouvrir une demande de
   fusion ; ne pas fusionner sans relecture.
3. Préférences propres aux professeurs ; amplitude dans le score si souhaité.
4. Génération partielle : proposer aussi un remplissage maximal des classes exclues.
5. Robustesse sur des établissements réels très contraints (pas d'apprentissage de
   conflits) ; envisager CP-SAT avant les salles et les groupes.
6. Windows / macOS.
