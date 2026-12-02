//! Salles (V2.2) : validation, affectation manuelle, génération en mode avec salles.

use edt_core::defaults::{demo_rooms_project, new_project, NewProjectInput};
use edt_core::format::{export_json, import_json};
use edt_core::generator::{generate, ClassStatus, GenerationControl, GenerationMode, GenerationRequest, Outcome};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::rooms::room_options;
use edt_core::validate::{validate, PlanningStatus};

fn project(classes: u32) -> Project {
    new_project(
        "r".into(),
        &NewProjectInput { name: "R".into(), school_year: "2026".into(), class_counts: [classes, 0, 0, 0], wednesday_afternoon_off: true },
    )
}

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

fn sid(p: &Project, short: &str) -> u32 {
    p.subjects.iter().find(|s| s.short_name == short).unwrap().id
}

fn draft(class_id: u32, subject_id: u32, day: u8, start: u32, weeks: WeekPattern, room_id: Option<u32>) -> LessonDraft {
    LessonDraft { class_id, subject_id, day, start, duration: 60, weeks, locked: false, room_id, room_fixed: false, group_id: None }
}

fn codes_of(p: &Project) -> Vec<String> {
    validate(p).issues.into_iter().map(|i| i.code).collect()
}

#[test]
fn conflit_de_salle_entre_classes_et_paire_impaire() {
    let mut p = project(3);
    let r = ops::upsert_room(&mut p, room("S1", RoomKind::Ordinary, None)).unwrap();
    let (a, b) = (p.classes[0].id, p.classes[1].id);
    let fra = sid(&p, "FRA");
    ops::add_lesson(&mut p, &draft(a, fra, 0, 8 * 60, WeekPattern::Even, Some(r))).unwrap();
    // Semaine impaire : pas de semaine commune, accepté.
    ops::add_lesson(&mut p, &draft(b, fra, 0, 8 * 60, WeekPattern::Odd, Some(r))).unwrap();
    // Toutes les semaines : conflit avec la semaine paire, refusé avec diagnostic.
    let third = p.classes[2].id;
    let err = ops::add_lesson(&mut p, &draft(third, fra, 0, 8 * 60 + 30, WeekPattern::Both, Some(r))).unwrap_err();
    assert_eq!(err.code, codes::SALLE_CHEVAUCHEMENT, "{}", err.message);
    // Un conflit importé est signalé par la validation.
    let mut q = p.clone();
    let l = q.lessons.iter_mut().find(|l| l.class_id == b).unwrap();
    l.weeks = WeekPattern::Both;
    let issues = validate(&q).issues;
    let i = issues.iter().find(|i| i.code == codes::SALLE_CHEVAUCHEMENT).unwrap();
    assert_eq!(i.room_ids, vec![r]);
    assert_eq!(i.lesson_ids.len(), 2);
}

#[test]
fn capacite_connue_ou_inconnue() {
    let mut p = project(1);
    let small = ops::upsert_room(&mut p, room("Petite", RoomKind::Ordinary, Some(20))).unwrap();
    let unknown = ops::upsert_room(&mut p, room("Inconnue", RoomKind::Ordinary, None)).unwrap();
    let c = p.classes[0].id;
    let fra = sid(&p, "FRA");
    // Effectif inconnu : aucune contrainte de capacité.
    assert_eq!(p.classes[0].headcount, None);
    ops::add_lesson(&mut p, &draft(c, fra, 0, 8 * 60, WeekPattern::Both, Some(small))).unwrap();
    // Effectif connu > capacité connue : bloquant.
    ops::set_class_headcount(&mut p, c, Some(25)).unwrap();
    assert!(codes_of(&p).contains(&codes::SALLE_CAPACITE.to_string()));
    // Capacité inconnue : pas de contrainte.
    let err = ops::add_lesson(&mut p, &draft(c, fra, 1, 8 * 60, WeekPattern::Both, Some(small))).unwrap_err();
    assert_eq!(err.code, codes::SALLE_CAPACITE);
    ops::add_lesson(&mut p, &draft(c, fra, 1, 8 * 60, WeekPattern::Both, Some(unknown))).unwrap();
    // Effectif redevenu inconnu : plus d'erreur. Zéro refusé.
    ops::set_class_headcount(&mut p, c, None).unwrap();
    assert!(!codes_of(&p).contains(&codes::SALLE_CAPACITE.to_string()));
    assert!(ops::set_class_headcount(&mut p, c, Some(0)).is_err());
}

