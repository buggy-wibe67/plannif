//! V2.3 : populations, groupes, cours communs, dédoublements et alignements (validation
//! et édition).

use edt_core::defaults::{new_project, NewProjectInput};
use edt_core::group_ops::{self, GroupDraft, SplitPart};
use edt_core::issues::codes;
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft};
use edt_core::validate::validate;
use edt_core::Severity;

fn h(hh: u32, mm: u32) -> u32 {
    hh * 60 + mm
}

fn sid(p: &Project, short: &str) -> u32 {
    p.subjects.iter().find(|s| s.short_name == short).unwrap().id
}

/// Deux classes de 5e (5A, 5B), chacune découpée en deux populations.
struct Fx {
    p: Project,
    a: u32,
    b: u32,
    a1: u32,
    a2: u32,
    b1: u32,
    b2: u32,
}

fn fixture() -> Fx {
    let mut p = new_project(
        "g".into(),
        &NewProjectInput {
            name: "Groupes".into(),
            school_year: "2026-2027".into(),
            class_counts: [0, 2, 0, 0],
            wednesday_afternoon_off: false,
        },
    );
    let (a, b) = (p.classes[0].id, p.classes[1].id);
    let [a1, a2] = group_ops::split_population(&mut p, a, ["5A-1".into(), "5A-2".into()], [None, None]).unwrap();
    let [b1, b2] = group_ops::split_population(&mut p, b, ["5B-1".into(), "5B-2".into()], [None, None]).unwrap();
    Fx { p, a, b, a1, a2, b1, b2 }
}

fn group(p: &mut Project, name: &str, pops: &[u32]) -> u32 {
    let short: String = name.chars().filter(|c| !c.is_whitespace()).take(8).collect();
    group_ops::upsert_group(p, &GroupDraft { id: 0, name: name.into(), short_name: short, population_ids: pops.to_vec() }).unwrap()
}

fn teach(p: &mut Project, g: u32, subject: u32, weekly: u32, teacher: Option<u32>) {
    group_ops::set_group_teaching(p, g, subject, Some(GroupTeaching { weekly, teacher_id: teacher, allowed_rooms: vec![] }), false)
        .unwrap();
}

fn lesson(class_id: u32, group_id: Option<u32>, subject_id: u32, day: u8, start: u32, duration: u32) -> LessonDraft {
    LessonDraft {
        class_id,
        subject_id,
        day,
        start,
        duration,
        weeks: WeekPattern::Both,
        locked: false,
        room_id: None,
        room_fixed: false,
        group_id,
    }
}

fn errors(p: &Project) -> Vec<String> {
    validate(p).issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.code.clone()).collect()
}

fn teacher(p: &mut Project, name: &str, subjects: &[u32]) -> u32 {
    ops::upsert_teacher(
        p,
        Teacher {
            id: 0,
            name: name.into(),
            short_name: name.chars().take(4).collect(),
            subject_ids: subjects.to_vec(),
            service_target: None,
            unavailable_even: vec![],
            unavailable_odd: vec![],
            home_room: None,
            level_wishes: Default::default(),
        },
    )
    .unwrap()
}

#[test]
fn anciens_projets_une_population_par_classe() {
    let p = new_project(
        "x".into(),
        &NewProjectInput { name: "X".into(), school_year: "2026".into(), class_counts: [1, 0, 0, 0], wednesday_afternoon_off: false },
    );
    let c = p.classes[0].id;
    assert_eq!(p.class_pops(c), vec![c], "classe non découpée = une population, même identifiant");
    assert!(p.populations.is_empty() && p.groups.is_empty());
}

