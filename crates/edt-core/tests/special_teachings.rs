//! Enseignements particuliers : matières ou options pour des classes précises, durées et
//! blocs continus, créneaux autorisés, horaires fixés, public, génération.

use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest, Outcome};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::staffing::simple_project;
use edt_core::teaching_rules::*;
use edt_core::validate::validate;

fn h(hh: u32, mm: u32) -> u32 {
    hh * 60 + mm
}

fn project(counts: [u32; 4]) -> Project {
    simple_project("p".into(), "Collège", "2026-2027", counts).unwrap().0
}

fn class(p: &Project, name: &str) -> u32 {
    p.classes.iter().find(|c| c.name == name).unwrap().id
}

fn subject(p: &Project, name: &str) -> u32 {
    p.subjects.iter().find(|s| s.name == name).unwrap().id
}

fn foot(class_ids: Vec<u32>, rule: RuleDraft) -> SpecialTeachingRequest {
    SpecialTeachingRequest {
        subject: SubjectChoice::New { name: "Foot".into(), short_name: "FOOT".into() },
        class_ids,
        group_id: None,
        weekly: 120,
        teacher: TeacherChoice::New,
        rule,
        room_id: None,
    }
}

fn block(day: u8, start: u32) -> RuleDraft {
    RuleDraft { weeks: Some(WeekPattern::Both), sessions: vec![120], allowed: vec![], fixed: Some(SlotPos { day, start }) }
}

fn run(p: &Project) -> Project {
    let r = generate(
        p,
        &GenerationRequest {
            class_ids: None,
            time_limit_ms: 30_000,
            mode: GenerationMode::WithTeachers,
            optimization_effort: Some(3_000),
            ..Default::default()
        },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Complete, "{} — {}", r.title, r.message);
    let mut q = p.clone();
    let prop = r.proposal.unwrap();
    q.lessons = prop.lessons;
    q.next_id = prop.next_id;
    assert_eq!(validate(&q).error_count, 0, "{:?}", validate(&q).errors().map(|i| i.message.clone()).collect::<Vec<_>>());
    q
}

#[test]
fn matiere_ajoutee_uniquement_en_4b_avec_horaire_fixe() {
    let mut p = project([0, 0, 2, 0]);
    let (a, b) = (class(&p, "4A"), class(&p, "4B"));
    let created = add_special_teaching(&mut p, &foot(vec![b], block(1, h(15, 0)))).unwrap();
    assert_eq!(created, vec![TeachingRef { audience: Audience::Class(b), subject_id: subject(&p, "Foot") }]);
    let f = subject(&p, "Foot");
    assert_eq!(p.teaching_weekly(Audience::Class(b), f), 120);
    assert_eq!(p.teaching_weekly(Audience::Class(a), f), 0, "pas ajoutée à 4A");
    assert!(p.subject(f).unwrap().volumes.is_empty(), "pas ajoutée au niveau");
    // Professeur créé sur demande (avec sa salle) ; le service compte le foot.
    let t = p.assigned_teacher(b, f).unwrap();
    assert_eq!(p.teacher(t).unwrap().name, "Foot 1");
    assert!(p.teacher(t).unwrap().home_room.is_some());
    // Génération : un seul bloc de 2h, mardi 15h–17h, toutes les semaines.
    let q = run(&p);
    let ls: Vec<&Lesson> = q.lessons.iter().filter(|l| l.subject_id == f).collect();
    assert_eq!(ls.len(), 1, "un bloc continu, jamais deux séances d'1h");
    assert_eq!((ls[0].day, ls[0].start, ls[0].duration, ls[0].weeks), (1, h(15, 0), 120, WeekPattern::Both));
    // Régénération : l'horaire est fixé par la règle, pas par le cours déjà placé.
    let mut again = q.clone();
    for l in again.lessons.iter_mut() {
        l.locked = false;
    }
    let q2 = run(&again);
    let l2 = q2.lessons.iter().find(|l| l.subject_id == f).unwrap();
    assert_eq!((l2.day, l2.start, l2.duration), (1, h(15, 0), 120));
    // Déplacement manuel incompatible : refusé avec l'explication.
    let err = ops::move_lesson(&mut q2.clone(), l2.id, 0, h(15, 0), None).unwrap_err();
    let rule = err.issues.iter().find(|i| i.code == codes::ENSEIGNEMENT_REGLE).expect("règle citée parmi les motifs du refus");
    assert!(rule.message.contains("horaire est fixé le mardi à 15h00"), "{}", rule.message);
}