#[test]
fn salle_indisponible_type_et_salle_imposee() {
    let mut p = project(1);
    let mut lab = room("Labo", RoomKind::Science, None);
    lab.unavailable_odd = vec![SlotPos { day: 1, start: 9 * 60 }];
    let lab = ops::upsert_room(&mut p, lab).unwrap();
    let s1 = ops::upsert_room(&mut p, room("S1", RoomKind::Ordinary, None)).unwrap();
    let c = p.classes[0].id;
    let sci = sid(&p, "SCI");
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science]).unwrap();
    // Indisponible en semaine impaire seulement.
    let err = ops::add_lesson(&mut p, &draft(c, sci, 1, 9 * 60, WeekPattern::Both, Some(lab))).unwrap_err();
    assert_eq!(err.code, codes::SALLE_INDISPONIBLE);
    ops::add_lesson(&mut p, &draft(c, sci, 1, 9 * 60, WeekPattern::Even, Some(lab))).unwrap();
    // Type incompatible : diagnostic précis, y compris pour une salle imposée.
    let mut d = draft(c, sci, 2, 8 * 60, WeekPattern::Both, Some(s1));
    d.room_fixed = true;
    let err = ops::add_lesson(&mut p, &d).unwrap_err();
    assert_eq!(err.code, codes::SALLE_TYPE_INCOMPATIBLE);
    assert!(err.message.contains("salle imposée") && err.message.contains("sciences"), "{}", err.message);
    // Les autres matières ne sont pas contraintes (pas de salle spécialisée par défaut).
    let fra = sid(&p, "FRA");
    ops::add_lesson(&mut p, &draft(c, fra, 2, 8 * 60, WeekPattern::Both, Some(lab))).unwrap();
    // Liste de salles autorisées pour l'enseignement.
    ops::set_allowed_rooms(&mut p, c, fra, vec![s1]).unwrap();
    assert!(codes_of(&p).contains(&codes::SALLE_NON_AUTORISEE.to_string()));
    // Options proposées à l'interface.
    let opts = room_options(&p, &draft(c, sci, 1, 9 * 60, WeekPattern::Odd, None), None);
    assert!(opts.iter().all(|o| !o.ok), "{opts:?}");
}

#[test]
fn position_verrouillee_avec_salle_libre() {
    let mut p = project(1);
    let r = ops::upsert_room(&mut p, room("S1", RoomKind::Ordinary, None)).unwrap();
    let c = p.classes[0].id;
    let mut d = draft(c, sid(&p, "FRA"), 0, 8 * 60, WeekPattern::Both, None);
    d.locked = true;
    let id = ops::add_lesson(&mut p, &d).unwrap();
    // Position verrouillée : la salle reste affectable, puis imposable.
    ops::set_lesson_room(&mut p, id, Some(r), true).unwrap();
    let l = p.lesson(id).unwrap();
    assert!(l.locked && l.room_fixed && l.room_id == Some(r));
    // Le déplacement reste refusé (position verrouillée).
    assert_eq!(ops::move_lesson(&mut p, id, 1, 8 * 60, None).unwrap_err().code, codes::COURS_VERROUILLE);
}

