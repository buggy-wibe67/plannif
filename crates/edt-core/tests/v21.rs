//! V2.1 : génération partielle par composantes, amélioration des préférences, délais.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use edt_core::benchsets::bench_set;
use edt_core::defaults::{demo_staffing, new_project, NewProjectInput};
use edt_core::generator::{generate, ClassStatus, GenerationControl, GenerationMode, GenerationRequest, GenerationResult, Outcome};
use edt_core::issues::codes;
use edt_core::metrics::quality;
use edt_core::model::*;
use edt_core::optimize::OptStop;
use edt_core::validate::{check_locked_preserved, validate, PlanningStatus};

fn req(ms: u64, allow_partial: bool, effort: Option<u64>) -> GenerationRequest {
    GenerationRequest { class_ids: None, time_limit_ms: ms, mode: GenerationMode::WithTeachers, allow_partial, optimization_effort: effort }
}

fn apply(p: &Project, r: &GenerationResult) -> Project {
    let prop = r.proposal.as_ref().expect("proposition attendue");
    let mut q = p.clone();
    q.lessons = prop.lessons.clone();
    q.next_id = prop.next_id.max(q.next_id);
    q
}

#[test]
fn professeur_surcharge_bloque_seulement_sa_composante() {
    let p = bench_set("impossible-16").unwrap().project;
    // Sans génération partielle explicite : rien n'est proposé, mais la cause est précise.
    let r = generate(&p, &req(20_000, false, Some(500)), &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Infeasible, "{}", r.message);
    assert!(r.proposal.is_none());
    assert!(r.partial_available, "les classes de 6e et 5e restent générables");
    assert_eq!(r.excluded.len(), 1);
    let g = &r.excluded[0];
    assert_eq!(g.class_ids.len(), 8);
    assert!(g.class_names.iter().all(|n| n.starts_with('4') || n.starts_with('3')), "{:?}", g.class_names);
    assert_eq!(g.teacher_ids.len(), 1);
    let cap = &r.capacity[0];
    // Les classes du professeur sont citées ; la composante compte aussi les classes
    // liées par les autres professeurs de l'équipe.
    assert!(r.precheck.iter().any(|i| i.code == codes::CAPACITE_PROFESSEUR && i.class_ids.len() == cap.teachings.len()));
    assert_eq!(cap.teacher_id, g.teacher_ids[0]);
    assert!(cap.needed_minutes > cap.available_minutes);
    assert_eq!(cap.available_minutes, 2 * 4 * 60, "lundi matin, deux semaines");
    assert!(!cap.teachings.is_empty() && cap.teachings.iter().all(|t| g.class_ids.contains(&t.class_id)));
    assert!(r.classes.iter().filter(|c| c.status == ClassStatus::NotSearched).count() == 8);

    // Génération partielle demandée.
    let r = generate(&p, &req(20_000, true, Some(500)), &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Partial, "{}", r.message);
    assert!(!r.proposal_complete);
    assert!(r.message.contains("Ce n'est pas une solution complète"));
    assert!(r.message.contains("conservé"));
    let excluded: Vec<u32> = r.excluded[0].class_ids.clone();
    assert!(r.classes.iter().filter(|c| excluded.contains(&c.class_id)).all(|c| c.status == ClassStatus::Excluded));
    assert!(r.classes.iter().filter(|c| !excluded.contains(&c.class_id)).all(|c| c.status == ClassStatus::Complete));
    let q = apply(&p, &r);
    // Classes exclues : planning actuel conservé à l'identique.
    let keep = |x: &Project| -> Vec<Lesson> { x.lessons.iter().filter(|l| excluded.contains(&l.class_id)).cloned().collect() };
    assert_eq!(keep(&q), keep(&p));
    assert!(check_locked_preserved(&p, &q).is_empty());
    let rep = validate(&q);
    assert_eq!(rep.error_count, 0);
    for c in p.classes.iter().filter(|c| !excluded.contains(&c.id)) {
        assert_eq!(rep.class(c.id).unwrap().status, PlanningStatus::Complete);
    }
    let cmp = r.comparison.as_ref().unwrap();
    assert!(cmp.proposed.remaining_minutes > 0, "les heures des classes exclues restent non placées");
    assert!(cmp.proposed.placed_minutes > cmp.current.placed_minutes);
}

#[test]
fn capacite_juste_suffisante_n_est_pas_une_impossibilite() {
    // Professeur d'EPS disponible exactement le volume à assurer : ce n'est pas une preuve
    // d'impossibilité, la génération doit aboutir.
    let mut p = new_project(
        "x".into(),
        &NewProjectInput { name: "X".into(), school_year: "2026".into(), class_counts: [1, 0, 0, 0], wednesday_afternoon_off: true },
    );
    demo_staffing(&mut p, 18 * 60);
    let eps = p.subjects.iter().find(|s| s.short_name == "EPS").unwrap().id;
    let tid = p.classes[0].assignments[&eps];
    let t = p.teachers.iter_mut().find(|t| t.id == tid).unwrap();
    let mut off = vec![];
    for d in 0u8..5 {
        for start in (8 * 60..17 * 60).step_by(30) {
            let free = (d == 1 || d == 3) && (13 * 60 + 30..15 * 60 + 30).contains(&start);
            if !free {
                off.push(SlotPos { day: d, start });
            }
        }
    }
    t.unavailable_even = off.clone();
    t.unavailable_odd = off;
    let r = generate(&p, &req(20_000, false, Some(500)), &GenerationControl::default());
    assert!(r.capacity.is_empty());
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
}

