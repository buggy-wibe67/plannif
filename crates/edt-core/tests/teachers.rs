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
    };
    let martin = ops::upsert_teacher(&mut p, mk("Mme Martin", "MAR", fr)).unwrap();
    let dupont = ops::upsert_teacher(&mut p, mk("M. Dupont", "DUP", math)).unwrap();
    let c = [p.classes[0].id, p.classes[1].id, p.classes[2].id];
    ops::assign_many(&mut p, martin, fr, &[c[0], c[1]]).unwrap();
    ops::assign_many(&mut p, dupont, math, &[c[0], c[2]]).unwrap();
    (p, c, fr, math, martin, dupont)
}

pub fn draft(class_id: u32, subject_id: u32, day: u8, start: u32, duration: u32, weeks: WeekPattern) -> LessonDraft {
    LessonDraft { class_id, subject_id, day, start, duration, weeks, locked: false }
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
