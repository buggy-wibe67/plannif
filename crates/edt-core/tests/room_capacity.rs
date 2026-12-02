//! V2.3.1 : contrôles préalables de capacité des salles (conditions nécessaires).

use std::time::Instant;

use edt_core::defaults::{demo_groups_project, groups_project, new_project, rooms_project, NewProjectInput};
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest, Outcome};
use edt_core::group_ops::{self, GroupDraft};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops;
use edt_core::precheck::precheck_mode;
use edt_core::validate::validate;

fn room(name: &str, kind: RoomKind) -> Room {
    Room {
        id: 0,
        name: name.into(),
        short_name: name.into(),
        kind,
        capacity: None,
        active: true,
        unavailable_even: vec![],
        unavailable_odd: vec![],
    }
}

/// Indisponible tous les jours sauf `day` (deux semaines).
fn only_day(r: &mut Room, p: &Project, day: u8) {
    let slots: Vec<SlotPos> = p
        .settings
        .enabled_days()
        .filter(|d| d.day != day)
        .flat_map(|d| (d.start..d.end).step_by(30).map(move |start| SlotPos { day: d.day, start }))
        .collect();
    r.unavailable_even = slots.clone();
    r.unavailable_odd = slots;
}

fn all_ids(p: &Project) -> Vec<u32> {
    p.classes.iter().map(|c| c.id).collect()
}

fn proven(p: &Project) -> Vec<edt_core::Issue> {
    precheck_mode(p, &all_ids(p), GenerationMode::WithTeachers)
        .all_issues()
        .into_iter()
        .filter(|i| i.code == codes::SALLE_CAPACITE_INSUFFISANTE)
        .collect()
}

/// Classes de 6e où seule la matière « SCI » est enseignée (3h par semaine).
fn sciences_only(classes: u32) -> Project {
    let mut p = new_project(
        "c".into(),
        &NewProjectInput { name: "C".into(), school_year: "2026".into(), class_counts: [classes, 0, 0, 0], wednesday_afternoon_off: true },
    );
    for s in p.subjects.iter_mut() {
        if s.short_name != "SCI" {
            s.volumes.clear();
        }
    }
    p.settings.rooms.enabled = true;
    p
}

#[test]
fn manque_evident_de_gymnases() {
    let mut p = groups_project("g".into(), 8);
    // Un seul gymnase pour 16 classes (3h d'EPS chacune).
    let extra: Vec<u32> = p.rooms.iter().filter(|r| r.kind == RoomKind::Sports).skip(1).map(|r| r.id).collect();
    for r in extra {
        ops::delete_room(&mut p, r, true).unwrap();
    }
    let issues = proven(&p);
    assert_eq!(issues.len(), 1, "{issues:?}");
    let i = &issues[0];
    assert!(i.message.starts_with("Salle Gymnase : 96h à placer"), "{}", i.message);
    assert!(i.message.contains("EPS 5A") && i.message.contains("Insuffisance démontrée"), "{}", i.message);
    assert_eq!(i.class_ids.len(), 16);
    let pre = precheck_mode(&p, &all_ids(&p), GenerationMode::WithTeachers);
    let rc = pre.room_capacity.iter().find(|x| x.proven).unwrap();
    assert_eq!(rc.needed_minutes, 96 * 60);
    assert!(rc.available_minutes < rc.needed_minutes);
    assert_eq!(rc.teachings.len(), 16);
    // La génération s'arrête aussitôt sur une impossibilité démontrée (pas une limite de temps).
    let t = Instant::now();
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 30_000, mode: GenerationMode::WithTeachers, ..Default::default() },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Infeasible, "{}", r.message);
    assert!(t.elapsed().as_secs() < 10);
}

#[test]
fn types_alternatifs_realisables() {
    // 4 classes × 3h de sciences = 12h par semaine (24h sur le cycle). Le laboratoire
    // (lundi seul) et l'atelier (mardi seul) offrent chacun 9h par semaine (18h sur le
    // cycle), mais les deux types sont des alternatives : ensemble, la capacité suffit.
    let mut p = sciences_only(4);
    let sci = p.subjects.iter().find(|s| s.short_name == "SCI").unwrap().id;
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science, RoomKind::Technology]).unwrap();
    let mut lab = room("Labo", RoomKind::Science);
    only_day(&mut lab, &p, 0);
    let mut atelier = room("Atelier", RoomKind::Technology);
    only_day(&mut atelier, &p, 1);
    ops::upsert_room(&mut p, lab).unwrap();
    ops::upsert_room(&mut p, atelier).unwrap();
    assert!(proven(&p).is_empty(), "aucune fausse pénurie : {:?}", proven(&p));
    let r =
        generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 20_000, ..Default::default() }, &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    // Avec un seul type autorisé, la pénurie est démontrée.
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science]).unwrap();
    let issues = proven(&p);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message.starts_with("Salle Labo : 24h") && issues[0].message.contains("pour 18h"), "{}", issues[0].message);
}