#[test]
fn suppression_et_desactivation_sans_reference_invalide() {
    let mut p = project(1);
    let r = ops::upsert_room(&mut p, room("S1", RoomKind::Ordinary, None)).unwrap();
    let c = p.classes[0].id;
    let fra = sid(&p, "FRA");
    ops::add_lesson(&mut p, &draft(c, fra, 0, 8 * 60, WeekPattern::Both, Some(r))).unwrap();
    ops::set_allowed_rooms(&mut p, c, fra, vec![r]).unwrap();
    // Désactivation : la salle reste référencée, la validation signale le cours.
    let mut off = p.room(r).unwrap().clone();
    off.active = false;
    ops::upsert_room(&mut p, off).unwrap();
    assert!(codes_of(&p).contains(&codes::SALLE_INACTIVE.to_string()));
    // Suppression : confirmation qui cite les cours, puis retrait des affectations.
    let err = ops::delete_room(&mut p, r, false).unwrap_err();
    assert_eq!(err.code, codes::CONFIRMATION_REQUISE);
    assert!(err.message.contains("1 cours"), "{}", err.message);
    assert_eq!(ops::delete_room(&mut p, r, true).unwrap(), 1);
    assert!(p.lessons.iter().all(|l| l.room_id.is_none()));
    assert!(p.classes[0].allowed_rooms.is_empty());
    assert_eq!(validate(&p).error_count, 0);
}

#[test]
fn saisie_rapide_de_plusieurs_salles() {
    let mut p = project(1);
    let mut t = room("modèle", RoomKind::Science, Some(28));
    t.unavailable_even = vec![SlotPos { day: 0, start: 8 * 60 }];
    let ids = ops::add_rooms(&mut p, &t, "Labo ", 1, 3).unwrap();
    assert_eq!(ids.len(), 3);
    let names: Vec<&str> = p.rooms.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Labo 1", "Labo 2", "Labo 3"]);
    assert!(p.rooms.iter().all(|r| r.kind == RoomKind::Science && r.capacity == Some(28) && r.unavailable_even.len() == 1));
    // Doublon : rien n'est créé.
    assert!(ops::add_rooms(&mut p, &t, "Labo ", 3, 2).is_err());
    assert_eq!(p.rooms.len(), 3);
}

#[test]
fn ancien_projet_sans_salles_et_format() {
    let v1 = include_str!("fixtures/projet-v1.edt.json");
    let p = import_json(v1).unwrap();
    assert!(p.rooms.is_empty());
    assert!(!p.settings.rooms.enabled);
    assert!(p.lessons.iter().all(|l| l.room_id.is_none()));
    assert!(p.classes.iter().all(|c| c.headcount.is_none()));
    assert!(!codes_of(&p).contains(&codes::SALLE_MANQUANTE.to_string()));
    // Aller-retour JSON avec salles.
    let demo = demo_rooms_project("d".into());
    let back = import_json(&export_json(&demo)).unwrap();
    assert_eq!(back, demo);
}

#[test]
fn mode_avec_salles_complet_seulement_si_toutes_les_salles() {
    let mut p = project(1);
    let c = p.classes[0].id;
    let fra = sid(&p, "FRA");
    ops::add_lesson(&mut p, &draft(c, fra, 0, 8 * 60, WeekPattern::Both, None)).unwrap();
    assert!(!codes_of(&p).contains(&codes::SALLE_MANQUANTE.to_string()));
    p.settings.rooms.enabled = true;
    let rep = validate(&p);
    assert!(rep.issues.iter().any(|i| i.code == codes::SALLE_MANQUANTE && i.severity == edt_core::Severity::Incomplete));
    assert_eq!(rep.error_count, 0);
}

