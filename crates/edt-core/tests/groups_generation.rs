//! V2.3 : génération et amélioration avec groupes, cours communs et alignements.

use edt_core::defaults::{demo_groups_project, groups_project};
use edt_core::generator::{generate, GenerationControl, GenerationRequest, Outcome};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::validate::validate;
use edt_core::Severity;

fn run(p: &Project, req: GenerationRequest) -> edt_core::generator::GenerationResult {
    generate(p, &req, &GenerationControl::default())
}

fn req(effort: Option<u64>) -> GenerationRequest {
    GenerationRequest {
        class_ids: None,
        time_limit_ms: 30_000,
        mode: GenerationMode::WithTeachers,
        allow_partial: false,
        optimization_effort: effort,
    }
}

fn apply(p: &Project, r: &edt_core::generator::GenerationResult) -> Project {
    let mut q = p.clone();
    let prop = r.proposal.as_ref().expect("proposition");
    q.lessons = prop.lessons.clone();
    q.next_id = prop.next_id;
    q
}

/// Contrôles indépendants d'un emploi du temps de groupes complet.
fn check_complete(q: &Project) {
    let r = validate(q);
    let errors: Vec<_> = r.errors().map(|i| i.message.clone()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        !r.issues.iter().any(|i| i.severity == Severity::Incomplete),
        "{:?}",
        r.issues.iter().filter(|i| i.severity == Severity::Incomplete).collect::<Vec<_>>()
    );
    // Chaque séance alignée réunit tous les membres, à la même position.
    for a in &q.alignments {
        let inst = q.alignment_instances(a.id);
        assert_eq!(inst.len() as u32, a.sessions, "{}", a.name);
        for i in inst {
            assert_eq!(i.len(), a.members.len(), "{}", a.name);
            assert!(i.iter().all(|l| l.duration == a.duration && l.weeks == a.weeks));
        }
    }
    // Volumes reçus par chaque élève : ceux du niveau (pas de doublement).
    for pop in &r.populations {
        for s in &pop.subjects {
            assert_eq!(s.weekly_expected, s.programme, "{} {}", pop.name, s.subject_id);
            assert_eq!(s.cycle_placed, 2 * s.weekly_expected, "{} {}", pop.name, s.subject_id);
        }
    }
}

#[test]
fn demonstration_groupes_generee_complete() {
    let p = demo_groups_project("d".into());
    let pre = validate(&p);
    assert!(!pre.issues.iter().any(|i| i.code == codes::POPULATION_VOLUME_ECART), "volumes remplacés, pas ajoutés");
    let r = run(&p, req(Some(2_000)));
    assert_eq!(r.outcome, Outcome::Complete, "{} — {}", r.title, r.message);
    assert!(r.teachers_complete && r.proposal_complete);
    let q = apply(&p, &r);
    check_complete(&q);
    // Un cours de langue commun aux deux classes : un seul cours, une seule salle.
    let lang = q.groups.iter().find(|g| g.name.starts_with("LV2 espagnol")).unwrap();
    let ls: Vec<&Lesson> = q.lessons.iter().filter(|l| l.group_id == Some(lang.id)).collect();
    assert_eq!(q.audience_classes(Audience::Group(lang.id)).len(), 2);
    assert_eq!(ls.iter().map(|l| l.duration * l.weeks.multiplicity()).sum::<u32>(), 300, "2h30 par semaine, comptées une fois");
    assert!(ls.iter().all(|l| l.room_id.is_some()));
    // Service du professeur d'espagnol : 2h30, une seule fois pour les deux classes.
    let t = lang.teachings.values().next().unwrap().teacher_id.unwrap();
    let rep = validate(&q);
    let svc = rep.teachers.iter().find(|x| x.teacher_id == t).unwrap();
    assert_eq!(svc.placed_cycle, 300);
}

#[test]
fn amelioration_preserve_alignements_et_volumes() {
    let p = demo_groups_project("o".into());
    let r = run(&p, req(None));
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let opt = r.optimization.clone().expect("amélioration");
    assert!(opt.final_score <= opt.initial_score);
    check_complete(&apply(&p, &r));
}

#[test]
fn perimetre_elargi_aux_classes_liees() {
    let p = demo_groups_project("s".into());
    let first = p.classes[0].id;
    let r = run(&p, GenerationRequest { class_ids: Some(vec![first]), ..req(Some(0)) });
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    assert_eq!(r.classes.len(), 2, "la classe partageant les groupes de langue est générée aussi");
    assert!(r.message.contains("Classes ajoutées au périmètre"), "{}", r.message);
}