#[test]
fn latin_en_3c_et_4b_enseignements_distincts_sans_toucher_aux_autres() {
    let mut p = project([0, 0, 2, 3]);
    let before: Vec<(String, std::collections::BTreeMap<u32, u32>)> =
        p.classes.iter().map(|c| (c.name.clone(), c.overrides.clone())).collect();
    let (c3, b4) = (class(&p, "3C"), class(&p, "4B"));
    let req = SpecialTeachingRequest {
        subject: SubjectChoice::New { name: "Latin".into(), short_name: "LAT".into() },
        class_ids: vec![c3, b4],
        group_id: None,
        weekly: 60,
        teacher: TeacherChoice::Later,
        rule: RuleDraft::default(),
        room_id: None,
    };
    let created = add_special_teaching(&mut p, &req).unwrap();
    assert_eq!(created.len(), 2, "un enseignement distinct par classe (aucun regroupement supposé)");
    assert!(created.iter().all(|t| matches!(t.audience, Audience::Class(_))));
    assert_eq!(p.subjects.iter().filter(|s| s.name == "Latin").count(), 1, "pas de doublon dans le catalogue");
    for (name, ov) in before {
        let c = p.classes.iter().find(|c| c.name == name).unwrap();
        if name == "3C" || name == "4B" {
            assert_eq!(c.overrides.len(), ov.len() + 1);
        } else {
            assert_eq!(c.overrides, ov, "{name} inchangée");
        }
    }
    // Créer à nouveau « Latin » : refusé (choisir la matière existante).
    let c3a = class(&p, "3A");
    let err = add_special_teaching(&mut p, &SpecialTeachingRequest { class_ids: vec![c3a], ..req.clone() }).unwrap_err();
    assert!(err.message.contains("existe déjà"), "{}", err.message);
    // Sans professeur : signalé, pas créé automatiquement ; la répartition le voit.
    let lat = subject(&p, "Latin");
    assert!(p.assigned_teacher(c3, lat).is_none());
    let r = edt_core::staffing::staffing_report(&p);
    let s = r.subjects.iter().find(|s| s.subject_id == lat).unwrap();
    assert_eq!((s.need_weekly, s.unassigned.len()), (120, 2));
    // Recalcul explicite : un professeur de latin (2h, service incomplet signalé).
    edt_core::staffing::recompute(
        &mut p,
        &edt_core::staffing::PlanOptions { subjects: Some(vec![lat]), keep_existing: true, allow_new_teachers: true },
    )
    .unwrap();
    let t = p.assigned_teacher(c3, lat).unwrap();
    assert_eq!(p.assigned_teacher(b4, lat), Some(t));
    let tr = edt_core::staffing::staffing_report(&p).teachers.into_iter().find(|x| x.teacher_id == t).unwrap();
    assert_eq!(tr.assigned_weekly, 120, "deux enseignements distincts de 1h");
    assert!(tr.alert.unwrap().contains("16h manquantes"));
}

