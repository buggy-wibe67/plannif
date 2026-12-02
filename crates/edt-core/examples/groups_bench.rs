//! Mesures de la génération avec groupes, dédoublements et alignements (V2.3).
//! `cargo run --release -p edt-core --example groups_bench -- [limite_ms]`
//!
//! Jeux reproductibles `groups_project(paires)` : paires de classes de 5e découpées en
//! demi-groupes, dédoublement sciences / technologie aligné (2 alignements par classe),
//! barrette de LV2 commune à chaque paire, professeurs et salles partagés, mode avec
//! professeurs et avec salles. Une ligne sans amélioration (effort 0) puis une ligne
//! avec l'amélioration par défaut.
use std::time::Instant;

use edt_core::defaults::groups_project;
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest};
use edt_core::metrics::quality;
use edt_core::validate::validate;

fn main() {
    let limit: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(30_000);
    println!("Limite : {limit} ms\n");
    println!("| Jeu | Classes | Groupes | Alignements | Amélioration | Résultat | 1re solution (ms) | Total (ms) | Erreurs | Incomplets | Score |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    for pairs in [1u32, 2, 4, 8] {
        let p = groups_project(format!("groupes-{}", 2 * pairs), pairs);
        for effort in [Some(0u64), None] {
            let t = Instant::now();
            let r = generate(
                &p,
                &GenerationRequest {
                    class_ids: None,
                    time_limit_ms: limit,
                    mode: GenerationMode::WithTeachers,
                    optimization_effort: effort,
                    ..Default::default()
                },
                &GenerationControl::default(),
            );
            let ms = t.elapsed().as_millis();
            let mut q = p.clone();
            if let Some(prop) = &r.proposal {
                q.lessons = prop.lessons.clone();
            }
            let rep = validate(&q);
            println!(
                "| groupes-{} | {} | {} | {} | {} | {:?} | {} | {ms} | {} | {} | {} |",
                2 * pairs,
                p.classes.len(),
                p.groups.len(),
                p.alignments.len(),
                if effort == Some(0) { "non" } else { "oui" },
                r.outcome,
                r.first_complete_ms.map(|x| x.to_string()).unwrap_or_else(|| "—".into()),
                rep.error_count,
                rep.incomplete_count,
                quality(&q).score
            );
        }
    }
}