#[test]
fn groupes_disjoints_simultanes_autorises() {
    let Fx { mut p, a, a1, a2, .. } = fixture();
    let (svt, tech) = (sid(&p, "SVT"), sid(&p, "TECH"));
    let g1 = group(&mut p, "5A gr1", &[a1]);
    let g2 = group(&mut p, "5A gr2", &[a2]);
    teach(&mut p, g1, svt, 60, None);
    teach(&mut p, g2, tech, 60, None);
    ops::add_lesson(&mut p, &lesson(a, Some(g1), svt, 0, h(8, 0), 60)).unwrap();
    ops::add_lesson(&mut p, &lesson(a, Some(g2), tech, 0, h(8, 0), 60)).expect("populations disjointes : pas de conflit");
    assert!(!errors(&p).contains(&codes::CHEVAUCHEMENT.to_string()));
}

#[test]
fn groupes_qui_se_recoupent_interdits() {
    let Fx { mut p, a, a1, b1, .. } = fixture();
    let (lv2, svt) = (sid(&p, "LV2"), sid(&p, "SVT"));
    // Noms différents, mais 5A-1 est dans les deux groupes : ils partagent des élèves.
    let esp = group(&mut p, "Espagnol", &[a1, b1]);
    let sc = group(&mut p, "Sciences A1", &[a1]);
    teach(&mut p, esp, lv2, 150, None);
    teach(&mut p, sc, svt, 60, None);
    ops::add_lesson(&mut p, &lesson(a, Some(esp), lv2, 1, h(9, 0), 60)).unwrap();
    let err = ops::add_lesson(&mut p, &lesson(a, Some(sc), svt, 1, h(9, 0), 60)).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
    assert!(err.message.contains("5A-1"), "{}", err.message);
}

#[test]
fn classe_entiere_contre_sous_groupe_interdit() {
    let Fx { mut p, a, a2, .. } = fixture();
    let (fra, tech) = (sid(&p, "FRA"), sid(&p, "TECH"));
    let g2 = group(&mut p, "5A gr2", &[a2]);
    teach(&mut p, g2, tech, 60, None);
    ops::add_lesson(&mut p, &lesson(a, None, fra, 0, h(10, 0), 60)).unwrap();
    let err = ops::add_lesson(&mut p, &lesson(a, Some(g2), tech, 0, h(10, 0), 60)).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
}

#[test]
fn regroupement_de_plusieurs_classes() {
    let Fx { mut p, a, b, a1, b1, b2, .. } = fixture();
    let (lv2, fra, svt) = (sid(&p, "LV2"), sid(&p, "FRA"), sid(&p, "SVT"));
    let all = group(&mut p, "Allemand", &[a1, b2]);
    let sc = group(&mut p, "Sciences B1", &[b1]);
    teach(&mut p, all, lv2, 150, None);
    teach(&mut p, sc, svt, 60, None);
    assert_eq!(p.audience_classes(Audience::Group(all)), vec![a, b]);
    ops::add_lesson(&mut p, &lesson(a, Some(all), lv2, 2, h(8, 0), 60)).unwrap();
    // 5B-1 n'est pas dans le groupe : cours simultané possible.
    ops::add_lesson(&mut p, &lesson(b, Some(sc), svt, 2, h(8, 0), 60)).unwrap();
    // La classe 5B entière contient 5B-2 : conflit.
    let err = ops::add_lesson(&mut p, &lesson(b, None, fra, 2, h(8, 0), 60)).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
    // Créneaux ouverts de toutes les classes participantes : le jour fermé est refusé.
    let mut s = p.settings.clone();
    s.days.iter_mut().find(|d| d.day == 3).unwrap().enabled = false;
    ops::set_settings(&mut p, s).unwrap();
    let err = ops::add_lesson(&mut p, &lesson(a, Some(all), lv2, 3, h(8, 0), 60)).unwrap_err();
    assert_eq!(err.code, codes::JOUR_FERME);
}

