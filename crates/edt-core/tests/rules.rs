//! Tests des règles métier : volumes, chevauchements, horaires, déjeuner, durées, verrous.

use edt_core::defaults::{close_afternoon, new_project, NewProjectInput};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::validate::{validate, LunchBlock, PlanningStatus};

fn h(hh: u32, mm: u32) -> u32 {
    hh * 60 + mm
}

/// Projet avec une seule classe de 5e (id de classe renvoyé).
fn project_5e() -> (Project, u32) {
    let p = new_project(
        "t".into(),
        &NewProjectInput {
            name: "Test".into(),
            school_year: "2026-2027".into(),
            class_counts: [0, 1, 0, 0],
            wednesday_afternoon_off: false,
        },
    );
    let cid = p.classes[0].id;
    (p, cid)
}

fn subject_id(p: &Project, short: &str) -> u32 {
    p.subjects.iter().find(|s| s.short_name == short).unwrap().id
}

fn draft(class_id: u32, subject_id: u32, day: u8, start: u32, duration: u32, weeks: WeekPattern) -> LessonDraft {
    LessonDraft { class_id, subject_id, day, start, duration, weeks, locked: false, room_id: None, room_fixed: false, group_id: None }
}

fn codes_of(p: &Project) -> Vec<String> {
    validate(p).issues.iter().filter(|i| i.severity == edt_core::Severity::Error).map(|i| i.code.clone()).collect()
}

#[test]
fn volumes_sur_deux_semaines() {
    let (mut p, c) = project_5e();
    let svt = subject_id(&p, "SVT"); // 1h30 par semaine = 3h sur le cycle
    ops::add_lesson(&mut p, &draft(c, svt, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    let r = validate(&p);
    let v = r.class(c).unwrap().subjects.iter().find(|s| s.subject_id == svt).unwrap().clone();
    assert_eq!((v.weekly_expected, v.cycle_expected), (90, 180));
    assert_eq!((v.even, v.odd, v.cycle_placed, v.average, v.remaining), (60, 60, 120, 60, 60));
    // 1h chaque semaine + 1h supplémentaire en semaine paire seulement = moyenne de 1h30.
    ops::add_lesson(&mut p, &draft(c, svt, 1, h(8, 0), 60, WeekPattern::Even)).unwrap();
    let r = validate(&p);
    let v = r.class(c).unwrap().subjects.iter().find(|s| s.subject_id == svt).unwrap().clone();
    assert_eq!((v.even, v.odd, v.cycle_placed, v.average, v.remaining), (120, 60, 180, 90, 0));
    assert!(!r.issues.iter().any(|i| i.code == codes::VOLUME_INCOMPLET && i.subject_ids.contains(&svt)));
    // Une heure de plus dépasse le volume : refusée.
    let err = ops::add_lesson(&mut p, &draft(c, svt, 2, h(8, 0), 60, WeekPattern::Odd)).unwrap_err();
    assert_eq!(err.code, codes::VOLUME_DEPASSE);
}

#[test]
fn volumes_exemples_du_cycle() {
    let (p, c) = project_5e();
    let class = p.class(c).unwrap();
    let fr = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap();
    let lv2 = p.subjects.iter().find(|s| s.short_name == "LV2").unwrap();
    assert_eq!(p.cycle_expected(class, fr), 9 * 60); // 4h30 -> 9h
    assert_eq!(p.cycle_expected(class, lv2), 5 * 60); // 2h30 -> 5h
}

#[test]
fn chevauchements_selon_les_occurrences() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let math = subject_id(&p, "MATH");
    ops::add_lesson(&mut p, &draft(c, fr, 0, h(9, 0), 60, WeekPattern::Even)).unwrap();
    // Même créneau en semaine impaire : pas de conflit.
    ops::add_lesson(&mut p, &draft(c, math, 0, h(9, 0), 60, WeekPattern::Odd)).unwrap();
    assert!(codes_of(&p).is_empty());
    // Toutes les semaines sur ce créneau : conflit avec les deux.
    let err = ops::add_lesson(&mut p, &draft(c, math, 0, h(9, 0), 60, WeekPattern::Both)).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
    // Chevauchement partiel en semaine paire uniquement.
    let err = ops::add_lesson(&mut p, &draft(c, math, 0, h(8, 30), 60, WeekPattern::Even)).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
    assert!(err.message.contains("semaine paire"), "{}", err.message);
    // Le validateur détecte aussi un chevauchement introduit directement dans les données.
    let mut q = p.clone();
    q.lessons.push(Lesson {
        id: 999,
        class_id: c,
        subject_id: math,
        day: 0,
        start: h(9, 0),
        duration: 60,
        weeks: WeekPattern::Both,
        locked: false,
        room_id: None,
        room_fixed: false,
        group_id: None,
        align_id: None,
    });
    assert!(codes_of(&q).contains(&codes::CHEVAUCHEMENT.to_string()));
}

#[test]
fn limites_8h_et_17h() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let eps = subject_id(&p, "EPS");
    ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    // Un cours peut se terminer exactement à 17h00 (EPS 15h00–17h00).
    ops::add_lesson(&mut p, &draft(c, eps, 0, h(15, 0), 120, WeekPattern::Both)).unwrap();
    assert!(ops::add_lesson(&mut p, &draft(c, fr, 1, h(7, 30), 60, WeekPattern::Both)).unwrap_err().code == codes::HORS_HORAIRES);
    assert!(ops::add_lesson(&mut p, &draft(c, fr, 1, h(16, 30), 60, WeekPattern::Both)).unwrap_err().code == codes::HORS_HORAIRES);
    assert!(ops::add_lesson(&mut p, &draft(c, fr, 1, h(16, 15), 60, WeekPattern::Both)).unwrap_err().code == codes::HORS_GRILLE);
    // Samedi désactivé par défaut.
    assert!(ops::add_lesson(&mut p, &draft(c, fr, 5, h(9, 0), 60, WeekPattern::Both)).unwrap_err().code == codes::JOUR_FERME);
}