#[test]
fn amelioration_conserve_la_meilleure_solution_et_le_score_affiche() {
    let p = bench_set("specialises-4").unwrap().project;
    let plain = generate(&p, &req(20_000, false, Some(0)), &GenerationControl::default());
    assert_eq!(plain.outcome, Outcome::Complete);
    assert!(plain.optimization.is_none());
    let plain_score = quality(&apply(&p, &plain)).score;
    let r = generate(&p, &req(20_000, false, Some(5_000)), &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let opt = r.optimization.as_ref().unwrap();
    assert_eq!(opt.stop, OptStop::Budget);
    assert!(!opt.reverted);
    // Une seule composante : le score interne est exactement celui des indicateurs.
    assert_eq!(opt.initial_score, plain_score, "même première solution (recherche déterministe)");
    let q = apply(&p, &r);
    assert_eq!(opt.final_score, quality(&q).score);
    assert!(opt.final_score < opt.initial_score);
    assert_eq!(r.comparison.as_ref().unwrap().proposed.metrics.score, opt.final_score);
    // Toujours une solution complète valide, verrous respectés.
    let rep = validate(&q);
    assert_eq!(rep.status, PlanningStatus::Complete, "{:?}", rep.errors().collect::<Vec<_>>());
    assert!(check_locked_preserved(&p, &q).is_empty());
    assert!(r.message.contains("pas une preuve d'optimalité"));
    // Reproductible : même graine, même budget, même résultat.
    let r2 = generate(&p, &req(20_000, false, Some(5_000)), &GenerationControl::default());
    assert_eq!(r2.proposal.unwrap().lessons, r.proposal.unwrap().lessons);
}

#[test]
fn verrous_respectes_par_l_amelioration() {
    let p = bench_set("specialises-16").unwrap().project;
    let r = generate(&p, &req(30_000, false, Some(3_000)), &GenerationControl::default());
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let q = apply(&p, &r);
    assert!(check_locked_preserved(&p, &q).is_empty());
    for l in p.lessons.iter().filter(|l| l.locked) {
        assert_eq!(q.lesson(l.id), Some(l));
    }
    let rep = validate(&q);
    assert_eq!(rep.status, PlanningStatus::Complete);
    assert!(rep.teachers_ready);
    // Contraintes du profil initial, après amélioration.
    assert!(q.lessons.iter().all(|l| l.start >= 8 * 60 && l.end() <= 17 * 60), "cours entre 08h00 et 17h00");
    assert!(q.lessons.iter().filter(|l| l.duration == 90).all(|l| l.end() == 11 * 60 + 30), "séances de 90 min terminant à 11h30");
    assert!(q.lessons.iter().filter(|l| l.day == 2).all(|l| l.end() <= 12 * 60), "mercredi après-midi fermé");
    assert!(q.lessons.iter().any(|l| l.weeks != WeekPattern::Both), "semaines paires / impaires utilisées");
    assert!(rep.lunches.iter().all(|b| b.end - b.start >= 90 && b.start >= 11 * 60 && b.end <= 13 * 60 + 30));
}

#[test]
fn limite_de_temps_pendant_l_amelioration() {
    let p = bench_set("specialises-4").unwrap().project;
    let t = Instant::now();
    let r = generate(&p, &req(1_500, false, Some(100_000_000)), &GenerationControl::default());
    let elapsed = t.elapsed();
    assert!(elapsed < Duration::from_millis(3_000), "la limite couvre recherche et amélioration ({elapsed:?})");
    assert_eq!(r.outcome, Outcome::Complete, "une solution complète valide reste une solution complète");
    assert_eq!(r.optimization.as_ref().unwrap().stop, OptStop::TimeLimit);
    assert!(r.message.contains("interrompue par la limite de temps"));
    assert_eq!(validate(&apply(&p, &r)).status, PlanningStatus::Complete);
}

#[test]
fn annulation_pendant_l_amelioration_garde_la_meilleure_proposition() {
    let p = bench_set("specialises-4").unwrap().project;
    let ctrl = GenerationControl::default();
    let r = std::thread::scope(|s| {
        let h = s.spawn(|| generate(&p, &req(60_000, false, Some(100_000_000)), &ctrl));
        let t = Instant::now();
        while ctrl.progress.phase.load(Ordering::Relaxed) == 0 && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(200));
        ctrl.cancel();
        h.join().unwrap()
    });
    assert_eq!(r.outcome, Outcome::Cancelled, "{}", r.message);
    assert!(r.proposal.is_some(), "meilleure proposition consultable");
    assert!(r.proposal_complete);
    assert_eq!(r.optimization.as_ref().unwrap().stop, OptStop::Cancelled);
    let q = apply(&p, &r);
    assert_eq!(validate(&q).status, PlanningStatus::Complete);
    assert!(check_locked_preserved(&p, &q).is_empty());
}
