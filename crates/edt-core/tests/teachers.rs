//! Professeurs : affectations, services, contraintes.

use edt_core::defaults::{new_project, NewProjectInput};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::validate::validate;

pub fn h(hh: u32, mm: u32) -> u32 {
    hh * 60 + mm
}

/// 6A, 6B (6e) et 5A ; Mme Martin (français), M. Dupont (mathématiques).
pub fn setup() -> (Project, [u32; 3], u32, u32, u32, u32) {
    let mut p = new_project(
        "t".into(),
        &NewProjectInput { name: "Test".into(), school_year: "2026".into(), class_counts: [2, 1, 0, 0], wednesday_afternoon_off: false },
    );
    let fr = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap().id;
    let math = p.subjects.iter().find(|s| s.short_name == "MATH").unwrap().id;
    let mk = |name: &str, short: &str, sid: u32| Teacher {
        id: 0,
        name: name.into(),
        short_name: short.into(),
        subject_ids: vec![sid],
        service_target: Some(h(18, 0)),
        unavailable_even: vec![],
        unavailable_odd: vec![],
        home_room: None,
        level_wishes: Default::default(),
    };
    let martin = ops::upsert_teacher(&mut p, mk("Mme Martin", "MAR", fr)).unwrap();
    let dupont = ops::upsert_teacher(&mut p, mk("M. Dupont", "DUP", math)).unwrap();
    let c = [p.classes[0].id, p.classes[1].id, p.classes[2].id];
    ops::assign_many(&mut p, martin, fr, &[c[0], c[1]]).unwrap();
    ops::assign_many(&mut p, dupont, math, &[c[0], c[2]]).unwrap();
    (p, c, fr, math, martin, dupont)
}

pub fn draft(class_id: u32, subject_id: u32, day: u8, start: u32, duration: u32, weeks: WeekPattern) -> LessonDraft {
    LessonDraft { class_id, subject_id, day, start, duration, weeks, locked: false, room_id: None, room_fixed: false, group_id: None }
}

