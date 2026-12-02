//! Parcours simplifié : création automatique, calcul des services, répartition,
//! ajustements et changement du nombre de classes.

use std::collections::BTreeMap;

use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest, Outcome};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::staffing::*;
use edt_core::time::Minutes;
use edt_core::validate::validate;

fn project(counts: [u32; 4]) -> Project {
    simple_project("s".into(), "Collège simple", "2026-2027", counts).unwrap().0
}

fn sid(p: &Project, short: &str) -> u32 {
    p.subjects.iter().find(|s| s.short_name == short).unwrap().id
}

fn teacher<'a>(r: &'a StaffingReport, name: &str) -> &'a TeacherStaffing {
    r.teachers.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("{name} introuvable"))
}

fn plan_of<'a>(plan: &'a StaffingPlan, short: &str, p: &Project) -> &'a SubjectPlan {
    plan.subjects.iter().find(|s| s.subject_id == sid(p, short)).unwrap()
}

#[test]
fn besoins_sans_double_comptage_et_sciences_de_6e() {
    let (p, plan) = simple_project("s".into(), "C", "2026", [1, 0, 0, 0]).unwrap();
    // Le bloc commun de sciences n'existe plus : 1h30 de SVT + 1h30 de physique-chimie.
    assert!(!p.subjects.iter().any(|s| s.short_name == "SCI"));
    assert_eq!(plan_of(&plan, "SVT", &p).need_weekly, 90);
    assert_eq!(plan_of(&plan, "PC", &p).need_weekly, 90);
    let total: Minutes = plan.subjects.iter().map(|s| s.need_weekly).sum();
    assert_eq!(total, 25 * 60, "volume du niveau 6e, sans double comptage");
    let pv = simple_preview("C", "2026", [1, 0, 0, 0]).unwrap();
    assert!(pv.assumptions.iter().any(|a| a.contains("1h30 de SVT + 1h30 de physique-chimie")), "{:?}", pv.assumptions);
    assert_eq!(pv.class_names, vec!["6A"]);
    assert_eq!(pv.rooms, pv.teachers.len());
}

#[test]
fn services_dans_la_plage_quand_c_est_possible() {
    for counts in [[4, 4, 4, 4], [6, 5, 5, 4], [10, 10, 9, 9]] {
        let (p, plan) = simple_project("s".into(), "C", "2026", counts).unwrap();
        let maths = plan_of(&plan, "MATH", &p);
        assert!(maths.in_range, "{counts:?} : {:?} {:?}", maths.loads, maths.explanation);
        assert!(maths.loads.iter().all(|&l| (18 * 60..=21 * 60).contains(&l)));
        // Jamais au-delà du maximum, aucune heure inventée, tout est affecté.
        let r = staffing_report(&p);
        assert_eq!(r.over, 0);
        assert_eq!(r.teachings_assigned, r.teachings_total);
        let need: Minutes = r.subjects.iter().map(|s| s.need_weekly).sum();
        let assigned: Minutes = r.teachers.iter().map(|t| t.assigned_weekly).sum();
        assert_eq!(need, assigned, "{counts:?} : service affecté = besoin total");
    }
    // 76h de mathématiques en blocs de 4h30 et 3h30 : la répartition existe
    // (18h30, 18h30, 19h30, 19h30 par exemple) et doit être trouvée.
    let (p, plan) = simple_project("s".into(), "C", "2026", [6, 5, 5, 4]).unwrap();
    assert_eq!(plan_of(&plan, "MATH", &p).teachers, 4);
}

#[test]
fn impossible_malgre_un_total_suffisant() {
    // LV2 : 90 enseignements de 2h30 (225h). Le total permettrait 11 ou 12 services de
    // 18h à 21h, mais 2h30 × n ne vaut 18h–21h que pour n = 8 (20h), et 90 n'est pas
    // un multiple de 8 : impossibilité démontrée, expliquée, sans dépasser 21h.
    let (p, plan) = simple_project("s".into(), "C", "2026", [30, 30, 30, 30]).unwrap();
    let lv2 = plan_of(&plan, "LV2", &p);
    assert!(!lv2.in_range);
    assert!(lv2.loads.iter().all(|&l| l <= 21 * 60));
    assert_eq!(lv2.loads.iter().sum::<Minutes>(), 225 * 60);
    let e = lv2.explanation.as_ref().unwrap();
    assert!(e.contains("blocs de 2h30") && e.contains("ne se combinent pas"), "{e}");
    assert!(!e.contains("limite"), "preuve, pas une limite de recherche : {e}");
}