#[test]
fn generation_avec_salles_partagees() {
    let p = demo_rooms_project("d".into());
    let r = generate(
        &p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 30_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(2_000),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    let mut q = p.clone();
    q.lessons = r.proposal.clone().expect("proposition").lessons;
    let rep = validate(&q);
    assert_eq!(rep.error_count, 0, "{:?}", rep.errors().collect::<Vec<_>>());
    // Résultat honnête : complet seulement si toutes les salles sont affectées.
    let missing = q.lessons.iter().filter(|l| l.room_id.is_none()).count();
    assert_eq!(missing, r.rooms_missing);
    // Salles intégrées à la recherche : solution complète, toutes les salles affectées.
    assert_eq!(missing, 0);
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    assert!(r.proposal_complete);
    assert_eq!(rep.status, PlanningStatus::Complete);
    assert!(rep.teachers_ready);
    // Les salles spécialisées sont partagées entre classes sans conflit.
    let sci = sid(&p, "EPS");
    let gyms: std::collections::BTreeSet<u32> = q.lessons.iter().filter(|l| l.subject_id == sci).filter_map(|l| l.room_id).collect();
    assert!(!gyms.is_empty());
    assert!(q
        .lessons
        .iter()
        .filter(|l| l.subject_id == sci)
        .filter_map(|l| l.room_id)
        .all(|r| q.room(r).unwrap().kind == RoomKind::Sports));
}

#[test]
fn salle_imposee_et_verrou_conserves_par_la_generation() {
    let mut p = demo_rooms_project("d".into());
    let c = p.classes[0].id;
    let lab = p.rooms.iter().find(|r| r.kind == RoomKind::Science).unwrap().id;
    let mut d = draft(c, sid(&p, "SCI"), 1, 8 * 60, WeekPattern::Both, Some(lab));
    d.locked = true;
    d.room_fixed = true;
    let fixed = ops::add_lesson(&mut p, &d).unwrap();
    // Position verrouillée sans salle : la génération lui en affecte une.
    let mut d2 = draft(c, sid(&p, "FRA"), 2, 8 * 60, WeekPattern::Both, None);
    d2.locked = true;
    let free = ops::add_lesson(&mut p, &d2).unwrap();
    let r = generate(
        &p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 30_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(1_000),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    let lessons = r.proposal.unwrap_or_else(|| panic!("{} : {}", r.title, r.message)).lessons;
    let f = lessons.iter().find(|l| l.id == fixed).unwrap();
    assert_eq!(f.room_id, Some(lab));
    assert!(f.room_fixed && f.locked);
    let g = lessons.iter().find(|l| l.id == free).unwrap();
    assert!(g.locked && g.day == 2 && g.start == 8 * 60);
    assert!(g.room_id.is_some(), "salle affectée à une position verrouillée");
}

#[test]
fn quatre_combinaisons_verrou_et_salle_imposee() {
    for effort in [0u64, 3_000] {
        let mut p = demo_rooms_project("d".into());
        let c = p.classes[0].id;
        let room_of = |p: &Project, k: RoomKind| p.rooms.iter().find(|r| r.kind == k).unwrap().id;
        let (music, lab, s8, s3) = (room_of(&p, RoomKind::Music), room_of(&p, RoomKind::Science), p.rooms[7].id, p.rooms[2].id);
        let add = |p: &mut Project, short: &str, day: u8, start: u32, room: Option<u32>, locked: bool, fixed: bool| {
            let mut d = draft(c, sid(p, short), day, start, WeekPattern::Both, room);
            d.locked = locked;
            d.room_fixed = fixed;
            ops::add_lesson(p, &d).unwrap()
        };
        let a = add(&mut p, "MUS", 3, 10 * 60, Some(music), false, true); // salle imposée seule
        let b = add(&mut p, "FRA", 1, 8 * 60, Some(s8), true, false); // position verrouillée seule
        let cc = add(&mut p, "SCI", 0, 8 * 60, Some(lab), true, true); // les deux
        let dd = add(&mut p, "HG", 2, 8 * 60, Some(s3), false, false); // aucun
                                                                       // La salle de musique devient indisponible à l'horaire actuel de A : la seule
                                                                       // solution est de déplacer A en gardant sa salle.
        let mut m = p.room(music).unwrap().clone();
        m.unavailable_even = (10 * 60..11 * 60).step_by(30).map(|start| SlotPos { day: 3, start }).collect();
        m.unavailable_odd = m.unavailable_even.clone();
        ops::upsert_room(&mut p, m).unwrap();
        let before: Vec<Lesson> = p.lessons.clone();
        let r = generate(
            &p,
            &GenerationRequest {
                class_ids: Some(vec![c]),
                time_limit_ms: 30_000,
                mode: GenerationMode::WithTeachers,
                optimization_effort: Some(effort),
                ..Default::default()
            },
            &GenerationControl::default(),
        );
        let lessons = r.proposal.clone().unwrap_or_else(|| panic!("{} : {}", r.title, r.message)).lessons;
        let get = |id: u32| lessons.iter().find(|l| l.id == id).cloned();
        let orig = |id: u32| before.iter().find(|l| l.id == id).cloned().unwrap();
        // A : identité et salle conservées, horaire déplacé (indispensable).
        let la = get(a).expect("A conservé");
        assert_eq!((la.room_id, la.room_fixed, la.locked), (Some(music), true, false));
        assert!(!(la.day == 3 && la.start == 10 * 60), "A doit être déplacé");
        // B : horaire conservé, salle choisie (compatible).
        let lb = get(b).expect("B conservé");
        let ob = orig(b);
        assert_eq!((lb.day, lb.start, lb.weeks, lb.locked, lb.room_fixed), (ob.day, ob.start, ob.weeks, true, false));
        assert!(lb.room_id.is_some());
        // C : identique.
        assert_eq!(get(cc).unwrap(), orig(cc));
        // D : remplacé par les séances générées.
        assert!(get(dd).is_none());
        let mut q = p.clone();
        q.lessons = lessons;
        let rep = validate(&q);
        assert_eq!(rep.error_count, 0, "{:?}", rep.errors().collect::<Vec<_>>());
        assert!(edt_core::validate::check_locked_preserved(&p, &q).is_empty());
        assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    }
}

/// Deux classes sans professeur commun mais une seule salle de sciences : elles sont
/// recherchées ensemble et la salle n'est jamais occupée deux fois.
fn two_teams_one_lab(lab_open_slots: Option<Vec<SlotPos>>) -> Project {
    let mut p = project(2);
    let (a, b) = (p.classes[0].id, p.classes[1].id);
    edt_core::defaults::staff_classes(&mut p, &[a], 18 * 60, 0);
    edt_core::defaults::staff_classes(&mut p, &[b], 18 * 60, 20);
    let sci = sid(&p, "SCI");
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science]).unwrap();
    let mut lab = room("Labo", RoomKind::Science, None);
    if let Some(open) = lab_open_slots {
        // Indisponible partout sauf `open`.
        let mut off = vec![];
        for d in 0u8..5 {
            for start in (8 * 60..17 * 60).step_by(30) {
                let sp = SlotPos { day: d, start };
                if !open.contains(&sp) {
                    off.push(sp);
                }
            }
        }
        lab.unavailable_even = off.clone();
        lab.unavailable_odd = off;
    }
    ops::upsert_room(&mut p, lab).unwrap();
    for n in 1..=3 {
        ops::upsert_room(&mut p, room(&format!("S{n}"), RoomKind::Ordinary, None)).unwrap();
    }
    p.settings.rooms.enabled = true;
    p
}