#[test]
fn services_calcules_sur_deux_semaines() {
    let (mut p, c, fr, _math, martin, dupont) = setup();
    let r = validate(&p);
    let mar = r.teachers.iter().find(|t| t.teacher_id == martin).unwrap();
    // Français 6e : 4h30 par semaine dans deux classes = 9h en moyenne, 18h sur le cycle.
    assert_eq!((mar.assigned_weekly, mar.assigned_cycle), (h(9, 0), h(18, 0)));
    assert_eq!(mar.target_gap, Some(-(h(9, 0) as i64)));
    let dup = r.teachers.iter().find(|t| t.teacher_id == dupont).unwrap();
    // Mathématiques : 4h30 (6e) + 3h30 (5e) = 8h.
    assert_eq!(dup.assigned_weekly, h(8, 0));
    // Heures placées, par semaine.
    ops::add_lesson(&mut p, &draft(c[0], fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    ops::add_lesson(&mut p, &draft(c[1], fr, 0, h(9, 0), 60, WeekPattern::Even)).unwrap();
    let r = validate(&p);
    let mar = r.teachers.iter().find(|t| t.teacher_id == martin).unwrap();
    assert_eq!((mar.placed_even, mar.placed_odd, mar.placed_cycle), (120, 60, 180));
    // Enseignements sans professeur : toutes les autres matières.
    assert!(r.unassigned.iter().any(|u| u.class_id == c[2] && u.subject_id == fr));
    assert!(!r.teachers_ready);
}

#[test]
fn affectation_incompatible_expliquee_et_corrigible() {
    let (mut p, c, fr, math, martin, _dupont) = setup();
    ops::set_assignment(&mut p, c[2], fr, Some(martin)).unwrap();
    ops::set_assignment(&mut p, c[1], math, Some(martin)).unwrap(); // Mme Martin n'enseigne pas les maths
    let r = validate(&p);
    let issue = r.issues.iter().find(|i| i.code == codes::AFFECTATION_INCOMPATIBLE).expect("signalée");
    assert!(issue.message.contains("Mme Martin") && issue.message.contains("Mathématiques"));
    // Correction : ajouter la matière au professeur.
    let mut t = p.teacher(martin).unwrap().clone();
    t.subject_ids.push(math);
    ops::upsert_teacher(&mut p, t).unwrap();
    assert!(!validate(&p).issues.iter().any(|i| i.code == codes::AFFECTATION_INCOMPATIBLE));
}

#[test]
fn affectation_d_un_cours_verrouille_conservee() {
    let (mut p, c, fr, _math, _martin, dupont) = setup();
    let mut d = draft(c[0], fr, 0, h(8, 0), 60, WeekPattern::Both);
    d.locked = true;
    ops::add_lesson(&mut p, &d).unwrap();
    let mut t = p.teacher(dupont).unwrap().clone();
    t.subject_ids.push(fr);
    ops::upsert_teacher(&mut p, t).unwrap();
    assert_eq!(ops::set_assignment(&mut p, c[0], fr, Some(dupont)).unwrap_err().code, codes::COURS_VERROUILLE);
}

#[test]
fn conflit_d_un_professeur_entre_deux_classes() {
    let (mut p, c, fr, _math, _martin, _dupont) = setup();
    ops::add_lesson(&mut p, &draft(c[0], fr, 0, h(9, 0), 60, WeekPattern::Both)).unwrap();
    // Même professeur (Mme Martin), autre classe, même horaire : refusé.
    let err = ops::add_lesson(&mut p, &draft(c[1], fr, 0, h(9, 0), 60, WeekPattern::Both)).unwrap_err();
    assert_eq!(err.code, codes::PROF_CHEVAUCHEMENT);
    assert!(err.message.contains("Mme Martin") && err.message.contains("6A") && err.message.contains("6B"), "{}", err.message);
    // Toutes les semaines contre semaine paire seulement : conflit en semaine paire.
    let err = ops::add_lesson(&mut p, &draft(c[1], fr, 0, h(9, 30), 60, WeekPattern::Even)).unwrap_err();
    assert_eq!(err.code, codes::PROF_CHEVAUCHEMENT);
    assert!(err.message.contains("semaine paire"));
    // Le validateur détecte aussi un conflit introduit dans les données.
    let mut q = p.clone();
    q.lessons.push(Lesson {
        id: 900,
        class_id: c[1],
        subject_id: fr,
        day: 0,
        start: h(9, 0),
        duration: 60,
        weeks: WeekPattern::Odd,
        locked: false,
        room_id: None,
        room_fixed: false,
        group_id: None,
        align_id: None,
    });
    assert!(validate(&q).issues.iter().any(|i| i.code == codes::PROF_CHEVAUCHEMENT && i.teacher_ids.len() == 1));
}

#[test]
fn cours_pair_et_impair_au_meme_horaire_compatibles() {
    let (mut p, c, fr, _math, _martin, _dupont) = setup();
    ops::add_lesson(&mut p, &draft(c[0], fr, 1, h(10, 0), 60, WeekPattern::Even)).unwrap();
    ops::add_lesson(&mut p, &draft(c[1], fr, 1, h(10, 0), 60, WeekPattern::Odd)).unwrap();
    assert_eq!(validate(&p).error_count, 0);
}

#[test]
fn indisponibilite_d_un_professeur() {
    let (mut p, c, fr, math, martin, dupont) = setup();
    let mut t = p.teacher(martin).unwrap().clone();
    t.unavailable_even = vec![SlotPos { day: 2, start: h(8, 30) }];
    t.unavailable_odd = vec![SlotPos { day: 2, start: h(8, 30) }, SlotPos { day: 4, start: h(14, 0) }];
    ops::upsert_teacher(&mut p, t).unwrap();
    let err = ops::add_lesson(&mut p, &draft(c[0], fr, 2, h(8, 0), 60, WeekPattern::Both)).unwrap_err();
    assert_eq!(err.code, codes::PROF_INDISPONIBLE);
    assert!(err.message.contains("08h30"), "{}", err.message);
    // Exception en semaine impaire seulement : un cours pair est accepté, un cours impair refusé.
    ops::add_lesson(&mut p, &draft(c[0], fr, 4, h(14, 0), 60, WeekPattern::Even)).unwrap();
    let err = ops::add_lesson(&mut p, &draft(c[1], fr, 4, h(14, 0), 60, WeekPattern::Odd)).unwrap_err();
    assert_eq!(err.code, codes::PROF_INDISPONIBLE);
    assert!(err.message.contains("semaine impaire"));
    // Un autre professeur n'est pas concerné.
    ops::add_lesson(&mut p, &draft(c[0], math, 2, h(8, 0), 60, WeekPattern::Both)).unwrap();
    // Une modification de disponibilité est acceptée et revalidée : le cours devient en conflit.
    let mut t = p.teacher(dupont).unwrap().clone();
    t.unavailable_even.push(SlotPos { day: 2, start: h(8, 0) });
    ops::upsert_teacher(&mut p, t).unwrap();
    assert!(validate(&p).issues.iter().any(|i| i.code == codes::PROF_INDISPONIBLE && i.teacher_ids == vec![dupont]));
}

#[test]
fn changement_d_affectation_revalide() {
    let (mut p, c, fr, _math, martin, dupont) = setup();
    ops::add_lesson(&mut p, &draft(c[0], fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap();
    ops::add_lesson(&mut p, &draft(c[2], fr, 0, h(8, 0), 60, WeekPattern::Both)).unwrap(); // 5A : FRA sans professeur
    assert_eq!(validate(&p).error_count, 0);
    // 5A FRA affecté à Mme Martin : conflit avec 6A détecté par la validation.
    ops::set_assignment(&mut p, c[2], fr, Some(martin)).unwrap();
    assert!(validate(&p).issues.iter().any(|i| i.code == codes::PROF_CHEVAUCHEMENT));
    let _ = dupont;
}

#[test]
fn pause_des_professeurs_desactivee_par_defaut() {
    let (mut p, c, fr, _math, martin, _dupont) = setup();
    assert!(!p.settings.teacher_lunch.enabled);
    // Mme Martin : 6A 10h00–11h00 puis 6B 12h30–13h30 : 1h30 libre pour elle ; pause des
    // élèves respectée dans chaque classe. La pause des élèves ne s'applique pas au professeur.
    ops::add_lesson(&mut p, &draft(c[0], fr, 3, h(10, 0), 60, WeekPattern::Both)).unwrap();
    ops::add_lesson(&mut p, &draft(c[1], fr, 3, h(12, 30), 60, WeekPattern::Both)).unwrap();
    assert_eq!(validate(&p).error_count, 0);
    let mut s = p.settings.clone();
    s.teacher_lunch.enabled = true;
    s.teacher_lunch.min_duration = 120;
    ops::set_settings(&mut p, s).unwrap();
    assert!(validate(&p).issues.iter().any(|i| i.code == codes::PROF_PAUSE_DEJEUNER && i.teacher_ids == vec![martin]));
}