#[test]
fn petite_matiere_service_incomplet() {
    let p = project([1, 1, 1, 1]);
    let r = staffing_report(&p);
    let ap = teacher(&r, "Arts plastiques 1");
    assert_eq!(ap.assigned_weekly, 4 * 60);
    assert_eq!(ap.status, ServiceStatus::Under);
    assert_eq!(ap.alert.as_deref(), Some("4h affectées, 14h manquantes pour atteindre la cible de 18h."));
    // Une alerte de préparation, pas un conflit d'emploi du temps.
    assert_eq!(validate(&p).error_count, 0);
}

#[test]
fn exemple_francais_deux_sixiemes_deux_quatriemes() {
    let p = project([2, 0, 2, 0]);
    let r = staffing_report(&p);
    let f = teacher(&r, "Français 1");
    let classes: Vec<&str> = f.teachings.iter().map(|t| t.audience_name.as_str()).collect();
    assert_eq!(classes, vec!["6A", "6B", "4A", "4B"]);
    assert_eq!(f.summary, "2 classes de 6e + 2 classes de 4e");
    assert_eq!(f.assigned_weekly, 18 * 60);
    assert_eq!(f.status, ServiceStatus::Ok);
    assert_eq!(f.room_name.as_deref(), Some("Salle Français 1"));
}

#[test]
fn une_salle_personnelle_par_professeur_cree() {
    let p = project([3, 3, 2, 2]);
    assert!(!p.teachers.is_empty());
    assert_eq!(p.rooms.len(), p.teachers.len());
    let mut homes: Vec<u32> = p.teachers.iter().map(|t| t.home_room.expect("salle attitrée")).collect();
    homes.sort_unstable();
    homes.dedup();
    assert_eq!(homes.len(), p.teachers.len(), "une salle distincte par professeur");
    for r in &p.rooms {
        assert_eq!((r.kind, r.capacity), (RoomKind::Ordinary, None), "ni type spécialisé ni capacité inventée");
    }
    // Aucune obligation de salle spécialisée ; aucune salle imposée aux cours.
    assert!(p.subjects.iter().all(|s| s.room_kinds.is_empty()));
    assert!(p.settings.rooms.enabled);
    // Un professeur = une matière ; noms « Matière n ».
    for t in &p.teachers {
        assert_eq!(t.subject_ids.len(), 1);
        let s = p.subject(t.subject_ids[0]).unwrap();
        assert!(t.name.starts_with(&s.name), "{}", t.name);
        assert_eq!(t.service_target, Some(18 * 60));
    }
}

#[test]
fn affectations_fixees_conservees_et_pas_de_doublons() {
    let mut p = project([4, 4, 4, 4]);
    let fra = sid(&p, "FRA");
    let c6a = p.classes.iter().find(|c| c.name == "6A").unwrap().id;
    // 6A confiée à « Français 1 » (qui a les 3e) et fixée.
    let f1 = p.teachers.iter().find(|t| t.name == "Français 1").unwrap().id;
    p.classes.iter_mut().find(|c| c.id == c6a).unwrap().assignments.insert(fra, f1);
    set_assignment_fixed(&mut p, c6a, fra, true).unwrap();
    let before = p.teachers.len();
    let plan = recompute(&mut p, &PlanOptions { subjects: None, keep_existing: false, allow_new_teachers: true }).unwrap();
    assert_eq!(p.assigned_teacher(c6a, fra), Some(f1), "affectation fixée conservée");
    assert!(plan.changes.iter().all(|c| !(c.audience == Audience::Class(c6a) && c.subject_id == fra)));
    // Recalculer à nouveau : mêmes professeurs, aucun doublon, chaque enseignement a un
    // et un seul professeur.
    recompute(&mut p, &PlanOptions { subjects: None, keep_existing: false, allow_new_teachers: true }).unwrap();
    assert_eq!(p.teachers.len(), before, "aucun professeur créé inutilement");
    let mut names: Vec<&str> = p.teachers.iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    let n = names.len();
    names.dedup();
    assert_eq!(names.len(), n, "noms uniques");
    assert_eq!(p.rooms.len(), before);
    let r = staffing_report(&p);
    assert_eq!(r.teachings_assigned, r.teachings_total);
    assert_eq!(r.over, 0);
}