#[test]
fn classes_reliees_uniquement_par_une_salle() {
    let p = two_teams_one_lab(None);
    let (a, b) = (p.classes[0].id, p.classes[1].id);
    let ta: Vec<u32> = p.classes[0].assignments.values().copied().collect();
    assert!(p.classes[1].assignments.values().all(|t| !ta.contains(t)), "aucun professeur commun");
    let r = generate(
        &p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 20_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(2_000),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    assert!(r.classes.iter().all(|c| c.component_size == 2), "recherchées ensemble");
    let mut q = p.clone();
    q.lessons = r.proposal.unwrap().lessons;
    let rep = validate(&q);
    assert_eq!(rep.status, PlanningStatus::Complete, "{:?}", rep.errors().collect::<Vec<_>>());
    let lab = q.rooms.iter().find(|r| r.kind == RoomKind::Science).unwrap().id;
    for c in [a, b] {
        assert!(q.lessons.iter().filter(|l| l.class_id == c && l.subject_id == sid(&q, "SCI")).all(|l| l.room_id == Some(lab)));
    }
}

#[test]
fn salle_saturee_impossibilite_demontree() {
    // Labo ouvert 3h par semaine pour 2 × 3h de sciences : toutes les alternatives de
    // salles et d'horaires sont explorées, l'impossibilité est démontrée.
    let open: Vec<SlotPos> = (8 * 60..11 * 60).step_by(30).map(|start| SlotPos { day: 0, start }).collect();
    let p = two_teams_one_lab(Some(open));
    let r = generate(
        &p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 60_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(200),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    assert_ne!(r.outcome, Outcome::Complete);
    // V2.3.1 : la pénurie est démontrée dès les contrôles préalables (3h de labo sur le
    // cycle… pour 12h de sciences), sans lancer la recherche.
    assert_eq!(r.outcome, Outcome::Infeasible, "{}", r.message);
    assert!(r.classes.iter().all(|c| c.status == ClassStatus::Infeasible));
    assert!(r.precheck.iter().any(|i| i.code == codes::SALLE_CAPACITE_INSUFFISANTE), "{:?}", r.precheck);
    if let Some(prop) = &r.proposal {
        let mut q = p.clone();
        q.lessons = prop.lessons.clone();
        assert_eq!(validate(&q).error_count, 0);
    }
}

/// Une seule plage ouverte (lundi 08h–09h), deux classes avec 1h de sciences par semaine.
fn one_slot_two_labs(first_allows_b: bool) -> (Project, u32, u32) {
    let mut p = project(2);
    for s in p.subjects.iter_mut() {
        if s.short_name != "SCI" {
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
    // A est examinée en premier (plus petite capacité), B ensuite.
    let a = ops::upsert_room(&mut p, room("A", RoomKind::Science, Some(25))).unwrap();
    let b = ops::upsert_room(&mut p, room("B", RoomKind::Science, Some(30))).unwrap();
    let sci = sid(&p, "SCI");
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science]).unwrap();
    let (c1, c2) = (p.classes[0].id, p.classes[1].id);
    ops::set_allowed_rooms(&mut p, c1, sci, if first_allows_b { vec![a, b] } else { vec![a] }).unwrap();
    ops::set_allowed_rooms(&mut p, c2, sci, vec![a]).unwrap();
    p.settings.rooms.enabled = true;
    (p, a, b)
}

#[test]
fn retour_arriere_sur_le_choix_de_salle() {
    let (p, a, b) = one_slot_two_labs(true);
    let r =
        generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 20_000, ..Default::default() }, &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Complete, "{} : {}", r.title, r.message);
    let lessons = r.proposal.unwrap().lessons;
    let room_of = |c: u32| lessons.iter().find(|l| l.class_id == c).unwrap().room_id;
    assert_eq!(room_of(p.classes[0].id), Some(b), "le premier cours prend B");
    assert_eq!(room_of(p.classes[1].id), Some(a), "le second ne peut utiliser que A");
}

