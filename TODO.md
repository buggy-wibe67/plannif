# TODO

## À vérifier (non testé à ce jour)

- [ ] Sur le poste de développement (Debian 13) : `cargo test`, `npm run test:e2e`,
      lancement de la fenêtre Tauri, export JSON par la **boîte de dialogue native** puis
      réimportation, redémarrage et réouverture, `npm run tauri build` (paquet .deb).
      Tout cela a été vérifié dans l'environnement cloud de développement (Ubuntu 24.04,
      voir `HANDOFF.md`), pas encore sur le poste.
- [ ] Compilation avec Rust 1.93.1 (version du poste) : la V2.1 n'a été compilée qu'avec
      Rust 1.97 ; aucune API récente n'a été utilisée volontairement.
- [ ] Compilation et exécution sous **Windows** et **macOS**.
- [ ] Mesures de qualité sur le poste cible (`bench/README.md`) ; elles n'ont été faites
      que dans l'environnement cloud.
- [ ] Comportement sur des établissements réels (services très chargés, nombreuses
      indisponibilités) : seuls les jeux de `bench/` ont été mesurés.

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
- [ ] Ressources multiples par cours, regroupements, dédoublements.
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
- [ ] Salles (capacité, spécialisées : sciences, EPS, technologie).
- [ ] Groupes, langues, options et cours communs à plusieurs classes (barrettes).
- [ ] Objectif de service bloquant / paramétrable (heures supplémentaires).
- [ ] Calendrier réel (dates, vacances) ; récréations.
- [ ] Version web (servir `dist/` + `AppService::dispatch`, ou `edt-core` en WebAssembly).
- [ ] Version mobile (Tauri 2 Android / iOS) en consultation.