#[test]
fn volumes_eleves_et_service_professeur() {
    let Fx { mut p, a, b, a1, a2, b1, b2 } = fixture();
    let lv2 = sid(&p, "LV2");
    let t1 = teacher(&mut p, "Mme Esp", &[lv2]);
    let t2 = teacher(&mut p, "M. All", &[lv2]);
    let esp = group(&mut p, "Espagnol", &[a1, b1]);
    let all = group(&mut p, "Allemand", &[a2, b2]);
    // Remplacement explicite : la LV2 n'est plus enseignée en classe entière.
    group_ops::split_teaching(
        &mut p,
        a,
        lv2,
        0,
        &[SplitPart { group_id: esp, weekly: 150, teacher_id: Some(t1) }, SplitPart { group_id: all, weekly: 150, teacher_id: Some(t2) }],
    )
    .unwrap();
    ops::set_class_override(&mut p, b, lv2, Some(0)).unwrap();
    ops::add_lesson(&mut p, &lesson(a, Some(esp), lv2, 0, h(8, 0), 60)).unwrap();
    ops::add_lesson(&mut p, &lesson(a, Some(all), lv2, 0, h(8, 0), 60)).unwrap();
    let r = validate(&p);
    // Service : un cours commun à deux classes compte une seule fois.
    let s1 = r.teachers.iter().find(|t| t.teacher_id == t1).unwrap();
    assert_eq!(s1.assigned_weekly, 150);
    assert_eq!(s1.placed_cycle, 120);
    // Heures reçues par élève : 2h30 de LV2 par semaine pour chaque population, sans
    // additionner les deux groupes parallèles.
    for pop in [a1, a2, b1, b2] {
        let pr = r.populations.iter().find(|x| x.pop == pop).unwrap();
        let v = pr.subjects.iter().find(|s| s.subject_id == lv2).unwrap();
        assert_eq!((v.weekly_expected, v.programme, v.cycle_placed), (150, 150, 120), "{}", pr.name);
    }
    assert!(!r.issues.iter().any(|i| i.code == codes::POPULATION_VOLUME_ECART), "volumes cohérents après remplacement");
    // Volume du groupe : un seul enseignement, compté une fois.
    let g = r.groups.iter().find(|g| g.group_id == esp).unwrap();
    assert_eq!(g.subjects[0].remaining, 300 - 120);
}

#[test]
fn doublement_accidentel_signale() {
    let Fx { mut p, a1, .. } = fixture();
    let lv2 = sid(&p, "LV2");
    let esp = group(&mut p, "Espagnol", &[a1]);
    // Ajouté sans remplacer l'enseignement de la classe : 5A-1 recevrait 5h.
    teach(&mut p, esp, lv2, 150, None);
    let r = validate(&p);
    let w = r.issues.iter().find(|i| i.code == codes::POPULATION_VOLUME_ECART).expect("écart signalé");
    assert!(w.message.contains("5A-1") && w.message.contains("5h"), "{}", w.message);
    assert_eq!(w.severity, Severity::Warning);
}

#[test]
fn capacite_d_une_salle_pour_un_regroupement() {
    let Fx { mut p, a, a1, b2, .. } = fixture();
    let lv2 = sid(&p, "LV2");
    group_ops::update_population(&mut p, a1, "5A-1", Some(12)).unwrap();
    group_ops::update_population(&mut p, b2, "5B-2", Some(13)).unwrap();
    // Même population citée deux fois : comptée une seule fois.
    let all = group(&mut p, "Allemand", &[a1, b2, a1]);
    teach(&mut p, all, lv2, 150, None);
    assert_eq!(p.audience_headcount(Audience::Group(all)), Some(25));
    let small = ops::upsert_room(
        &mut p,
        Room {
            id: 0,
            name: "Petite".into(),
            short_name: "P".into(),
            kind: RoomKind::Ordinary,
            capacity: Some(24),
            active: true,
            unavailable_even: vec![],
            unavailable_odd: vec![],
        },
    )
    .unwrap();
    let big = ops::upsert_room(
        &mut p,
        Room {
            id: 0,
            name: "Grande".into(),
            short_name: "G".into(),
            kind: RoomKind::Ordinary,
            capacity: Some(25),
            active: true,
            unavailable_even: vec![],
            unavailable_odd: vec![],
        },
    )
    .unwrap();
    let mut d = lesson(a, Some(all), lv2, 0, h(8, 0), 60);
    d.room_id = Some(small);
    assert_eq!(ops::add_lesson(&mut p, &d).unwrap_err().code, codes::SALLE_CAPACITE);
    d.room_id = Some(big);
    ops::add_lesson(&mut p, &d).unwrap();
    // Effectif inconnu d'une population : capacité non bloquante (jamais 0).
    group_ops::update_population(&mut p, b2, "5B-2", None).unwrap();
    assert_eq!(p.audience_headcount(Audience::Group(all)), None);
}