#[test]
fn petite_impossibilite_de_salles_demontree() {
    // La salle A seule pour deux heures, un seul créneau : pénurie démontrée dès les
    // contrôles préalables (V2.3.1).
    let (p, _, _) = one_slot_two_labs(false);
    let r =
        generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 20_000, ..Default::default() }, &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Infeasible, "{} : {}", r.title, r.message);
    assert!(r.classes.iter().all(|c| c.status == ClassStatus::Infeasible), "{:?}", r.classes);
    let i = r.precheck.iter().find(|i| i.code == codes::SALLE_CAPACITE_INSUFFISANTE).expect("pénurie démontrée");
    assert!(i.message.contains("Salle A") && i.message.contains("4h") && i.message.contains("2h"), "{}", i.message);
}

#[test]
fn impossibilite_de_salles_demontree_par_la_recherche() {
    // Les capacités suffisent sur le cycle (contrôle préalable muet, au plus un
    // avertissement), mais pas aux bons moments : le même professeur impose deux heures
    // différentes ; A est fermée à 9h, B (réservée à la première classe) aussi. Seule la
    // recherche exhaustive (horaires et salles) le démontre.
    let mut p = project(2);
    for s in p.subjects.iter_mut() {
        if s.short_name != "SCI" {
            s.volumes.clear();
        } else {
            s.volumes.insert(Level::Sixieme, 60);
        }
    }
    for d in p.settings.days.iter_mut() {
        d.enabled = d.day == 0;
        d.end = 10 * 60;
        d.closed_slots.clear();
    }
    let at9: Vec<SlotPos> = vec![SlotPos { day: 0, start: 9 * 60 }, SlotPos { day: 0, start: 9 * 60 + 30 }];
    let mut ra = room("A", RoomKind::Science, None);
    ra.unavailable_even = at9.clone();
    ra.unavailable_odd = at9.clone();
    let mut rb = room("B", RoomKind::Science, None);
    rb.unavailable_even = at9.clone();
    rb.unavailable_odd = at9;
    let a = ops::upsert_room(&mut p, ra).unwrap();
    let b = ops::upsert_room(&mut p, rb).unwrap();
    let sci = sid(&p, "SCI");
    ops::set_subject_room_kinds(&mut p, sci, vec![RoomKind::Science]).unwrap();
    let (c1, c2) = (p.classes[0].id, p.classes[1].id);
    ops::set_allowed_rooms(&mut p, c1, sci, vec![a, b]).unwrap();
    ops::set_allowed_rooms(&mut p, c2, sci, vec![a]).unwrap();
    let t = ops::upsert_teacher(
        &mut p,
        Teacher {
            id: 0,
            name: "M. Sci".into(),
            short_name: "SCI".into(),
            subject_ids: vec![sci],
            service_target: None,
            unavailable_even: vec![],
            unavailable_odd: vec![],
            home_room: None,
            level_wishes: Default::default(),
        },
    )
    .unwrap();
    ops::assign_many(&mut p, t, sci, &[c1, c2]).unwrap();
    p.settings.rooms.enabled = true;
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
        &GenerationControl::default(),
    );
    assert!(!r.precheck.iter().any(|i| i.code == codes::SALLE_CAPACITE_INSUFFISANTE), "aucune fausse pénurie : {:?}", r.precheck);
    assert_eq!(r.outcome, Outcome::Partial, "{} : {}", r.title, r.message);
    assert!(r.classes.iter().all(|c| c.status == ClassStatus::Infeasible), "{:?}", r.classes);
    assert!(r.classes[0].explanation.contains("Impossibilité démontrée"));
}

