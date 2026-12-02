//! Tests du générateur : configurations solubles, impossibles, délais, annulation, verrous.

use edt_core::defaults::{demo_input, new_project, NewProjectInput};
use edt_core::generator::{generate, ClassStatus, GenerationControl, GenerationRequest, Outcome};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::validate::{check_locked_preserved, validate, PlanningStatus};

fn h(hh: u32, mm: u32) -> u32 {
    hh * 60 + mm
}

fn apply(p: &Project, r: &edt_core::generator::GenerationResult) -> Project {
    let prop = r.proposal.as_ref().expect("proposition attendue");
    let mut q = p.clone();
    q.lessons = prop.lessons.clone();
    q.next_id = prop.next_id;
    q
}

fn run(p: &Project, ms: u64) -> edt_core::generator::GenerationResult {
    generate(
        p,
        &GenerationRequest { class_ids: None, time_limit_ms: ms, mode: Default::default(), ..Default::default() },
        &GenerationControl::default(),
    )
}

#[test]
fn petite_configuration_soluble() {
    // Projet de démonstration : une classe par niveau, mercredi après-midi libéré.
    let p = new_project("demo".into(), &demo_input());
    let r = run(&p, 20_000);
    assert_eq!(r.outcome, Outcome::Complete, "{}: {}", r.title, r.message);
    let q = apply(&p, &r);
    let report = validate(&q);
    assert_eq!(report.status, PlanningStatus::Complete, "{:?}", report.errors().collect::<Vec<_>>());
    for c in &report.classes {
        assert_eq!(c.total_remaining, 0);
    }
    // Aucune séance de 30 minutes créée, 90 minutes uniquement terminées à 11h30.
    assert!(q.lessons.iter().all(|l| l.duration >= 60));
    assert!(q.lessons.iter().filter(|l| l.duration == 90).all(|l| l.end() == h(11, 30)));
    // Rien le mercredi après-midi.
    assert!(q.lessons.iter().filter(|l| l.day == 2).all(|l| l.end() <= h(12, 0)));
}

#[test]
fn plusieurs_classes_par_niveau() {
    let p = new_project(
        "multi".into(),
        &NewProjectInput {
            name: "Multi".into(),
            school_year: "2026-2027".into(),
            class_counts: [3, 3, 2, 2],
            wednesday_afternoon_off: true,
        },
    );
    let r = run(&p, 60_000);
    assert_eq!(r.outcome, Outcome::Complete, "{}: {}", r.title, r.message);
    assert_eq!(validate(&apply(&p, &r)).status, PlanningStatus::Complete);
}

#[test]
fn configuration_manifestement_impossible() {
    // Une seule journée ouverte : 52h à placer sur le cycle, impossible.
    let mut p = new_project(
        "x".into(),
        &NewProjectInput { name: "X".into(), school_year: "2026".into(), class_counts: [0, 1, 0, 0], wednesday_afternoon_off: false },
    );
    for d in p.settings.days.iter_mut() {
        d.enabled = d.day == 0;
    }
    let r = run(&p, 5_000);
    // Impossibilité démontrée par les contrôles préalables : la classe est signalée,
    // aucune proposition, et aucune autre composante n'est générable.
    assert_eq!(r.outcome, Outcome::Infeasible, "{}", r.message);
    assert_eq!(r.classes[0].status, ClassStatus::Infeasible);
    assert!(r.classes[0].explanation.contains("Impossibilité démontrée"));
    assert!(r.precheck.iter().any(|i| i.code == codes::CAPACITE_INSUFFISANTE));
    assert_eq!(r.excluded.len(), 1);
    assert!(!r.partial_available);
    assert!(r.proposal.is_none());
    assert!(!r.proposal_complete);
}

#[test]
fn pause_dejeuner_impossible_expliquee_avant_generation() {
    let mut p = new_project("x".into(), &demo_input());
    p.settings.lunch.window_start = h(12, 0);
    p.settings.lunch.window_end = h(13, 0);
    let r = run(&p, 5_000);
    assert_eq!(r.outcome, Outcome::Infeasible);
    assert!(r.proposal.is_none());
    assert!(r.precheck.iter().any(|i| i.code == codes::PARAM_DEJEUNER), "{:?}", r.precheck);
}

#[test]
fn impossibilite_demontree_par_recherche_exhaustive() {
    // Deux matières n'acceptant que des séances de 90 min terminées à 11h30 se disputent
    // le même créneau : 12 séances pour 10 créneaux (5 jours x 2 semaines).
    // Chaque matière prise isolément passe les contrôles préalables.
    let mut p = new_project(
        "x".into(),
        &NewProjectInput { name: "X".into(), school_year: "2026".into(), class_counts: [0, 1, 0, 0], wednesday_afternoon_off: false },
    );
    let only90 = vec![DurationRule { minutes: 90, enabled: true, allowed_ends: vec![h(11, 30)] }];
    for s in p.subjects.iter_mut() {
        s.volumes.clear();
    }
    p.subjects[0].durations = only90.clone();
    p.subjects[0].volumes.insert(Level::Cinquieme, 270); // 9h sur le cycle = 6 séances
    p.subjects[1].durations = only90;
    p.subjects[1].volumes.insert(Level::Cinquieme, 270);
    let r = run(&p, 10_000);
    assert_eq!(r.classes[0].status, ClassStatus::Infeasible, "{}", r.message);
    assert_eq!(r.outcome, Outcome::Partial);
    assert!(r.precheck.iter().all(|i| i.severity != edt_core::Severity::Error));
    assert_eq!(r.classes[0].unplaced_total, 2 * 90);
}