#[test]
fn effectifs_coherents() {
    let mut p = new_project(
        "e".into(),
        &NewProjectInput { name: "E".into(), school_year: "2026".into(), class_counts: [1, 0, 0, 0], wednesday_afternoon_off: false },
    );
    let c = p.classes[0].id;
    ops::set_class_headcount(&mut p, c, Some(25)).unwrap();
    let err = group_ops::split_population(&mut p, c, ["6A-1".into(), "6A-2".into()], [Some(12), Some(14)]).unwrap_err();
    assert_eq!(err.code, codes::EFFECTIF_INCOHERENT);
    let [x, _y] = group_ops::split_population(&mut p, c, ["6A-1".into(), "6A-2".into()], [Some(12), None]).unwrap();
    assert_eq!(p.pop_headcount(x), Some(12));
    // Une valeur connue incohérente est refusée ; inconnue reste inconnue.
    let err = group_ops::update_population(&mut p, x, "6A-1", Some(30)).unwrap_err();
    assert_eq!(err.code, codes::EFFECTIF_INCOHERENT);
}

#[test]
fn dejeuner_et_trous_par_population() {
    let Fx { mut p, a, a1, a2, .. } = fixture();
    let (fra, svt, tech) = (sid(&p, "FRA"), sid(&p, "SVT"), sid(&p, "TECH"));
    let g1 = group(&mut p, "5A gr1", &[a1]);
    let g2 = group(&mut p, "5A gr2", &[a2]);
    teach(&mut p, g1, svt, 90, None);
    teach(&mut p, g2, tech, 90, None);
    // Lundi : classe entière 8h–9h et 10h–11h ; gr1 9h–10h (5A-2 a un trou de 9h à 10h).
    ops::add_lesson(&mut p, &lesson(a, None, fra, 0, h(8, 0), 60)).unwrap();
    ops::add_lesson(&mut p, &lesson(a, Some(g1), svt, 0, h(9, 0), 60)).unwrap();
    ops::add_lesson(&mut p, &lesson(a, None, fra, 0, h(10, 0), 60)).unwrap();
    let r = validate(&p);
    let gaps: Vec<&edt_core::Issue> = r.issues.iter().filter(|i| i.code == codes::PREF_TROUS).collect();
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(gaps[0].message.starts_with("5A-2"), "{}", gaps[0].message);
    // Mardi : classe entière 11h–12h ; gr1 12h–13h (5A-1 n'a plus 1h30 de pause) ; gr2
    // 13h30–14h30 (5A-2 garde 12h–13h30). L'union des cours de la vue classe ne laisserait
    // aucune pause : le calcul se fait par population.
    ops::add_lesson(&mut p, &lesson(a, None, fra, 1, h(11, 0), 60)).unwrap();
    ops::add_lesson(&mut p, &lesson(a, Some(g2), tech, 1, h(13, 30), 60)).unwrap();
    let err = ops::add_lesson(&mut p, &lesson(a, Some(g1), svt, 1, h(12, 0), 60)).unwrap_err();
    assert_eq!(err.code, codes::PAUSE_DEJEUNER);
    assert!(err.message.starts_with("Modification refusée : 5A-1 :"), "{}", err.message);
    assert!(errors(&p).is_empty());
}

