//! Affiche l'emploi du temps généré pour le projet de démonstration et ses avertissements.
//!
//! `cargo run --release -p edt-core --example inspect`
use edt_core::defaults::{demo_input, new_project};
use edt_core::generator::{generate, GenerationControl, GenerationRequest};
use edt_core::time::{day_name, fmt_range};
use edt_core::validate::validate;

fn main() {
    let mut p = new_project("demo".into(), &demo_input());
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 10_000, mode: Default::default(), ..Default::default() },
        &GenerationControl::default(),
    );
    println!("{:?} — {}", r.outcome, r.message);
    if let Some(prop) = r.proposal {
        p.lessons = prop.lessons;
    }
    let class = &p.classes[0];
    println!("\nClasse {}", class.name);
    for l in p.lessons.iter().filter(|l| l.class_id == class.id) {
        let s = p.subject(l.subject_id).unwrap();
        println!("  {:9} {} {:5} {:?}", day_name(l.day), fmt_range(l.start, l.end()), s.short_name, l.weeks);
    }
    let rep = validate(&p);
    println!("\nStatut {:?}, pénalité {}", rep.status, rep.preference_penalty);
    for i in &rep.issues {
        println!("  [{:?}] {} {}", i.severity, i.code, i.message);
    }
}