#[test]
fn bloc_de_2h_parmi_des_plages_autorisees_jamais_fractionne() {
    let mut p = project([0, 0, 1, 1]);
    let c = class(&p, "3A");
    let rule = RuleDraft {
        weeks: None,
        sessions: vec![120],
        allowed: vec![TimeRange { day: 0, start: h(13, 30), end: h(17, 0) }, TimeRange { day: 3, start: h(13, 30), end: h(17, 0) }],
        fixed: None,
    };
    add_special_teaching(&mut p, &foot(vec![c], rule)).unwrap();
    let f = subject(&p, "Foot");
    let q = run(&p);
    let ls: Vec<&Lesson> = q.lessons.iter().filter(|l| l.subject_id == f).collect();
    assert_eq!(ls.len(), 1);
    let l = ls[0];
    assert_eq!((l.duration, l.weeks), (120, WeekPattern::Both));
    assert!([0, 3].contains(&l.day) && l.start >= h(13, 30) && l.end() <= h(17, 0), "{l:?}");
    // Deux séances d'1h à la place du bloc : refusé.
    let mut q2 = q.clone();
    q2.lessons.retain(|x| x.subject_id != f);
    let d = LessonDraft {
        class_id: c,
        subject_id: f,
        day: 0,
        start: h(14, 0),
        duration: 60,
        weeks: WeekPattern::Both,
        locked: false,
        room_id: None,
        room_fixed: false,
        group_id: None,
    };
    assert_eq!(ops::add_lesson(&mut q2, &d).unwrap_err().code, codes::ENSEIGNEMENT_REGLE);
}

#[test]
fn restriction_propre_a_un_enseignement() {
    let mut p = project([0, 0, 2, 3]);
    let (c3, b4) = (class(&p, "3C"), class(&p, "4B"));
    let lat = |classes: Vec<u32>, rule: RuleDraft| SpecialTeachingRequest {
        subject: SubjectChoice::New { name: "Latin".into(), short_name: "LAT".into() },
        class_ids: classes,
        group_id: None,
        weekly: 60,
        teacher: TeacherChoice::Later,
        rule,
        room_id: None,
    };
    // Latin 3C : uniquement lundi ou jeudi après-midi.
    let afternoons = RuleDraft {
        allowed: vec![TimeRange { day: 0, start: h(13, 30), end: h(17, 0) }, TimeRange { day: 3, start: h(13, 30), end: h(17, 0) }],
        ..Default::default()
    };
    add_special_teaching(&mut p, &lat(vec![c3], afternoons)).unwrap();
    let l = subject(&p, "Latin");
    add_special_teaching(
        &mut p,
        &SpecialTeachingRequest { subject: SubjectChoice::Existing { id: l }, ..lat(vec![b4], RuleDraft::default()) },
    )
    .unwrap();
    let draft = |c: u32| LessonDraft {
        class_id: c,
        subject_id: l,
        day: 1,
        start: h(9, 0),
        duration: 60,
        weeks: WeekPattern::Both,
        locked: false,
        room_id: None,
        room_fixed: false,
        group_id: None,
    };
    // 4B (sans restriction) : mardi matin accepté ; 3C : refusé, expliqué.
    ops::add_lesson(&mut p, &draft(b4)).unwrap();
    let err = ops::add_lesson(&mut p, &draft(c3)).unwrap_err();
    assert_eq!(err.code, codes::ENSEIGNEMENT_REGLE);
    assert!(err.message.contains("hors des créneaux autorisés (lundi 13h30–17h00, jeudi 13h30–17h00)"), "{}", err.message);
    // La matière garde ses durées : aucune autre classe n'est concernée.
    assert_eq!(p.teaching_rules.len(), 1);
    // Génération : 3C uniquement lundi ou jeudi après-midi.
    p.lessons.clear();
    edt_core::staffing::recompute(
        &mut p,
        &edt_core::staffing::PlanOptions { subjects: Some(vec![l]), keep_existing: true, allow_new_teachers: true },
    )
    .unwrap();
    let q = run(&p);
    for x in q.lessons.iter().filter(|x| x.subject_id == l && x.class_id == c3) {
        assert!([0, 3].contains(&x.day) && x.start >= h(13, 30), "{x:?}");
    }
}

