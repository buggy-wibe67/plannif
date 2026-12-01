//! Mesure des performances du générateur.
//!
//! `cargo run --release -p edt-core --example bench`

use std::time::Instant;

use edt_core::defaults::{new_project, NewProjectInput};
use edt_core::generator::{generate, GenerationControl, GenerationRequest};
use edt_core::validate::validate;

fn main() {
    let configs: [(&str, [u32; 4], bool); 6] = [
        ("1 classe par niveau, mercredi après-midi libre", [1, 1, 1, 1], true),
        ("1 classe par niveau, mercredi entier", [1, 1, 1, 1], false),
        ("4 classes par niveau", [4, 4, 4, 4], true),
        ("6 classes par niveau", [6, 6, 6, 6], true),
        ("8 classes par niveau", [8, 8, 8, 8], true),
        ("10 classes par niveau", [10, 10, 10, 10], true),
    ];
    println!("| Configuration | Classes | Résultat | Temps (ms) | Nœuds | Pénalité préférences | Avertissements |");
    println!("|---|---|---|---|---|---|---|");
    for (label, counts, wed) in configs {
        let p = new_project(
            "bench".into(),
            &NewProjectInput { name: "Bench".into(), school_year: "2026-2027".into(), class_counts: counts, wednesday_afternoon_off: wed },
        );
        let t = Instant::now();
        let r = generate(&p, &GenerationRequest { class_ids: None, time_limit_ms: 60_000 }, &GenerationControl::default());
        let ms = t.elapsed().as_millis();
        let (penalty, warnings) = match &r.proposal {
            Some(prop) => {
                let mut q = p.clone();
                q.lessons = prop.lessons.clone();
                let rep = validate(&q);
                (rep.preference_penalty, rep.warning_count)
            }
            None => (0, 0),
        };
        println!("| {label} | {} | {:?} | {ms} | {} | {penalty} | {warnings} |", p.classes.len(), r.outcome, r.nodes);
    }
}