#[test]
fn alignement_valide_et_contradictions_expliquees() {
    let Fx { mut p, a1, a2, a, .. } = fixture();
    let (svt, tech) = (sid(&p, "SVT"), sid(&p, "TECH"));
    let t = teacher(&mut p, "M. Sci", &[svt, tech]);
    let g1 = group(&mut p, "5A gr1", &[a1]);
    let g2 = group(&mut p, "5A gr2", &[a2]);
    teach(&mut p, g1, svt, 90, Some(t));
    teach(&mut p, g2, tech, 90, Some(t));
    let mut al = Alignment {
        id: 0,
        name: "Sciences/Techno".into(),
        members: vec![
            TeachingRef { audience: Audience::Group(g1), subject_id: svt },
            TeachingRef { audience: Audience::Group(g2), subject_id: tech },
        ],
        duration: 60,
        weeks: WeekPattern::Both,
        sessions: 1,
    };
    let err = group_ops::upsert_alignment(&mut p, al.clone()).unwrap_err();
    assert_eq!(err.code, codes::ALIGNEMENT_CONTRADICTOIRE);
    assert!(err.message.contains("même professeur") && err.message.contains("M. Sci"), "{}", err.message);
    // Professeur distinct : valide.
    let t2 = teacher(&mut p, "Mme Tec", &[tech]);
    teach(&mut p, g2, tech, 90, Some(t2));
    // Membre recoupant un autre (classe entière contre son sous-groupe) : refusé.
    let mut bad = al.clone();
    bad.members.push(TeachingRef { audience: Audience::Class(a), subject_id: sid(&p, "FRA") });
    let err = group_ops::upsert_alignment(&mut p, bad).unwrap_err();
    assert!(err.message.contains("élèves en commun"), "{}", err.message);
    // Volume insuffisant (2 séances hebdomadaires de 1h = 4h sur le cycle > 3h).
    al.sessions = 2;
    let err = group_ops::upsert_alignment(&mut p, al.clone()).unwrap_err();
    assert!(err.message.contains("alignées sur le cycle"), "{}", err.message);
    // Durée non autorisée.
    al.sessions = 1;
    al.duration = 30;
    let err = group_ops::upsert_alignment(&mut p, al.clone()).unwrap_err();
    assert!(err.message.contains("n'est pas autorisée"), "{}", err.message);
    al.duration = 60;
    let id = group_ops::upsert_alignment(&mut p, al).unwrap();
    // Séance alignée incomplète : signalée comme incomplétude, pas comme erreur.
    assert!(validate(&p).issues.iter().any(|i| i.code == codes::ALIGNEMENT_INCOMPLET && i.severity == Severity::Incomplete));
    let ids = group_ops::add_aligned_session(&mut p, id, 0, h(8, 0), false, &[]).unwrap();
    assert_eq!(ids.len(), 2);
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert!(!validate(&p).issues.iter().any(|i| i.code.starts_with("ALIGNEMENT_")));
    // La composition d'un groupe n'impose pas d'alignement : un cours de groupe seul
    // reste possible.
    let mut solo = lesson(a, Some(g1), svt, 1, h(8, 0), 60);
    solo.weeks = WeekPattern::Even;
    ops::add_lesson(&mut p, &solo).unwrap();
}