#[test]
fn impossibilite_d_alignement_demontree() {
    let mut p = demo_groups_project("i".into());
    // Les deux professeurs de la barrette de LV2 ne sont jamais disponibles en même temps :
    // aucune séance alignée n'est possible (chacun reste disponible seul).
    let a = p.alignments.iter().find(|a| a.name.starts_with("Barrette")).unwrap().clone();
    let teachers: Vec<u32> = a.members.iter().map(|m| p.teaching_teacher(m.audience, m.subject_id).unwrap()).collect();
    let slots: Vec<SlotPos> =
        p.settings.enabled_days().flat_map(|d| (d.start..d.end).step_by(30).map(move |start| SlotPos { day: d.day, start })).collect();
    for (i, &tid) in teachers.iter().enumerate() {
        let t = p.teachers.iter_mut().find(|t| t.id == tid).unwrap();
        // Professeur 1 : seulement le matin ; professeur 2 : seulement l'après-midi.
        let off: Vec<SlotPos> = slots.iter().copied().filter(|s| (s.start < 12 * 60) == (i == 1)).collect();
        t.unavailable_even = off.clone();
        t.unavailable_odd = off;
    }
    let r = run(&p, req(Some(0)));
    assert!(matches!(r.outcome, Outcome::Infeasible | Outcome::Partial), "{:?} {}", r.outcome, r.message);
    assert!(r.classes.iter().all(|c| c.status == edt_core::generator::ClassStatus::Infeasible), "preuve, pas une limite de temps");
    assert!(!r.proposal_complete);
}

#[test]
fn alignement_contradictoire_bloque_avec_explication() {
    let mut p = demo_groups_project("c".into());
    // Même professeur pour les deux membres d'un alignement.
    let a = p.alignments[0].clone();
    let t = p.teaching_teacher(a.members[0].audience, a.members[0].subject_id).unwrap();
    let Audience::Group(g) = a.members[1].audience else { panic!() };
    let sid = a.members[1].subject_id;
    let tch = p.teachers.iter_mut().find(|x| x.id == t).unwrap();
    tch.subject_ids.push(sid);
    p.groups.iter_mut().find(|x| x.id == g).unwrap().teachings.get_mut(&sid).unwrap().teacher_id = Some(t);
    let r = run(&p, req(Some(0)));
    assert!(r.proposal.is_none() || !r.proposal_complete);
    let issue = r.precheck.iter().find(|i| i.code == codes::ALIGNEMENT_CONTRADICTOIRE).expect("contradiction signalée");
    assert!(issue.message.contains("même professeur"), "{}", issue.message);
}

#[test]
fn generation_interrompue() {
    let p = groups_project("x".into(), 2);
    let ctrl = GenerationControl::default();
    ctrl.cancel();
    let r = generate(&p, &req(Some(0)), &ctrl);
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert!(r.proposal.is_none());
}

#[test]
fn plusieurs_paires_de_classes() {
    let p = groups_project("m".into(), 2);
    let r = run(&p, req(Some(0)));
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    check_complete(&apply(&p, &r));
}

fn generated_demo() -> Project {
    let p = demo_groups_project("e".into());
    let r = run(&p, req(Some(0)));
    apply(&p, &r)
}

#[test]
fn exports_avec_groupes() {
    use edt_core::export::{timetable_csv, timetable_html, ExportView, ExportWeeks};
    let q = generated_demo();
    let csv = timetable_csv(&q);
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), q.lessons.len() + 1, "une ligne par cours : pas de doublon pour un cours commun");
    let common = lines.iter().find(|l| l.contains("LV2 espagnol")).expect("cours de langue");
    assert!(common.starts_with("\"5A, 5B\";"), "classes d'origine : {common}");
    assert!(common.contains(";groupe;LV2 espagnol 5A-5B;") || common.contains("Barrette"), "{common}");
    // Vue classe : le cours commun apparaît dans les deux classes ; les cours parallèles
    // des demi-groupes ne sont pas présentés comme un conflit.
    let html = timetable_html(&q, ExportView::Class, ExportWeeks::Even, "");
    assert!(!html.contains(" conflict\""), "aucun conflit dans un planning valide");
    assert!(html.contains("class=\"lesson multi"), "cours parallèles regroupés");
    let groups = timetable_html(&q, ExportView::Group, ExportWeeks::Both, "");
    assert_eq!(groups.matches("<section class=\"sheet\">").count(), 2 * q.groups.len());
    assert!(groups.contains("⇄ Barrette LV2"));
}

#[test]
fn json_aller_retour_et_ancien_format() {
    use edt_core::format::{export_json, import_json};
    let q = generated_demo();
    let back = import_json(&export_json(&q)).unwrap();
    assert_eq!(back, q, "populations, groupes, alignements et cours conservés");
    // Un fichier au format 5 (V2.2) s'ouvre sans modification de ses cours : chaque
    // classe forme une population entière.
    let old = edt_core::defaults::demo_rooms_project("v".into());
    let json = export_json(&old).replace("\"format_version\": 7", "\"format_version\": 5");
    assert!(json.contains("\"format_version\": 5"));
    let imported = import_json(&json).unwrap();
    assert_eq!(imported.lessons, old.lessons);
    assert!(imported.populations.is_empty() && imported.groups.is_empty() && imported.alignments.is_empty());
    for c in &imported.classes {
        assert_eq!(imported.class_pops(c.id), vec![c.id]);
    }
}