#[test]
fn conflits_expliques_professeur_salle_creneau_ferme_pause_volume() {
    let mut p = project([0, 0, 1, 1]);
    let c = class(&p, "4A");
    // Créneau fermé : mercredi après-midi fermé.
    let mut s = p.settings.clone();
    edt_core::defaults::close_afternoon(&mut s, 2, h(12, 0));
    ops::set_settings(&mut p, s).unwrap();
    let err = add_special_teaching(&mut p, &foot(vec![c], block(2, h(14, 0)))).unwrap_err();
    assert_eq!(err.code, codes::ENSEIGNEMENT_INCOHERENT);
    assert!(err.message.contains("le créneau de 14h00 le mercredi est fermé"), "{}", err.message);
    // Pause déjeuner : 11h–13h ne laisse pas 1h30 entre 11h et 13h30.
    let err = add_special_teaching(&mut p, &foot(vec![c], block(1, h(11, 0)))).unwrap_err();
    assert!(err.message.contains("pause déjeuner"), "{}", err.message);
    // Volume et décomposition incohérents : 1h par semaine en un bloc de 2h chaque semaine.
    let mut req = foot(vec![c], RuleDraft { sessions: vec![120], ..Default::default() });
    req.weekly = 60;
    let err = add_special_teaching(&mut p, &req).unwrap_err();
    assert!(err.message.contains("donnent 4h sur le cycle") && err.message.contains("1h par semaine"), "{}", err.message);
    // Le même bloc une semaine sur deux : 2h sur le cycle = 1h en moyenne : accepté.
    req.rule.weeks = Some(WeekPattern::Even);
    add_special_teaching(&mut p, &req).unwrap();
    let f = subject(&p, "Foot");
    let q = run(&p);
    let ls: Vec<&Lesson> = q.lessons.iter().filter(|l| l.subject_id == f).collect();
    assert_eq!(ls.len(), 1);
    assert_eq!((ls[0].duration, ls[0].weeks), (120, WeekPattern::Even), "semaine paire uniquement");
    // Professeur indisponible à l'horaire fixé : expliqué.
    let mut p2 = project([0, 0, 1, 1]);
    let c2 = class(&p2, "4A");
    let t = ops::upsert_teacher(
        &mut p2,
        Teacher {
            id: 0,
            name: "M. Sport".into(),
            short_name: "SPO".into(),
            subject_ids: vec![],
            service_target: None,
            unavailable_even: vec![SlotPos { day: 1, start: h(16, 0) }],
            unavailable_odd: vec![],
            home_room: None,
            level_wishes: Default::default(),
        },
    )
    .unwrap();
    let mut r2 = foot(vec![c2], block(1, h(15, 0)));
    r2.teacher = TeacherChoice::Existing { id: t };
    let err = add_special_teaching(&mut p2, &r2).unwrap_err();
    assert!(err.message.contains("M. Sport est indisponible le mardi à 16h00 (semaine paire)"), "{}", err.message);
    // Salle imposée indisponible à l'horaire fixé.
    let mut p3 = project([0, 0, 1, 1]);
    let c3 = class(&p3, "4A");
    let room = p3.rooms[0].id;
    p3.rooms[0].unavailable_even = vec![SlotPos { day: 1, start: h(15, 30) }];
    let mut r3 = foot(vec![c3], block(1, h(15, 0)));
    r3.room_id = Some(room);
    let err = add_special_teaching(&mut p3, &r3).unwrap_err();
    assert!(err.message.contains("aucune salle possible n'est disponible"), "{}", err.message);
}