#[test]
fn deplacement_atomique_d_un_alignement() {
    let Fx { mut p, a, a1, a2, .. } = fixture();
    let (svt, tech, fra) = (sid(&p, "SVT"), sid(&p, "TECH"), sid(&p, "FRA"));
    let g1 = group(&mut p, "5A gr1", &[a1]);
    let g2 = group(&mut p, "5A gr2", &[a2]);
    teach(&mut p, g1, svt, 90, None);
    teach(&mut p, g2, tech, 90, None);
    let id = group_ops::upsert_alignment(
        &mut p,
        Alignment {
            id: 0,
            name: "Dédoublement".into(),
            members: vec![
                TeachingRef { audience: Audience::Group(g1), subject_id: svt },
                TeachingRef { audience: Audience::Group(g2), subject_id: tech },
            ],
            duration: 60,
            weeks: WeekPattern::Both,
            sessions: 1,
        },
    )
    .unwrap();
    let ids = group_ops::add_aligned_session(&mut p, id, 0, h(8, 0), false, &[]).unwrap();
    // Déplacer un cours déplace toute la séance.
    ops::move_lesson(&mut p, ids[0], 1, h(9, 0), None).unwrap();
    for &i in &ids {
        let l = p.lesson(i).unwrap();
        assert_eq!((l.day, l.start), (1, h(9, 0)));
    }
    // Déplacement impossible pour l'un des cours (classe entière déjà en cours) : refusé,
    // aucun cours n'a bougé.
    ops::add_lesson(&mut p, &lesson(a, None, fra, 2, h(10, 0), 60)).unwrap();
    let err = ops::move_lesson(&mut p, ids[1], 2, h(10, 0), None).unwrap_err();
    assert_eq!(err.code, codes::CHEVAUCHEMENT);
    assert!(err.message.contains("Séance alignée non déplacée"), "{}", err.message);
    for &i in &ids {
        let l = p.lesson(i).unwrap();
        assert_eq!((l.day, l.start), (1, h(9, 0)));
    }
    // Durée d'un seul cours : refusée (fixée par l'alignement).
    let l = p.lesson(ids[0]).unwrap().clone();
    let mut d = lesson(l.class_id, l.group_id, l.subject_id, l.day, l.start, 90);
    d.weeks = l.weeks;
    assert_eq!(ops::update_lesson(&mut p, ids[0], &d).unwrap_err().code, codes::ALIGNEMENT_ROMPU);
    // Verrou et suppression : toute la séance.
    ops::set_locked(&mut p, ids[0], true).unwrap();
    assert!(ids.iter().all(|&i| p.lesson(i).unwrap().locked));
    assert_eq!(ops::move_lesson(&mut p, ids[1], 3, h(8, 0), None).unwrap_err().code, codes::COURS_VERROUILLE);
    ops::set_locked(&mut p, ids[1], false).unwrap();
    ops::delete_lesson(&mut p, ids[1]).unwrap();
    assert!(ids.iter().all(|&i| p.lesson(i).is_none()));
}

#[test]
fn renommage_et_suppression_d_un_groupe() {
    let Fx { mut p, a, a1, .. } = fixture();
    let svt = sid(&p, "SVT");
    let fra = sid(&p, "FRA");
    let g = group(&mut p, "5A gr1", &[a1]);
    teach(&mut p, g, svt, 60, None);
    let l = ops::add_lesson(&mut p, &lesson(a, Some(g), svt, 0, h(8, 0), 60)).unwrap();
    let keep = ops::add_lesson(&mut p, &lesson(a, None, fra, 0, h(9, 0), 60)).unwrap();
    group_ops::upsert_group(&mut p, &GroupDraft { id: g, name: "Sciences A".into(), short_name: "SciA".into(), population_ids: vec![a1] })
        .unwrap();
    assert_eq!(p.lesson(l).unwrap().group_id, Some(g), "référence conservée après renommage");
    let err = group_ops::delete_group(&mut p, g, false).unwrap_err();
    assert_eq!(err.code, codes::CONFIRMATION_REQUISE);
    assert!(err.message.contains("SVT") && err.message.contains("1 cours"), "{}", err.message);
    assert!(p.lesson(l).is_some(), "rien n'est supprimé avant confirmation");
    group_ops::delete_group(&mut p, g, true).unwrap();
    assert!(p.lesson(l).is_none() && p.lesson(keep).is_some());
}

