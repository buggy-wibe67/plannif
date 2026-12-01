# TODO

## À vérifier (non testé à ce jour)

- [ ] Compilation et exécution sous **Windows** et **macOS** (seul Linux a été testé).
- [ ] `npm run tauri build` en V2 (le paquet .deb n'a été produit qu'en V1 ; en V2 seule
      la compilation debug et le lancement de la fenêtre ont été vérifiés).
- [ ] Boîte de dialogue native d'export dans la fenêtre Tauri.
- [ ] Comportement du générateur sur des établissements réels (services très chargés,
      nombreuses indisponibilités) : seules les configurations du banc d'essai ont été
      mesurées.

## V2 — améliorations possibles

- [ ] Qualité des propositions en mode « avec professeurs » (pénalité de préférences ~5×
      celle du mode classes seules) : recherche locale après génération, préférences des
      professeurs (trous, nombre de demi-journées).
- [ ] Apprentissage de conflits / retour arrière non chronologique, ou solveur CP-SAT, si
      les grandes composantes très contraintes atteignent la limite de temps.
- [ ] Capacité « avec professeurs » par composante plutôt que globale (aujourd'hui une
      surcharge d'un professeur bloque toute la génération).
- [ ] Ajout d'un cours depuis la vue professeur (choix de la classe dans le formulaire).
- [ ] Copier les disponibilités d'un professeur à un autre ; saisie par demi-journée.
- [ ] Annuler / rétablir ; impression / export PDF par classe et par professeur.
- [ ] Tests automatisés de l'interface (Playwright).
- [ ] Nettoyage des tâches de génération terminées non acceptées.

## Versions suivantes (hors V2)

- [ ] Enseignements partagés entre plusieurs professeurs (co-intervention, alternance).
- [ ] Salles (capacité, spécialisées : sciences, EPS, technologie).
- [ ] Groupes, langues, options et cours communs à plusieurs classes (barrettes).
- [ ] Objectif de service bloquant / paramétrable (heures supplémentaires).
- [ ] Calendrier réel (dates, vacances) ; récréations.
- [ ] Version web (servir `dist/` + `AppService::dispatch`, ou `edt-core` en WebAssembly).
- [ ] Version mobile (Tauri 2 Android / iOS) en consultation.
