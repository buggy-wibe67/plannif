# TODO

## À vérifier (non testé à ce jour)

- [ ] Sur un poste Debian 13 avec écran : contenu de la fenêtre Tauri, export JSON par la
      **boîte de dialogue native** puis réimportation, `npm run tauri build` (paquet .deb).
      `cargo test`, `npm run test:e2e` et la compilation de `edt-college` ont été
      exécutés sur le poste ServeurIA (Debian 13), voir `HANDOFF.md`.
- [ ] Compilation avec Rust 1.93.1 (version du poste) : la V2.1 n'a été compilée qu'avec
      Rust 1.97 ; aucune API récente n'a été utilisée volontairement.
- [ ] Compilation et exécution sous **Windows** et **macOS**.
- [ ] Mesures de qualité sur le poste cible (`bench/README.md`) ; elles n'ont été faites
      que dans l'environnement cloud.
- [ ] Comportement sur des établissements réels (services très chargés, nombreuses
      indisponibilités) : seuls les jeux de `bench/` ont été mesurés.

## Fait : parcours simplifié

- [x] Assistant « Créer un collège » (nom + classes par niveau), récapitulatif, création
      en une opération (classes, professeurs, salles personnelles, répartition).
- [x] Répartition des services 18h–21h (solveur exact, explications, alertes).
- [x] Écran « Professeurs et répartition », ajustements, recalcul avec aperçu.
- [x] Nombre de classes modifiable avec aperçu ; navigation simplifiée.

## Parcours simplifié : suite

- [ ] Imports CSV / JSON simplifiés (liste de professeurs, de classes) — étape suivante.
- [ ] Professeurs à plusieurs matières (aujourd'hui : une matière par professeur créé ;
      les professeurs multi-matières existants sont conservés tels quels).
- [ ] Répartition tenant compte des disponibilités et de la faisabilité de l'emploi du
      temps (aujourd'hui : services seulement).
- [ ] Fenêtre Tauri : vérifier à l'écran le parcours complet (non vu sur le poste).

## Fait en V2.3

- [x] Populations élémentaires disjointes (sans noms), découpage / réunion, effectifs
      facultatifs cohérents.
- [x] Groupes d'une ou plusieurs classes, enseignements de groupe, répartition explicite
      classe entière / groupes, assistant de dédoublement.
- [x] Chevauchements, déjeuner, trous, charge et volumes par population ; cours commun
      compté une fois pour le professeur et la salle ; capacité selon le public réel.
- [x] Alignements (séances simultanées) : contradictions expliquées, ajout / déplacement
      / verrou / suppression atomiques.
- [x] Génération et amélioration avec populations, séances alignées et salles (retour
      arrière par cours) ; composantes et périmètre élargis aux classes liées.
- [x] Interface (écran Groupes, vue par groupe, filtre par population, cours parallèles),
      exports, migration SQLite 6, format JSON 6, démonstration, mesures.

## Groupes : suite

- [x] Salles autorisées d'un enseignement de groupe dans l'interface (V2.3.1).
- [x] Séance alignée placée depuis la grille, avec aperçu et salles (V2.3.1).
- [x] Contrôle préalable de capacité des salles sur le cycle (V2.3.1).
- [ ] Capacité des salles plus fine (par jour, demi-journée ou créneau ; pause
      déjeuner ; séances alignées simultanées au-delà de Hall par séance) — à n'ajouter
      que sous forme de conditions démontrées.
- [ ] Même contrôle de capacité pour les professeurs partagés entre groupes alignés
      (aujourd'hui : charge totale par professeur seulement).
- [ ] Réduire le surcoût des calculs par population (+10 à +30 % de temps sur les jeux
      sans groupes) : chemins rapides dans l'amélioration.
- [ ] Mesurer des établissements réels avec options multiples (langues, latin, options
      sportives) et découpages croisés.
- [ ] Co-intervention (plusieurs professeurs pour un cours) et plusieurs salles par
      cours.

## Fait en V2.2

- [x] Salles (modèle, écran, saisie en série, suppression sûre, désactivation).
- [x] Effectif des classes, capacité conditionnelle, besoins en salles.
- [x] Validation des salles, affectation manuelle, vue par salle.
- [x] Génération et amélioration avec salles intégrées à la recherche.
- [x] Exports CSV et HTML imprimable.

## Salles : suite

- [x] Choix de salle avec retour arrière (salles jumelles dédupliquées) : l'épuisement
      redevient une preuve.
- [x] Salle imposée sans position fixe (quatre combinaisons salle imposée / verrou).
- [x] Salle attitrée des professeurs (préférence pondérée).
- [ ] Ressources multiples par cours (regroupements et dédoublements : faits en V2.3).
- [ ] Mesurer la recherche exhaustive sur de grands cas réellement impossibles.
- [ ] Préférence « même salle pour une classe » dans le score.

## Fait en V2.1

- [x] Capacité des professeurs par composante ; génération partielle explicite.
- [x] Cycle de vie des générations (changement / fermeture de projet, résultats d'un
      autre projet ignorés).
- [x] Amélioration des préférences après une solution complète (poids configurables).
- [x] Comparaison planning actuel / proposition dans l'aperçu.
- [x] Annuler / rétablir.
- [x] Tests automatisés de l'interface (Playwright).
- [x] Nettoyage des générations terminées non acceptées.

## Améliorations possibles

- [ ] Préférences propres à chaque professeur (demi-journées libres, jour sans cours).
- [ ] Amélioration : changer l'occurrence (paire ↔ impaire) en tenant compte de
      l'équilibre des semaines ; découper une séance longue si utile.
- [ ] Apprentissage de conflits / retour arrière non chronologique, ou solveur CP-SAT, si
      les grandes composantes très contraintes atteignent la limite de temps.
- [ ] Génération partielle : proposer aussi une proposition maximale pour les classes
      exclues (aujourd'hui leur planning actuel est conservé tel quel).
- [ ] Ajout d'un cours depuis la vue professeur (choix de la classe dans le formulaire).
- [ ] Copier les disponibilités d'un professeur à un autre ; saisie par demi-journée.
- [ ] Impression / export PDF par classe et par professeur.
- [ ] Historique : regrouper les modifications successives d'un même champ.

## Versions suivantes (hors V2.1)

- [ ] Enseignements partagés entre plusieurs professeurs (co-intervention, alternance).
- [x] Salles (capacité, spécialisées : sciences, EPS, technologie) — V2.2.
- [x] Groupes, langues, options et cours communs à plusieurs classes (barrettes) — V2.3.
- [ ] Objectif de service bloquant / paramétrable (heures supplémentaires).
- [ ] Calendrier réel (dates, vacances) ; récréations.
- [ ] Version web (servir `dist/` + `AppService::dispatch`, ou `edt-core` en WebAssembly).
- [ ] Version mobile (Tauri 2 Android / iOS) en consultation.
