# TODO

## À vérifier (non testé à ce jour)

- [ ] Compilation et exécution sous **Windows** et **macOS** (seul Linux a été testé).
- [ ] `npm run tauri build` (paquets .deb / .AppImage / .msi / .dmg) : seule la compilation
      de l'exécutable a été vérifiée sous Linux.
- [ ] Interaction réelle dans la fenêtre Tauri (glisser-déposer dans WebKitGTK, boîte de
      dialogue d'export) : l'interface a été testée dans un navigateur via `edt-devserver`.

## V1 — améliorations possibles

- [ ] Annuler / rétablir (historique des modifications).
- [ ] Impression / export PDF des emplois du temps.
- [ ] Vue d'ensemble de toutes les classes (tableau de bord par jour).
- [ ] Copier l'emploi du temps d'une classe vers une autre classe du même niveau.
- [ ] Recherche locale après génération (déplacements améliorant les préférences).
- [ ] Préférences paramétrables (poids, activation) dans l'écran Paramètres.
- [ ] Pas de grille de 15 ou 60 minutes dans l'interface (le moteur l'accepte).
- [ ] Sauvegarde automatique optionnelle et copie de sécurité de la base.
- [ ] Tests de bout en bout de l'interface (Playwright) et tests unitaires TypeScript.
- [ ] Mode sombre.

## Versions suivantes (hors V1)

- [ ] Professeurs : services, disponibilités, contraintes d'emploi du temps.
- [ ] Salles (capacité, spécialisées : sciences, EPS, technologie).
- [ ] Groupes, langues, options et cours partagés entre classes (barrettes).
- [ ] Le générateur devra alors traiter les classes conjointement (ressources partagées) :
      étendre `generator.rs` (variables communes) ou intégrer un solveur CP-SAT.
- [ ] Calendrier réel (dates, vacances, semaines A/B datées).
- [ ] Récréations et contraintes d'intercours.
- [ ] Version web (servir `dist/` + `AppService::dispatch`, ou `edt-core` en WebAssembly).
- [ ] Version mobile (Tauri 2 Android / iOS) en consultation.