#[test]
fn creneau_ferme_mercredi_apres_midi() {
    let (mut p, c) = project_5e();
    close_afternoon(&mut p.settings, 2, h(12, 0));
    let fr = subject_id(&p, "FRA");
    ops::add_lesson(&mut p, &draft(c, fr, 2, h(11, 0), 60, WeekPattern::Both)).unwrap();
    assert_eq!(ops::add_lesson(&mut p, &draft(c, fr, 2, h(13, 0), 60, WeekPattern::Both)).unwrap_err().code, codes::CRENEAU_FERME);
}

/// Projet 5e avec des cours posés directement (sans passer par l'éditeur).
fn with_lessons(spec: &[(u8, u32, u32, WeekPattern)]) -> (Project, u32) {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    for (i, &(day, start, duration, weeks)) in spec.iter().enumerate() {
        p.lessons.push(Lesson {
            id: 1000 + i as u32,
            class_id: c,
            subject_id: fr,
            day,
            start,
            duration,
            weeks,
            locked: false,
            room_id: None,
            room_fixed: false,
            group_id: None,
            align_id: None,
        });
    }
    (p, c)
}

fn lunch_errors(p: &Project) -> usize {
    validate(p).issues.iter().filter(|i| i.code == codes::PAUSE_DEJEUNER).count()
}

fn shown_lunches(p: &Project, c: u32, day: u8) -> Vec<(Week, u32, u32)> {
    validate(p).lunches.iter().filter(|l| l.class_id == c && l.day == day).map(|l| (l.week, l.start, l.end)).collect()
}

#[test]
fn fenetre_dejeuner_par_defaut() {
    let (p, _) = project_5e();
    assert_eq!((p.settings.lunch.min_duration, p.settings.lunch.window_start, p.settings.lunch.window_end), (90, h(11, 0), h(13, 30)));
}

#[test]
fn seance_de_10h_a_11h30_puis_pause() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let math = subject_id(&p, "MATH");
    ops::add_lesson(&mut p, &draft(c, fr, 0, h(10, 0), 90, WeekPattern::Both)).unwrap();
    ops::add_lesson(&mut p, &draft(c, math, 0, h(13, 0), 60, WeekPattern::Both)).unwrap();
    let r = validate(&p);
    assert_eq!(r.error_count, 0, "{:?}", r.issues);
    // La pause 11h30–13h00 apparaît dans l'emploi du temps, pour les deux semaines.
    let lunches: Vec<&LunchBlock> = r.lunches.iter().filter(|l| l.class_id == c && l.day == 0).collect();
    assert_eq!(lunches.len(), 2);
    assert!(lunches.iter().all(|l| l.start == h(11, 30) && l.end == h(13, 0)));
}

#[test]
fn seance_de_90_minutes_refusee_a_un_autre_horaire() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let err = ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 90, WeekPattern::Both)).unwrap_err();
    assert_eq!(err.code, codes::FIN_DE_SEANCE_NON_AUTORISEE);
    assert!(err.message.contains("11h30"));
    let err = ops::add_lesson(&mut p, &draft(c, fr, 0, h(14, 0), 90, WeekPattern::Both)).unwrap_err();
    assert_eq!(err.code, codes::FIN_DE_SEANCE_NON_AUTORISEE);
    // 30 minutes désactivées par défaut ; 120 minutes réservées à l'EPS.
    assert_eq!(ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 30, WeekPattern::Both)).unwrap_err().code, codes::DUREE_NON_AUTORISEE);
    assert_eq!(ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 120, WeekPattern::Both)).unwrap_err().code, codes::DUREE_NON_AUTORISEE);
}

