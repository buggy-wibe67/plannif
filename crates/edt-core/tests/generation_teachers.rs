//! Génération coordonnée avec professeurs.

use edt_core::defaults::{demo_project, demo_staffing, new_project, NewProjectInput};
use edt_core::generator::{generate, ClassStatus, GenerationControl, GenerationMode, GenerationRequest, GenerationResult, Outcome};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::validate::{check_locked_preserved, validate, PlanningStatus};

fn h(hh: u32, mm: u32) -> u32 {
    hh * 60 + mm
}

fn run(p: &Project, mode: GenerationMode, ms: u64, class_ids: Option<Vec<u32>>) -> GenerationResult {
    generate(p, &GenerationRequest { class_ids, time_limit_ms: ms, mode, ..Default::default() }, &GenerationControl::default())
}

fn apply(p: &Project, r: &GenerationResult) -> Project {
    let prop = r.proposal.as_ref().expect("proposition attendue");
    let mut q = p.clone();
    q.lessons = prop.lessons.clone();
    q.next_id = prop.next_id;
    q
}

fn teacher_errors(p: &Project) -> usize {
    validate(p).issues.iter().filter(|i| i.code.starts_with("PROF_")).count()
}

#[test]
fn generation_coordonnee_soluble() {
    let p = demo_project("d".into());
    assert!(validate(&p).teachers_ready);
    let r = run(&p, GenerationMode::WithTeachers, 30_000, None);
    assert_eq!(r.outcome, Outcome::Complete, "{}: {}", r.title, r.message);
    assert!(r.teachers_complete);
    assert!(r.title.contains("avec professeurs"));
    // Les quatre classes partagent des professeurs : une seule composante.
    assert!(r.classes.iter().all(|c| c.component_size == 4));
    let q = apply(&p, &r);
    let rep = validate(&q);
    assert_eq!(rep.status, PlanningStatus::Complete, "{:?}", rep.errors().collect::<Vec<_>>());
    assert_eq!(teacher_errors(&q), 0);
    // Les services placés égalent les services affectés.
    for t in &rep.teachers {
        assert_eq!(t.placed_cycle, t.assigned_cycle);
    }
}

#[test]
fn le_mode_classes_seules_ignore_les_professeurs() {
    let p = demo_project("d".into());
    let r = run(&p, GenerationMode::ClassesOnly, 30_000, None);
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    assert!(!r.teachers_complete);
    assert!(r.title.contains("classes seules"));
    // Indépendantes, les classes reproduisent la même grille : conflits de professeurs.
    let q = apply(&p, &r);
    assert!(teacher_errors(&q) > 0);
    assert!(r.message.contains("conflit"));
}

#[test]
fn affectations_manquantes_signalees() {
    let mut p = demo_project("d".into());
    let c = p.classes[0].id;
    p.classes[0].assignments.clear();
    let r = run(&p, GenerationMode::WithTeachers, 30_000, None);
    assert!(r.precheck.iter().any(|i| i.code == codes::AFFECTATION_MANQUANTE && i.class_ids == vec![c]));
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    assert!(!r.teachers_complete);
    assert!(r.title.contains("affectations incomplètes"));
}

#[test]
fn charge_du_professeur_superieure_a_ses_disponibilites() {
    let mut p = demo_project("d".into());
    // Le professeur de français n'est disponible que le mardi.
    let t = p.teachers.iter_mut().find(|t| t.short_name == "MAR").unwrap();
    let mut slots = vec![];
    for day in [0u8, 2, 3, 4] {
        for start in (h(8, 0)..h(17, 0)).step_by(30) {
            slots.push(SlotPos { day, start });
        }
    }
    t.unavailable_even = slots.clone();
    t.unavailable_odd = slots;
    let r = run(&p, GenerationMode::WithTeachers, 10_000, None);
    assert_eq!(r.outcome, Outcome::Infeasible);
    assert!(r.precheck.iter().any(|i| i.code == codes::CAPACITE_PROFESSEUR), "{:?}", r.precheck);
    assert!(r.proposal.is_none());
}

