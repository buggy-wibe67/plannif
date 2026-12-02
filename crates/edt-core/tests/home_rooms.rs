//! Salle attitrée des professeurs : préférence, jamais contrainte.

use edt_core::defaults::{new_project, NewProjectInput};
use edt_core::format::{export_json, import_json};
use edt_core::generator::{generate, GenerationControl, GenerationRequest, Outcome};
use edt_core::metrics::quality;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::validate::validate;

fn room(name: &str, kind: RoomKind, capacity: Option<u32>) -> Room {
    Room {
        id: 0,
        name: name.into(),
        short_name: name.into(),
        kind,
        capacity,
        active: true,
        unavailable_even: vec![],
        unavailable_odd: vec![],
    }
}

fn teacher(name: &str, subject: u32, home_room: Option<u32>) -> Teacher {
    Teacher {
        id: 0,
        name: name.into(),
        short_name: name.into(),
        subject_ids: vec![subject],
        service_target: None,
        unavailable_even: vec![],
        unavailable_odd: vec![],
        home_room,
        level_wishes: Default::default(),
    }
}

struct Setup {
    p: Project,
    /// S10 (examinée en premier : plus petite capacité), S12, laboratoire.
    s10: u32,
    s12: u32,
    lab: u32,
    subject: u32,
}

/// `classes` classes de 6e, une seule matière (`short`, 1h/semaine), une seule plage
/// ouverte (lundi 08h–09h) : toutes les classes sont placées en même temps.
fn setup(classes: u32, short: &str) -> Setup {
    let mut p = new_project(
        "h".into(),
        &NewProjectInput { name: "H".into(), school_year: "2026".into(), class_counts: [classes, 0, 0, 0], wednesday_afternoon_off: true },
    );
    for s in p.subjects.iter_mut() {
        if s.short_name != short {
            s.volumes.clear();
        } else {
            s.volumes.insert(Level::Sixieme, 60);
        }
    }
    for d in p.settings.days.iter_mut() {
        d.enabled = d.day == 0;
        d.end = 9 * 60;
        d.closed_slots.clear();
    }
    let s10 = ops::upsert_room(&mut p, room("S10", RoomKind::Ordinary, Some(25))).unwrap();
    let s12 = ops::upsert_room(&mut p, room("S12", RoomKind::Ordinary, Some(30))).unwrap();
    let lab = ops::upsert_room(&mut p, room("LAB", RoomKind::Science, Some(30))).unwrap();
    let subject = p.subjects.iter().find(|s| s.short_name == short).unwrap().id;
    p.settings.rooms.enabled = true;
    Setup { p, s10, s12, lab, subject }
}

fn run(p: &Project) -> Project {
    let r = generate(p, &GenerationRequest { class_ids: None, time_limit_ms: 20_000, ..Default::default() }, &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Complete, "{} : {}", r.title, r.message);
    let mut q = p.clone();
    q.lessons = r.proposal.unwrap().lessons;
    assert_eq!(validate(&q).error_count, 0, "{:?}", validate(&q).issues);
    q
}

fn room_of(q: &Project, class_id: u32) -> Option<u32> {
    q.lessons.iter().find(|l| l.class_id == class_id).unwrap().room_id
}

#[test]
fn salle_attitree_disponible_choisie() {
    let mut s = setup(1, "FRA");
    let c = s.p.classes[0].id;
    // Sans salle attitrée : S10 (plus petite) est retenue.
    let t = ops::upsert_teacher(&mut s.p, teacher("T1", s.subject, None)).unwrap();
    ops::set_assignment(&mut s.p, c, s.subject, Some(t)).unwrap();
    assert_eq!(room_of(&run(&s.p), c), Some(s.s10));
    // Avec S12 attitrée : S12.
    let mut t1 = s.p.teacher(t).unwrap().clone();
    t1.home_room = Some(s.s12);
    ops::upsert_teacher(&mut s.p, t1).unwrap();
    let q = run(&s.p);
    assert_eq!(room_of(&q, c), Some(s.s12));
    assert_eq!(quality(&q).home_room_misses, 0);
}