#[test]
fn cours_commun_compte_une_fois() {
    // Un groupe réunissant deux classes : 3h de sciences par semaine, comptées une fois
    // (6h sur le cycle), dans un laboratoire ouvert seulement 3h par semaine.
    let mut p = sciences_only(2);
    let sci = p.subjects.iter().find(|s| s.short_name == "SCI").unwrap().id;
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science]).unwrap();
    let (a, b) = (p.classes[0].id, p.classes[1].id);
    for c in [a, b] {
        ops::set_class_override(&mut p, c, sci, Some(0)).unwrap();
    }
    let g = group_ops::upsert_group(
        &mut p,
        &GroupDraft { id: 0, name: "Sciences A+B".into(), short_name: "SAB".into(), population_ids: vec![a, b] },
    )
    .unwrap();
    group_ops::set_group_teaching(&mut p, g, sci, Some(GroupTeaching { weekly: 180, teacher_id: None, allowed_rooms: vec![] }), false)
        .unwrap();
    let mut lab = room("Labo", RoomKind::Science);
    let open: Vec<u32> = vec![8 * 60, 8 * 60 + 30, 9 * 60, 9 * 60 + 30, 10 * 60, 10 * 60 + 30];
    let off: Vec<SlotPos> = p
        .settings
        .enabled_days()
        .flat_map(|d| (d.start..d.end).step_by(30).map(move |start| SlotPos { day: d.day, start }))
        .filter(|s| !(s.day == 0 && open.contains(&s.start)))
        .collect();
    lab.unavailable_even = off.clone();
    lab.unavailable_odd = off;
    ops::upsert_room(&mut p, lab).unwrap();
    let pre = precheck_mode(&p, &all_ids(&p), GenerationMode::ClassesOnly);
    assert!(proven(&p).is_empty(), "le cours commun n'est pas compté deux fois");
    assert!(
        pre.all_issues().iter().any(|i| i.code == codes::SALLE_CAPACITE_TENDUE),
        "capacité exactement atteinte : avertissement seulement"
    );
    let r =
        generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 20_000, ..Default::default() }, &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let mut q = p.clone();
    q.lessons = r.proposal.unwrap().lessons;
    assert_eq!(validate(&q).error_count, 0);
}

#[test]
fn seances_alignees_et_salles_simultanees() {
    // Deux demi-groupes alignés qui ne peuvent utiliser que l'unique laboratoire : il
    // faudrait deux salles en même temps.
    let mut p = demo_groups_project("a".into());
    let a = p.alignments[0].clone();
    let labs: Vec<u32> = p.rooms.iter().filter(|r| r.kind == RoomKind::Science).map(|r| r.id).collect();
    let tech = p.subjects.iter().find(|s| s.short_name == "TECH").unwrap().id;
    let svt = p.subjects.iter().find(|s| s.short_name == "SVT").unwrap().id;
    ops::set_subject_room_kinds(&mut p, tech, vec![RoomKind::Science]).unwrap();
    assert_eq!(labs.len(), 1);
    let problems = group_ops::alignment_problems(&p, &a);
    assert!(problems.iter().any(|x| x.contains("2 cours simultanés") && x.contains("1 salle(s)")), "{problems:?}");
    let pre = precheck_mode(&p, &all_ids(&p), GenerationMode::WithTeachers);
    assert!(pre.all_issues().iter().any(|i| i.code == codes::ALIGNEMENT_CONTRADICTOIRE));
    // Technologie de nouveau en atelier : réalisable.
    ops::set_subject_room_kinds(&mut p, tech, vec![RoomKind::Technology]).unwrap();
    let _ = svt;
    assert!(group_ops::alignment_problems(&p, &a).is_empty());
}

#[test]
fn aucune_fausse_penurie_sur_les_jeux_realisables() {
    let mut sets = vec![demo_groups_project("d".into())];
    for n in [1, 2, 4, 8] {
        sets.push(groups_project(format!("g{n}"), n));
    }
    for n in [2, 4, 6] {
        sets.push(rooms_project(format!("r{n}"), n));
    }
    for p in &sets {
        assert!(proven(p).is_empty(), "{} : {:?}", p.name, proven(p));
    }
}