#[test]
fn option_destinee_a_un_groupe() {
    let mut p = project([0, 0, 0, 2]);
    let (a, b) = (class(&p, "3A"), class(&p, "3B"));
    // Latinistes : une partie de 3A et de 3B (populations), pas toute la classe.
    let [a1, _] = edt_core::group_ops::split_population(&mut p, a, ["3A-1".into(), "3A-2".into()], [Some(10), Some(15)]).unwrap();
    let [b1, _] = edt_core::group_ops::split_population(&mut p, b, ["3B-1".into(), "3B-2".into()], [Some(8), Some(17)]).unwrap();
    let g = edt_core::group_ops::upsert_group(
        &mut p,
        &edt_core::group_ops::GroupDraft { id: 0, name: "Latinistes 3e".into(), short_name: "LAT3".into(), population_ids: vec![a1, b1] },
    )
    .unwrap();
    let req = SpecialTeachingRequest {
        subject: SubjectChoice::New { name: "Latin".into(), short_name: "LAT".into() },
        class_ids: vec![],
        group_id: Some(g),
        weekly: 120,
        teacher: TeacherChoice::New,
        rule: RuleDraft { sessions: vec![60, 60], ..Default::default() },
        room_id: None,
    };
    let created = add_special_teaching(&mut p, &req).unwrap();
    assert_eq!(created, vec![TeachingRef { audience: Audience::Group(g), subject_id: subject(&p, "Latin") }]);
    assert_eq!(p.audience_headcount(Audience::Group(g)), Some(18), "public réel");
    let q = run(&p);
    let l = subject(&q, "Latin");
    let ls: Vec<&Lesson> = q.lessons.iter().filter(|x| x.subject_id == l).collect();
    assert_eq!(ls.len(), 2, "deux séances d'1h");
    assert!(ls.iter().all(|x| x.group_id == Some(g) && x.duration == 60));
    // Service compté une fois (2h), volumes par population.
    let t = q.teaching_teacher(Audience::Group(g), l).unwrap();
    let rep = validate(&q);
    assert_eq!(rep.teachers.iter().find(|x| x.teacher_id == t).unwrap().placed_cycle, 240);
    let pop = rep.populations.iter().find(|x| x.pop == a1).unwrap();
    assert_eq!(pop.subjects.iter().find(|s| s.subject_id == l).unwrap().weekly_expected, 120);
    let other = rep.populations.iter().find(|x| x.name == "3A-2").unwrap();
    assert!(!other.subjects.iter().any(|s| s.subject_id == l), "pas tous les élèves");
}

#[test]
fn modification_et_retrait_sans_toucher_aux_autres() {
    let mut p = project([0, 0, 2, 0]);
    let (a, b) = (class(&p, "4A"), class(&p, "4B"));
    let created = add_special_teaching(&mut p, &foot(vec![a, b], RuleDraft::default())).unwrap();
    // Contraintes propres à 4B seulement.
    let t4b = created[1];
    let teacher = p.teaching_teacher(t4b.audience, t4b.subject_id);
    update_teaching(&mut p, t4b, 120, teacher, &block(1, h(15, 0)), None).unwrap();
    assert!(p.teaching_rule(created[0]).is_none());
    assert_eq!(p.teaching_rule(t4b).unwrap().fixed, Some(SlotPos { day: 1, start: h(15, 0) }));
    let info = special_teachings_of_class(&p, b);
    assert_eq!(info.len(), 1);
    assert!(
        info[0].summary.contains("une séance continue de 2h") && info[0].summary.contains("fixé le mardi 15h00–17h00"),
        "{}",
        info[0].summary
    );
    // Retrait de l'option en 4A : 4B garde la sienne.
    remove_teaching(&mut p, created[0], false).unwrap();
    let f = subject(&p, "Foot");
    assert_eq!(p.teaching_weekly(Audience::Class(a), f), 0);
    assert_eq!(p.teaching_weekly(Audience::Class(b), f), 120);
}

#[test]
fn sauvegarde_json_et_anciens_projets() {
    let mut p = project([0, 0, 1, 0]);
    let c0 = p.classes[0].id;
    add_special_teaching(&mut p, &foot(vec![c0], block(1, h(15, 0)))).unwrap();
    let back = edt_core::format::import_json(&edt_core::format::export_json(&p)).unwrap();
    assert_eq!(back, p);
    // Un ancien fichier (format 7) s'ouvre sans règle.
    let old = project([0, 0, 1, 0]);
    let json = edt_core::format::export_json(&old).replace("\"format_version\": 8", "\"format_version\": 7");
    assert!(edt_core::format::import_json(&json).unwrap().teaching_rules.is_empty());
}