#[test]
fn pas_de_faux_succes_apres_expiration_du_delai() {
    let p = new_project(
        "big".into(),
        &NewProjectInput {
            name: "Grand".into(),
            school_year: "2026".into(),
            class_counts: [10, 10, 10, 10],
            wednesday_afternoon_off: true,
        },
    );
    let r = run(&p, 1);
    assert_eq!(r.outcome, Outcome::TimeLimit, "{}", r.message);
    assert!(r.message.contains("pas une preuve d'impossibilité"));
    assert!(r.classes.iter().any(|c| c.status == ClassStatus::TimeLimit));
    assert!(r.classes.iter().all(|c| c.status != ClassStatus::Infeasible));
    if let Some(report) = &r.report {
        assert_eq!(report.error_count, 0);
        assert_ne!(report.status, PlanningStatus::Complete);
        for c in r.classes.iter().filter(|c| c.status == ClassStatus::Complete) {
            assert_eq!(report.class(c.class_id).unwrap().status, PlanningStatus::Complete);
        }
    }
}

#[test]
fn annulation() {
    let p = new_project("demo".into(), &demo_input());
    let ctrl = GenerationControl::default();
    ctrl.cancel();
    let r =
        generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 5_000, mode: Default::default(), ..Default::default() }, &ctrl);
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert!(r.proposal.is_none());
}

#[test]
fn cours_verrouilles_conserves() {
    let mut p = new_project("demo".into(), &demo_input());
    let c = p.classes[0].id;
    let fr = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap().id;
    let eps = p.subjects.iter().find(|s| s.short_name == "EPS").unwrap().id;
    let mut d = LessonDraft {
        class_id: c,
        subject_id: fr,
        day: 4,
        start: h(15, 0),
        duration: 60,
        weeks: WeekPattern::Odd,
        locked: true,
        room_id: None,
        room_fixed: false,
        group_id: None,
    };
    let a = ops::add_lesson(&mut p, &d).unwrap();
    d.subject_id = eps;
    d.day = 1;
    d.start = h(8, 0);
    d.duration = 120;
    d.weeks = WeekPattern::Both;
    let b = ops::add_lesson(&mut p, &d).unwrap();
    // Un cours non verrouillé est remplacé.
    d.locked = false;
    d.subject_id = fr;
    d.day = 0;
    d.start = h(16, 0);
    d.duration = 60;
    let unlocked = ops::add_lesson(&mut p, &d).unwrap();
    let r = run(&p, 20_000);
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let q = apply(&p, &r);
    assert!(check_locked_preserved(&p, &q).is_empty());
    assert_eq!(q.lesson(a), p.lesson(a));
    assert_eq!(q.lesson(b), p.lesson(b));
    assert!(q.lesson(unlocked).is_none());
    assert_eq!(validate(&q).status, PlanningStatus::Complete);
}

#[test]
fn verrous_incompatibles_detectes_avant_la_recherche() {
    let mut p = new_project("demo".into(), &demo_input());
    let c = p.classes[0].id;
    let mus = p.subjects.iter().find(|s| s.short_name == "MUS").unwrap().id;
    // 3 heures de musique verrouillées pour 1h attendue par semaine (2h sur le cycle).
    for day in 0..3u8 {
        p.lessons.push(Lesson {
            id: 500 + day as u32,
            class_id: c,
            subject_id: mus,
            day,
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
    let r = generate(
        &p,
        &GenerationRequest { class_ids: Some(vec![c]), time_limit_ms: 5_000, mode: Default::default(), ..Default::default() },
        &GenerationControl::default(),
    );
    assert!(r.precheck.iter().any(|i| i.code == codes::VERROU_DEPASSE), "{:?}", r.precheck);
    assert_ne!(r.outcome, Outcome::Complete);
}

#[test]
fn generation_d_une_seule_classe_ne_touche_pas_les_autres() {
    let mut p = new_project("demo".into(), &demo_input());
    let first = p.classes[0].id;
    let other = p.classes[1].id;
    let fr = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap().id;
    ops::add_lesson(
        &mut p,
        &LessonDraft {
            class_id: other,
            subject_id: fr,
            day: 0,
            start: h(8, 0),
            duration: 60,
            weeks: WeekPattern::Both,
            locked: false,
            room_id: None,
            room_fixed: false,
            group_id: None,
        },
    )
    .unwrap();
    let r = generate(
        &p,
        &GenerationRequest { class_ids: Some(vec![first]), time_limit_ms: 20_000, mode: Default::default(), ..Default::default() },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let q = apply(&p, &r);
    let others_before: Vec<_> = p.lessons.iter().filter(|l| l.class_id == other).collect();
    let others_after: Vec<_> = q.lessons.iter().filter(|l| l.class_id == other).collect();
    assert_eq!(others_before, others_after);
    assert_eq!(validate(&q).class(first).unwrap().status, PlanningStatus::Complete);
}