#[test]
fn aucune_salle_compatible_est_une_preuve() {
    let mut p = two_teams_one_lab(None);
    let lab = p.rooms.iter().find(|r| r.kind == RoomKind::Science).unwrap().id;
    ops::delete_room(&mut p, lab, true).unwrap();
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 5_000, mode: GenerationMode::WithTeachers, ..Default::default() },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Infeasible, "{}", r.message);
    assert!(r.precheck.iter().any(|i| i.code == codes::SALLE_AUCUNE_COMPATIBLE));
    assert!(r.proposal.is_none());
}

#[test]
fn mode_sans_salles_inchange() {
    let mut p = two_teams_one_lab(None);
    p.settings.rooms.enabled = false;
    let r = generate(
        &p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 20_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(500),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    assert!(r.proposal.unwrap().lessons.iter().all(|l| l.room_id.is_none()), "aucune salle en mode sans salles");
    assert!(r.classes.iter().all(|c| c.component_size == 1), "composantes par professeurs seulement");
}

#[test]
fn salle_imposee_en_mode_sans_salles() {
    let mut p = project(1);
    let r = ops::upsert_room(&mut p, room("S1", RoomKind::Ordinary, None)).unwrap();
    let c = p.classes[0].id;
    let fra = sid(&p, "FRA");
    let mut d = draft(c, fra, 0, 8 * 60, WeekPattern::Both, Some(r));
    d.room_fixed = true;
    let id = ops::add_lesson(&mut p, &d).unwrap();
    let res =
        generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 20_000, ..Default::default() }, &GenerationControl::default());
    assert_eq!(res.outcome, Outcome::Complete, "{}", res.message);
    let lessons = res.proposal.unwrap().lessons;
    let l = lessons.iter().find(|l| l.id == id).expect("identité conservée");
    assert_eq!((l.room_id, l.room_fixed), (Some(r), true));
    assert_eq!(lessons.iter().filter(|l| l.room_id.is_some()).count(), 1, "mode sans salles : pas d'autre salle");
}