#[test]
fn impossibilite_demontree_par_la_recherche_coordonnee() {
    // Trois classes, un même professeur, une matière en séances de 90 min finissant à 11h30
    // uniquement ; deux jours ouverts = 4 créneaux sur le cycle pour 6 séances nécessaires.
    let mut p = new_project(
        "x".into(),
        &NewProjectInput { name: "X".into(), school_year: "2026".into(), class_counts: [0, 3, 0, 0], wednesday_afternoon_off: false },
    );
    for d in p.settings.days.iter_mut() {
        d.enabled = d.day < 2;
    }
    for s in p.subjects.iter_mut() {
        s.volumes.clear();
    }
    let sid = p.subjects[0].id;
    p.subjects[0].durations = vec![DurationRule { minutes: 90, enabled: true, allowed_ends: vec![h(11, 30)] }];
    p.subjects[0].volumes.insert(Level::Cinquieme, 90);
    let tid = p.alloc_id();
    p.teachers.push(Teacher {
        id: tid,
        name: "Mme Seule".into(),
        short_name: "SEU".into(),
        subject_ids: vec![sid],
        service_target: None,
        unavailable_even: vec![],
        unavailable_odd: vec![],
        home_room: None,
        level_wishes: Default::default(),
    });
    for c in p.classes.iter_mut() {
        c.assignments.insert(sid, tid);
    }
    // Sans professeurs, c'est soluble (classes indépendantes).
    assert_eq!(run(&p, GenerationMode::ClassesOnly, 10_000, None).outcome, Outcome::Complete);
    let r = run(&p, GenerationMode::WithTeachers, 10_000, None);
    assert!(r.precheck.iter().all(|i| i.severity != edt_core::Severity::Error), "{:?}", r.precheck);
    assert_eq!(r.outcome, Outcome::Partial, "{}", r.message);
    assert!(r.classes.iter().all(|c| c.status == ClassStatus::Infeasible));
    assert!(r.classes[0].explanation.contains("Impossibilité démontrée"));
    let rep = r.report.unwrap();
    assert_eq!(rep.error_count, 0);
}

#[test]
fn delai_depasse_sans_faux_diagnostic() {
    let mut p = new_project(
        "big".into(),
        &NewProjectInput { name: "G".into(), school_year: "2026".into(), class_counts: [8, 8, 8, 8], wednesday_afternoon_off: true },
    );
    demo_staffing(&mut p, 18 * 60);
    let r = run(&p, GenerationMode::WithTeachers, 1, None);
    assert_eq!(r.outcome, Outcome::TimeLimit, "{}", r.message);
    assert!(r.message.contains("pas une preuve d'impossibilité"));
    assert!(r.classes.iter().all(|c| c.status != ClassStatus::Infeasible));
    if let Some(rep) = &r.report {
        assert_eq!(rep.error_count, 0);
    }
}

#[test]
fn cours_verrouilles_incompatibles_entre_classes() {
    let mut p = demo_project("d".into());
    let fr = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap().id;
    let (c0, c1) = (p.classes[0].id, p.classes[1].id);
    assert_eq!(p.classes[0].assignments[&fr], p.classes[1].assignments[&fr]);
    for (i, c) in [c0, c1].into_iter().enumerate() {
        p.lessons.push(Lesson {
            id: 900 + i as u32,
            class_id: c,
            subject_id: fr,
            day: 1,
            start: h(8, 0),
            duration: 60,
            weeks: WeekPattern::Both,
            locked: true,
            room_id: None,
            room_fixed: false,
            group_id: None,
            align_id: None,
        });
    }
    p.normalize_next_id();
    let r = run(&p, GenerationMode::WithTeachers, 10_000, None);
    assert_eq!(r.outcome, Outcome::Infeasible);
    assert!(
        r.precheck.iter().any(|i| i.code == codes::VERROU_INVALIDE && i.message.contains("deux cours en même temps")),
        "{:?}",
        r.precheck
    );
    // En mode classes seules, ce conflit de professeur ne bloque pas.
    assert_ne!(run(&p, GenerationMode::ClassesOnly, 10_000, None).outcome, Outcome::Infeasible);
}

#[test]
fn verrous_conserves_et_autres_classes_respectees() {
    let base = demo_project("d".into());
    let full = apply(&base, &run(&base, GenerationMode::WithTeachers, 30_000, None));
    // On verrouille deux cours de 6A puis on régénère seulement 5A : les professeurs
    // partagés doivent respecter les cours conservés des autres classes.
    let mut p = full.clone();
    let c6 = p.classes[0].id;
    let c5 = p.classes[1].id;
    let mut n = 0;
    for l in p.lessons.iter_mut().filter(|l| l.class_id == c6) {
        if n < 2 {
            l.locked = true;
            n += 1;
        }
    }
    let r = run(&p, GenerationMode::WithTeachers, 30_000, Some(vec![c5]));
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let q = apply(&p, &r);
    assert!(check_locked_preserved(&p, &q).is_empty());
    let others: Vec<_> = p.lessons.iter().filter(|l| l.class_id != c5).collect();
    let others_after: Vec<_> = q.lessons.iter().filter(|l| l.class_id != c5).collect();
    assert_eq!(others.len(), others_after.len());
    assert_eq!(teacher_errors(&q), 0);
}