#[test]
fn souhaits_par_niveau_et_demandes_incompatibles() {
    let mut p = project([4, 0, 4, 0]);
    let f1 = p.teachers.iter().find(|t| t.name == "Français 1").unwrap().id;
    let mut w = BTreeMap::new();
    w.insert(Level::Sixieme, 2);
    w.insert(Level::Quatrieme, 2);
    set_level_wishes(&mut p, f1, w).unwrap();
    let fra = sid(&p, "FRA");
    recompute(&mut p, &PlanOptions { subjects: Some(vec![fra]), keep_existing: false, allow_new_teachers: true }).unwrap();
    let r = staffing_report(&p);
    assert_eq!(teacher(&r, "Français 1").summary, "2 classes de 6e + 2 classes de 4e");
    assert_eq!(teacher(&r, "Français 1").assigned_weekly, 18 * 60);
    // Plus de classes que disponibles : refusé, expliqué.
    let mut bad = BTreeMap::new();
    bad.insert(Level::Sixieme, 5);
    let err = set_level_wishes(&mut p, f1, bad).unwrap_err();
    assert!(err.message.contains("il n'y a que 4 classe(s) de sixième"), "{}", err.message);
    // Au-delà de la plage de service : refusé.
    let mut big = BTreeMap::new();
    big.insert(Level::Sixieme, 4);
    big.insert(Level::Quatrieme, 1);
    let err = set_level_wishes(&mut p, f1, big).unwrap_err();
    assert!(err.message.contains("au-delà du maximum de 21h"), "{}", err.message);
}

