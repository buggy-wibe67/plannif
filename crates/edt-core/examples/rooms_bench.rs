//! Mesures de la génération avec salles (V2.2).
//! `cargo run --release -p edt-core --example rooms_bench -- [limite_ms]`
use std::time::Instant;

use edt_core::defaults::rooms_project;
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest};
use edt_core::metrics::quality;
use edt_core::validate::validate;

fn main() {
    let limit: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(30_000);
    println!("Limite : {limit} ms\n");
    println!("| Jeu | Classes | Salles | Résultat | 1re solution (ms) | Total (ms) | Cours sans salle | Erreurs | Score |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for per_level in [2u32, 4, 6] {
        let p = rooms_project(format!("salles-{}", 4 * per_level), per_level);
        let t = Instant::now();
        let r = generate(
            &p,
            &GenerationRequest { class_ids: None, time_limit_ms: limit, mode: GenerationMode::WithTeachers, ..Default::default() },
            &GenerationControl::default(),
        );
        let ms = t.elapsed().as_millis();
        let mut q = p.clone();
        if let Some(prop) = &r.proposal {
            q.lessons = prop.lessons.clone();
        }
        let rep = validate(&q);
        println!(
            "| salles-{} | {} | {} | {:?} | {} | {ms} | {} | {} | {} |",
            4 * per_level,
            p.classes.len(),
            p.rooms.len(),
            r.outcome,
            r.first_complete_ms.map(|x| x.to_string()).unwrap_or_else(|| "—".into()),
            if r.proposal.is_some() { q.lessons.iter().filter(|l| l.room_id.is_none()).count().to_string() } else { "—".into() },
            rep.error_count,
            quality(&q).score
        );
    }
}