#[test]
fn trois_pauses_minimales_autorisees() {
    use WeekPattern::Both;
    // 11h00–12h30
    let (p, c) = with_lessons(&[(0, h(10, 0), 60, Both), (0, h(12, 30), 60, Both)]);
    assert_eq!(lunch_errors(&p), 0);
    assert_eq!(shown_lunches(&p, c, 0), vec![(Week::Even, h(11, 0), h(12, 30)), (Week::Odd, h(11, 0), h(12, 30))]);
    // 11h30–13h00
    let (p, c) = with_lessons(&[(0, h(10, 30), 60, Both), (0, h(13, 0), 60, Both)]);
    assert_eq!(lunch_errors(&p), 0);
    assert_eq!(shown_lunches(&p, c, 0)[0], (Week::Even, h(11, 30), h(13, 0)));
    // 12h00–13h30 : reprise exactement à 13h30.
    let (p, c) = with_lessons(&[(0, h(11, 0), 60, Both), (0, h(13, 30), 60, Both)]);
    assert_eq!(lunch_errors(&p), 0);
    assert_eq!(shown_lunches(&p, c, 0)[0], (Week::Even, h(12, 0), h(13, 30)));
    // Pause plus longue dans la fenêtre : 11h00–13h30.
    let (p, c) = with_lessons(&[(0, h(10, 0), 60, Both), (0, h(13, 30), 60, Both)]);
    assert_eq!(lunch_errors(&p), 0);
    assert_eq!(shown_lunches(&p, c, 0)[0], (Week::Even, h(11, 0), h(13, 30)));
}

#[test]
fn pause_trop_courte_ou_hors_fenetre() {
    use WeekPattern::Both;
    // 11h30–12h30 : 1h seulement.
    let (p, _) = with_lessons(&[(0, h(10, 30), 60, Both), (0, h(12, 30), 60, Both)]);
    assert_eq!(lunch_errors(&p), 1);
    // Plage libre 13h30–15h00, mais hors fenêtre : dans 11h00–13h30, seule 12h00–12h30 est libre.
    let (p, _) = with_lessons(&[(0, h(11, 0), 60, Both), (0, h(12, 30), 60, Both), (0, h(15, 0), 60, Both)]);
    assert_eq!(lunch_errors(&p), 1);
    // Journée 08h00–12h30 : il ne reste que 12h30–13h30 (1h) dans la fenêtre.
    let (p, _) = with_lessons(&[
        (0, h(8, 0), 60, Both),
        (0, h(9, 0), 60, Both),
        (0, h(10, 0), 60, Both),
        (0, h(11, 0), 60, Both),
        (0, h(11, 30), 60, Both),
    ]);
    assert!(lunch_errors(&p) >= 1);
}

#[test]
fn journee_du_matin_seulement() {
    use WeekPattern::Both;
    // 08h00–12h00 sans cours l'après-midi : pause 12h00–13h30 après le dernier cours, non affichée.
    let (p, c) = with_lessons(&[(0, h(8, 0), 60, Both), (0, h(9, 0), 60, Both), (0, h(10, 0), 60, Both), (0, h(11, 0), 60, Both)]);
    assert_eq!(lunch_errors(&p), 0);
    assert!(shown_lunches(&p, c, 0).is_empty());
}

#[test]
fn journee_de_l_apres_midi_seulement() {
    use WeekPattern::Both;
    // 13h30–17h00 sans cours le matin : pause 11h00–13h30 avant le premier cours, non affichée.
    let (p, c) = with_lessons(&[(0, h(13, 30), 60, Both), (0, h(14, 30), 60, Both), (0, h(15, 30), 60, Both), (0, h(16, 30), 30, Both)]);
    assert_eq!(lunch_errors(&p), 0);
    assert!(shown_lunches(&p, c, 0).is_empty());
    // Une journée commençant à 13h00 ne laisse que 11h00–13h00 : toujours valide (2h).
    let (p, _) = with_lessons(&[(0, h(13, 0), 60, Both)]);
    assert_eq!(lunch_errors(&p), 0);
}

#[test]
fn le_meme_controle_pour_l_editeur() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let math = subject_id(&p, "MATH");
    ops::add_lesson(&mut p, &draft(c, fr, 1, h(10, 30), 60, WeekPattern::Both)).unwrap();
    let err = ops::add_lesson(&mut p, &draft(c, math, 1, h(12, 30), 60, WeekPattern::Both)).unwrap_err();
    assert_eq!(err.code, codes::PAUSE_DEJEUNER);
    assert!(err.message.contains("13h30"), "{}", err.message);
    ops::add_lesson(&mut p, &draft(c, math, 1, h(13, 0), 60, WeekPattern::Both)).unwrap();
}