#[test]
fn suppression_d_un_professeur_avec_reattribution() {
    let mut p = project([2, 2, 2, 2]);
    let r = generate(
        &p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 30_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(0),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    p.lessons = r.proposal.unwrap().lessons;
    let n = p.lessons.len();
    let math = sid(&p, "MATH");
    let t = p.teachers.iter().find(|t| t.teaches(math)).unwrap().id;
    let mine: Vec<u32> = p.classes.iter().filter(|c| c.assignments.get(&math) == Some(&t)).map(|c| c.id).collect();
    assert!(!mine.is_empty());
    let other = add_subject_teacher(&mut p, math).unwrap();
    assert!(p.teacher(other).unwrap().home_room.is_some(), "salle personnelle créée");
    delete_teacher_reassign(&mut p, t, Some(other)).unwrap();
    assert!(p.teacher(t).is_none());
    assert_eq!(p.lessons.len(), n, "aucun cours effacé");
    assert!(p.classes.iter().all(|c| c.assignments.get(&math) != Some(&t)));
    assert!(mine.iter().all(|c| p.assigned_teacher(*c, math) == Some(other)), "classes transférées au remplaçant");
}

#[test]
fn changement_du_nombre_de_classes() {
    let mut p = project([2, 2, 2, 2]);
    let fra = sid(&p, "FRA");
    let c6a = p.classes.iter().find(|c| c.name == "6A").unwrap().id;
    let before_teachers: Vec<(u32, String)> = p.teachers.iter().map(|t| (t.id, t.name.clone())).collect();
    let before_assign: Vec<(u32, BTreeMap<u32, u32>)> = p.classes.iter().map(|c| (c.id, c.assignments.clone())).collect();
    set_assignment_fixed(&mut p, c6a, fra, true).unwrap();
    // Un cours dans 3B (classe qui sera retirée).
    let c3b = p.classes.iter().find(|c| c.name == "3B").unwrap().id;
    edt_core::ops::add_lesson(
        &mut p,
        &edt_core::ops::LessonDraft {
            class_id: c3b,
            subject_id: fra,
            day: 0,
            start: 8 * 60,
            duration: 60,
            weeks: WeekPattern::Both,
            locked: false,
            room_id: None,
            room_fixed: false,
            group_id: None,
        },
    )
    .unwrap();
    let pv = class_count_preview(&p, [3, 2, 2, 1]);
    assert_eq!(pv.added, vec!["6C"]);
    assert_eq!(pv.removed.len(), 1);
    assert_eq!((pv.removed[0].name.as_str(), pv.removed[0].lessons), ("3B", 1));
    assert!(pv.needs.iter().any(|(s, a, b)| s == "Français" && *a == 35 * 60 && *b == 35 * 60 + 30), "{:?}", pv.needs);
    assert!(!pv.plan.changes.is_empty(), "les enseignements de 6C sont proposés");
    // Aperçu : rien n'est modifié.
    assert_eq!(p.classes.len(), 8);
    // Des cours seraient supprimés : confirmation demandée.
    assert_eq!(apply_class_counts(&mut p, [3, 2, 2, 1], false).unwrap_err().code, codes::CONFIRMATION_REQUISE);
    apply_class_counts(&mut p, [3, 2, 2, 1], true).unwrap();
    let names: Vec<&str> = p.classes.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["6A", "6B", "6C", "5A", "5B", "4A", "4B", "3A"]);
    // Professeurs conservés (aucune suppression, noms inchangés), affectations des
    // classes conservées, nouvelles classes affectées.
    for (id, name) in &before_teachers {
        assert_eq!(p.teacher(*id).map(|t| t.name.as_str()), Some(name.as_str()));
    }
    for (cid, a) in &before_assign {
        if let Some(c) = p.class(*cid) {
            assert_eq!(&c.assignments, a, "{}", c.name);
        }
    }
    assert!(p.class(c6a).unwrap().fixed_assignments.contains(&fra));
    let r = staffing_report(&p);
    assert_eq!(r.teachings_assigned, r.teachings_total);
    assert_eq!(r.over, 0);
    assert!(p.lessons.is_empty(), "les cours de 3B sont retirés avec la classe, après confirmation");
}

#[test]
fn generation_depuis_le_projet_cree_automatiquement() {
    for counts in [[1, 1, 1, 1], [2, 2, 2, 2]] {
        let p = project(counts);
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
        assert_eq!(r.outcome, Outcome::Complete, "{counts:?} : {} — {}", r.title, r.message);
        assert!(r.teachers_complete && r.proposal_complete);
        let mut q = p.clone();
        q.lessons = r.proposal.unwrap().lessons;
        let rep = validate(&q);
        assert_eq!(rep.error_count, 0);
        // Les salles personnelles sont utilisées par défaut (préférence).
        let home =
            q.lessons.iter().filter(|l| q.lesson_teacher(l).and_then(|t| q.teacher(t)).and_then(|t| t.home_room) == l.room_id).count();
        assert!(home * 10 >= q.lessons.len() * 9, "{counts:?} : {home}/{} cours dans la salle du professeur", q.lessons.len());
    }
}

#[test]
fn anciens_projets_non_reorganises() {
    let p = edt_core::defaults::demo_project("d".into());
    let before = p.clone();
    let r = staffing_report(&p);
    assert_eq!(p, before, "le bilan ne modifie rien");
    assert_eq!(r.teachers.len(), p.teachers.len());
    // Un ancien fichier (format 6, sans plage de service) s'ouvre tel quel, avec la plage
    // par défaut.
    let json = edt_core::format::export_json(&p).replace("\"format_version\": 7", "\"format_version\": 6");
    let q = edt_core::format::import_json(&json).unwrap();
    assert_eq!(q.teachers, p.teachers);
    assert_eq!(q.classes, p.classes);
    assert_eq!(q.settings.staffing, StaffingSettings::default());
}