#[test]
fn decoupage_sans_perte_de_cours() {
    let mut p = new_project(
        "d".into(),
        &NewProjectInput { name: "D".into(), school_year: "2026".into(), class_counts: [0, 1, 0, 0], wednesday_afternoon_off: false },
    );
    let c = p.classes[0].id;
    let fra = sid(&p, "FRA");
    ops::add_lesson(&mut p, &lesson(c, None, fra, 0, h(8, 0), 60)).unwrap();
    let before = p.lessons.clone();
    let [g1, g2] =
        group_ops::split_class_in_two(&mut p, c, ["5A gr1".into(), "5A gr2".into()], ["G1".into(), "G2".into()], [None, None]).unwrap();
    assert_eq!(p.lessons, before, "les cours de la classe entière restent en place");
    assert_eq!(p.class_pops(c).len(), 2);
    assert!(p.group(g1).is_some() && p.group(g2).is_some());
    // Un groupe citant la classe entière suit le découpage d'une de ses populations.
    let pops = p.class_pops(c);
    let g = group(&mut p, "Toute la classe", &[c]);
    assert_eq!(p.audience_pops(Audience::Group(g)), pops);
    let [x, y] = group_ops::split_population(&mut p, pops[0], ["5A-1a".into(), "5A-1b".into()], [None, None]).unwrap();
    let after = p.audience_pops(Audience::Group(g1));
    assert!(after.contains(&x) && after.contains(&y), "le groupe garde les mêmes élèves");
}

// ---------------------------------------------------------------- V2.3.1

fn room_k(p: &mut Project, name: &str, kind: RoomKind, capacity: Option<u32>) -> u32 {
    ops::upsert_room(
        p,
        Room {
            id: 0,
            name: name.into(),
            short_name: name.into(),
            kind,
            capacity,
            active: true,
            unavailable_even: vec![],
            unavailable_odd: vec![],
        },
    )
    .unwrap()
}

#[test]
fn salles_autorisees_d_un_groupe_expliquees_et_appliquees() {
    let Fx { mut p, a, a1, .. } = fixture();
    let svt = sid(&p, "SVT");
    ops::set_subject_room_kinds(&mut p, svt, vec![RoomKind::Science]).unwrap();
    group_ops::update_population(&mut p, a1, "5A-1", Some(14)).unwrap();
    let g = group(&mut p, "5A gr1", &[a1]);
    teach(&mut p, g, svt, 60, None);
    let lab = room_k(&mut p, "Labo", RoomKind::Science, Some(16));
    let small = room_k(&mut p, "Petit labo", RoomKind::Science, Some(10));
    let ordinary = room_k(&mut p, "S1", RoomKind::Ordinary, Some(30));
    let opts = edt_core::rooms::teaching_room_options(&p, Audience::Group(g), svt);
    let of = |id: u32| opts.iter().find(|o| o.room_id == id).unwrap().clone();
    assert!(of(lab).ok);
    assert!(of(small).reasons.iter().any(|r| r.contains("10 places pour 14 élèves")), "{:?}", of(small));
    assert!(of(ordinary).reasons.iter().any(|r| r.contains("ordinaire")), "{:?}", of(ordinary));
    // Restriction au labo ; un cours placé ailleurs serait refusé ; vide = aucune restriction.
    group_ops::set_group_allowed_rooms(&mut p, g, svt, vec![lab]).unwrap();
    assert_eq!(p.group(g).unwrap().teachings[&svt].allowed_rooms, vec![lab]);
    let mut d = lesson(a, Some(g), svt, 0, h(8, 0), 60);
    d.room_id = Some(small);
    assert!(ops::add_lesson(&mut p, &d).is_err());
    d.room_id = Some(lab);
    ops::add_lesson(&mut p, &d).unwrap();
    // Restreindre à une autre salle alors qu'un cours occupe le labo : refusé, expliqué.
    let other = room_k(&mut p, "Labo 2", RoomKind::Science, Some(20));
    let err = group_ops::set_group_allowed_rooms(&mut p, g, svt, vec![other]).unwrap_err();
    assert_eq!(err.code, codes::SALLE_NON_AUTORISEE, "{}", err.message);
    group_ops::set_group_allowed_rooms(&mut p, g, svt, vec![]).unwrap();
    assert!(p.group(g).unwrap().teachings[&svt].allowed_rooms.is_empty());
}