#[test]
fn pause_differente_selon_la_semaine() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let math = subject_id(&p, "MATH");
    let hg = subject_id(&p, "HG");
    ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    ops::add_lesson(&mut p, &draft(c, math, 0, h(14, 0), 60, WeekPattern::Both)).unwrap();
    // Semaine paire : 10h30–11h30 puis 12h30–13h30 laisseraient seulement 11h30–12h30 : refus.
    ops::add_lesson(&mut p, &draft(c, fr, 0, h(10, 30), 60, WeekPattern::Even)).unwrap();
    let err = ops::add_lesson(&mut p, &draft(c, hg, 0, h(12, 30), 60, WeekPattern::Even)).unwrap_err();
    assert_eq!(err.code, codes::PAUSE_DEJEUNER);
    assert!(err.message.contains("semaine paire"), "{}", err.message);
    // Semaine impaire : cours 12h30–13h30 -> pause 11h00–12h30.
    ops::add_lesson(&mut p, &draft(c, hg, 0, h(12, 30), 60, WeekPattern::Odd)).unwrap();
    let r = validate(&p);
    assert_eq!(r.error_count, 0, "{:?}", r.issues);
    let get = |w: Week| r.lunches.iter().find(|l| l.class_id == c && l.day == 0 && l.week == w).map(|l| (l.start, l.end));
    assert_eq!(get(Week::Even), Some((h(11, 30), h(13, 30))));
    assert_eq!(get(Week::Odd), Some((h(11, 0), h(12, 30))));
}

#[test]
fn cours_verrouilles() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let mut d = draft(c, fr, 0, h(8, 0), 60, WeekPattern::Both);
    d.locked = true;
    let id = ops::add_lesson(&mut p, &d).unwrap();
    assert_eq!(ops::move_lesson(&mut p, id, 1, h(9, 0), None).unwrap_err().code, codes::COURS_VERROUILLE);
    assert_eq!(ops::delete_lesson(&mut p, id).unwrap_err().code, codes::COURS_VERROUILLE);
    // Le cours n'a pas bougé.
    assert_eq!(p.lesson(id).unwrap().day, 0);
    ops::set_locked(&mut p, id, false).unwrap();
    ops::move_lesson(&mut p, id, 1, h(9, 0), None).unwrap();
    assert_eq!((p.lesson(id).unwrap().day, p.lesson(id).unwrap().start), (1, h(9, 0)));
}

#[test]
fn deplacement_invalide_conserve_la_position() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    let math = subject_id(&p, "MATH");
    let a = ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    ops::add_lesson(&mut p, &draft(c, math, 0, h(9, 0), 60, WeekPattern::Both)).unwrap();
    let before = p.clone();
    let err = ops::move_lesson(&mut p, a, 0, h(9, 0), None).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
    assert!(err.message.starts_with("Modification refusée"));
    assert_eq!(p, before);
}

#[test]
fn statut_incomplet_puis_complet() {
    let (p, c) = project_5e();
    let r = validate(&p);
    assert_eq!(r.status, PlanningStatus::Incomplete);
    assert_eq!(r.class(c).unwrap().total_remaining, 52 * 60);
}

#[test]
fn suppression_de_classe_avec_confirmation() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    ops::add_lesson(&mut p, &draft(c, fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    assert_eq!(ops::delete_class(&mut p, c, false).unwrap_err().code, codes::CONFIRMATION_REQUISE);
    assert_eq!(p.classes.len(), 1);
    assert_eq!(ops::delete_class(&mut p, c, true).unwrap(), 1);
    assert!(p.classes.is_empty() && p.lessons.is_empty());
}

#[test]
fn surcharge_par_classe_et_ajout_de_matiere() {
    let (mut p, c) = project_5e();
    let fr = subject_id(&p, "FRA");
    ops::set_class_override(&mut p, c, fr, Some(5 * 60)).unwrap();
    let r = validate(&p);
    assert_eq!(r.class(c).unwrap().subjects.iter().find(|s| s.subject_id == fr).unwrap().cycle_expected, 600);
    let mut ap = p.subjects[0].clone();
    ap.id = 0;
    ap.name = "Accompagnement personnalisé".into();
    ap.short_name = "AP".into();
    ap.volumes.clear();
    ap.volumes.insert(Level::Cinquieme, 30);
    let id = ops::upsert_subject(&mut p, ap).unwrap();
    let r = validate(&p);
    assert_eq!(r.class(c).unwrap().subjects.iter().find(|s| s.subject_id == id).unwrap().cycle_expected, 60);
}