#[test]
fn salle_attitree_occupee_autre_salle_sans_deplacer_l_autre_cours() {
    let mut s = setup(2, "FRA");
    let (c1, c2) = (s.p.classes[0].id, s.p.classes[1].id);
    let t1 = ops::upsert_teacher(&mut s.p, teacher("T1", s.subject, Some(s.s12))).unwrap();
    let t2 = ops::upsert_teacher(&mut s.p, teacher("T2", s.subject, None)).unwrap();
    ops::set_assignment(&mut s.p, c1, s.subject, Some(t1)).unwrap();
    ops::set_assignment(&mut s.p, c2, s.subject, Some(t2)).unwrap();
    // Le cours de c2 occupe S12 (salle imposée, position verrouillée).
    ops::add_lesson(
        &mut s.p,
        &LessonDraft {
            class_id: c2,
            subject_id: s.subject,
            day: 0,
            start: 8 * 60,
            duration: 60,
            weeks: WeekPattern::Both,
            locked: true,
            room_id: Some(s.s12),
            room_fixed: true,
            group_id: None,
        },
    )
    .unwrap();
    let q = run(&s.p);
    assert_eq!(room_of(&q, c2), Some(s.s12), "l'autre cours n'est pas déplacé");
    assert_eq!(room_of(&q, c1), Some(s.s10), "une autre salle est utilisée");
    let m = quality(&q);
    assert_eq!(m.home_room_misses, 1);
    assert_eq!(m.parts.home_room, q.settings.preferences.weights.home_room as u64);
}

#[test]
fn salle_attitree_incompatible_le_laboratoire_prime() {
    let mut s = setup(1, "SCI");
    let c = s.p.classes[0].id;
    ops::set_subject_room_kinds(&mut s.p, s.subject, vec![RoomKind::Science]).unwrap();
    let t = ops::upsert_teacher(&mut s.p, teacher("T1", s.subject, Some(s.s12))).unwrap();
    ops::set_assignment(&mut s.p, c, s.subject, Some(t)).unwrap();
    let q = run(&s.p);
    assert_eq!(room_of(&q, c), Some(s.lab));
    // Salle attitrée incompatible : aucune pénalité.
    assert_eq!(quality(&q).home_room_misses, 0);
}

#[test]
fn salle_attitree_partagee_jamais_simultanement() {
    let mut s = setup(2, "FRA");
    let (c1, c2) = (s.p.classes[0].id, s.p.classes[1].id);
    let t1 = ops::upsert_teacher(&mut s.p, teacher("T1", s.subject, Some(s.s12))).unwrap();
    let t2 = ops::upsert_teacher(&mut s.p, teacher("T2", s.subject, Some(s.s12))).unwrap();
    ops::set_assignment(&mut s.p, c1, s.subject, Some(t1)).unwrap();
    ops::set_assignment(&mut s.p, c2, s.subject, Some(t2)).unwrap();
    let q = run(&s.p);
    let rooms = [room_of(&q, c1), room_of(&q, c2)];
    assert!(rooms.contains(&Some(s.s12)) && rooms.contains(&Some(s.s10)), "{rooms:?}");
    assert_eq!(quality(&q).home_room_misses, 1);
}

#[test]
fn salle_attitree_sauvegarde_import_export_et_suppression() {
    let mut s = setup(1, "FRA");
    let t = ops::upsert_teacher(&mut s.p, teacher("T1", s.subject, Some(s.s12))).unwrap();
    // Aller-retour JSON.
    let back = import_json(&export_json(&s.p)).unwrap();
    assert_eq!(back.teacher(t).unwrap().home_room, Some(s.s12));
    assert_eq!(back, s.p);
    // Fichier V4 (sans salle attitrée ni poids) : valeurs par défaut.
    let mut doc: serde_json::Value = serde_json::from_str(&export_json(&s.p)).unwrap();
    doc["format_version"] = 4.into();
    doc["project"]["teachers"][0].as_object_mut().unwrap().remove("home_room");
    doc["project"]["settings"]["preferences"]["weights"].as_object_mut().unwrap().remove("home_room");
    let old = import_json(&doc.to_string()).unwrap();
    assert_eq!(old.teacher(t).unwrap().home_room, None);
    assert_eq!(old.settings.preferences.weights.home_room, PreferenceWeights::default().home_room);
    // Salle inconnue refusée ; suppression de la salle : la préférence est retirée.
    let mut bad = s.p.teacher(t).unwrap().clone();
    bad.home_room = Some(9999);
    assert!(ops::upsert_teacher(&mut s.p, bad).is_err());
    ops::delete_room(&mut s.p, s.s12, true).unwrap();
    assert_eq!(s.p.teacher(t).unwrap().home_room, None);
}