#[test]
fn seance_alignee_avec_salles_atomique_et_apercue() {
    let Fx { mut p, a, a1, a2, .. } = fixture();
    let (svt, tech, fra) = (sid(&p, "SVT"), sid(&p, "TECH"), sid(&p, "FRA"));
    let g1 = group(&mut p, "5A gr1", &[a1]);
    let g2 = group(&mut p, "5A gr2", &[a2]);
    teach(&mut p, g1, svt, 90, None);
    teach(&mut p, g2, tech, 90, None);
    let r1 = room_k(&mut p, "R1", RoomKind::Ordinary, None);
    let r2 = room_k(&mut p, "R2", RoomKind::Ordinary, None);
    let id = group_ops::upsert_alignment(
        &mut p,
        Alignment {
            id: 0,
            name: "Dédoublement".into(),
            members: vec![
                TeachingRef { audience: Audience::Group(g1), subject_id: svt },
                TeachingRef { audience: Audience::Group(g2), subject_id: tech },
            ],
            duration: 60,
            weeks: WeekPattern::Both,
            sessions: 1,
        },
    )
    .unwrap();
    // Aperçu : groupes, matières, salles possibles, durée, semaines ; essai réel.
    let pv = group_ops::preview_aligned_session(&p, id, 0, h(9, 0), &[Some(r1), Some(r1)]).unwrap();
    assert_eq!(pv.members.len(), 2);
    assert_eq!((pv.members[0].audience_name.as_str(), pv.members[1].subject_name.as_str()), ("5A gr1", "Technologie"));
    assert_eq!((pv.duration, pv.weeks), (60, WeekPattern::Both));
    assert!(pv.members[0].room_options.iter().any(|o| o.room_id == r1 && o.ok));
    let refusal = pv.refusal.expect("même salle pour deux cours simultanés");
    assert!(refusal.contains("R1"), "{refusal}");
    // Atomique : refusée, aucun cours créé.
    let before = p.lessons.len();
    assert!(group_ops::add_aligned_session(&mut p, id, 0, h(9, 0), false, &[Some(r1), Some(r1)]).is_err());
    assert_eq!(p.lessons.len(), before);
    // Un cours verrouillé de la classe entière occupe le créneau : refusée aussi.
    let l = ops::add_lesson(&mut p, &lesson(a, None, fra, 0, h(10, 0), 60)).unwrap();
    ops::set_locked(&mut p, l, true).unwrap();
    assert!(group_ops::preview_aligned_session(&p, id, 0, h(10, 0), &[]).unwrap().refusal.is_some());
    assert!(group_ops::add_aligned_session(&mut p, id, 0, h(10, 0), false, &[]).is_err());
    assert_eq!(p.lessons.len(), before + 1);
    // Salles distinctes : acceptée, chaque cours a sa salle.
    assert!(group_ops::preview_aligned_session(&p, id, 0, h(9, 0), &[Some(r1), Some(r2)]).unwrap().refusal.is_none());
    let ids = group_ops::add_aligned_session(&mut p, id, 0, h(9, 0), false, &[Some(r1), Some(r2)]).unwrap();
    let rooms: Vec<Option<u32>> = ids.iter().map(|&i| p.lesson(i).unwrap().room_id).collect();
    assert_eq!(rooms, vec![Some(r1), Some(r2)]);
}
