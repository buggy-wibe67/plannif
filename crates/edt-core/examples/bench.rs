//! Mesure des performances du générateur.
//!
//! `cargo run --release -p edt-core --example bench`

use std::time::Instant;

use edt_core::defaults::{demo_staffing, new_project, NewProjectInput};
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest};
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
    let limit_ms: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(60_000);
    println!("Limite de temps : {limit_ms} ms\n");
    println!("| Mode | Configuration | Classes | Professeurs | Résultat | Temps (ms) | Nœuds | Pénalité | Avertissements |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for (mode, unavailable) in
        [(GenerationMode::ClassesOnly, false), (GenerationMode::WithTeachers, false), (GenerationMode::WithTeachers, true)]
    {
        for (label, counts, wed) in configs {
            let mut p = new_project(
                "bench".into(),
                &NewProjectInput {
                    name: "Bench".into(),
                    school_year: "2026-2027".into(),
                    class_counts: counts,
                    wednesday_afternoon_off: wed,
                },
            );
            // Service maximal de 18h par professeur et par matière (affectation de démonstration).
            demo_staffing(&mut p, 18 * 60);
            if unavailable {
                // Chaque professeur est indisponible une demi-journée (toutes les semaines).
                for (i, t) in p.teachers.iter_mut().enumerate() {
                    let day = [0u8, 1, 3, 4][i % 4];
                    let (from, to) = if i % 2 == 0 { (8 * 60, 12 * 60) } else { (13 * 60 + 30, 17 * 60) };
                    let slots: Vec<_> = (from..to).step_by(30).map(|start| edt_core::model::SlotPos { day, start }).collect();
                    t.unavailable_even = slots.clone();
                    t.unavailable_odd = slots;
                }
            }
            let t = Instant::now();
            let r = generate(
                &p,
                &GenerationRequest { class_ids: None, time_limit_ms: limit_ms, mode, ..Default::default() },
                &GenerationControl::default(),
            );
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
            let m = match (mode, unavailable) {
                (GenerationMode::ClassesOnly, _) => "classes seules",
                (_, false) => "avec professeurs",
                (_, true) => "avec professeurs + 1 demi-journée indisponible",
            };
            println!(
                "| {m} | {label} | {} | {} | {:?} | {ms} | {} | {penalty} | {warnings} |",
                p.classes.len(),
                p.teachers.len(),
                r.outcome,
                r.nodes
            );
        }
    }
}
