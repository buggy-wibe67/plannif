//! Mesure de la qualité des emplois du temps générés sur les jeux reproductibles
//! (`edt_core::benchsets`), en mode « avec professeurs ».
//!
//! ```bash
//! cargo run --release -p edt-core --example quality -- [limite_ms] [jeu…]
//! cargo run --release -p edt-core --example quality -- --export bench/datasets
//! cargo run --release -p edt-core --example quality -- --evaluate bench/results/avant-propositions
//! ```
//!
//! - `EDT_EFFORT` : effort d'amélioration (itérations par séance) ;
//! - `EDT_QUALITY_JSON` : fichier où écrire le détail JSON ;
//! - `--evaluate DIR` : recalcule les indicateurs actuels de propositions enregistrées
//!   (fichiers `<jeu>.json` : `lessons`, `outcome`, `first_complete_ms`, `total_ms`),
//!   pour comparer des versions du générateur avec les mêmes définitions.

use std::time::Instant;

use edt_core::benchsets::{bench_set, NAMES};
use edt_core::format::export_json;
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest};
use edt_core::metrics::quality;
use edt_core::model::{Lesson, Project};
use edt_core::validate::validate;
use serde_json::{json, Value};

fn header() {
    println!(
        "| Jeu | Classes | Profs | Résultat | 1re solution (ms) | Total (ms) | Non placé | Trous classes (nb / min) | Trous profs (nb / min) | Amplitude classes moy. / max | Amplitude profs moy. | Écart jours (min) | Écart semaines (min) | Même matière même jour | Fractionnements | Journées étalées | Score | Pénalité validateur |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
}

/// Affiche une ligne et renvoie le détail JSON.
fn row(label: &str, p: &Project, q: &Project, outcome: &Value, first: Option<u64>, total_ms: u64) -> Value {
    let m = quality(q);
    let rep = validate(q);
    println!(
        "| {label} | {} | {} | {} | {} | {total_ms} | {} min | {} / {} | {} / {} | {} / {} | {} | {} | {} | {} | {} | {} | {} | {} |",
        p.classes.len(),
        p.teachers.len(),
        outcome.as_str().unwrap_or("?"),
        first.map(|x| x.to_string()).unwrap_or_else(|| "—".into()),
        m.remaining_minutes,
        m.class_gaps.count,
        m.class_gaps.minutes,
        m.teacher_gaps.count,
        m.teacher_gaps.minutes,
        m.class_amplitude.average_minutes,
        m.class_amplitude.max_minutes,
        m.teacher_amplitude.average_minutes,
        m.day_imbalance_minutes,
        m.week_imbalance_minutes,
        m.same_day_repeats,
        m.extra_sessions,
        m.spread_days,
        m.score,
        rep.preference_penalty
    );
    json!({ "set": label, "outcome": outcome, "first_complete_ms": first, "total_ms": total_ms, "errors": rep.error_count, "metrics": m, "validator_penalty": rep.preference_penalty })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut rows = vec![];
    match args.first().map(String::as_str) {
        Some("--export") => {
            let dir = std::path::PathBuf::from(args.get(1).cloned().unwrap_or_else(|| "bench/datasets".into()));
            std::fs::create_dir_all(&dir).expect("dossier");
            for name in NAMES {
                let set = bench_set(name).expect("jeu");
                let path = dir.join(format!("{name}.edt.json"));
                std::fs::write(&path, export_json(&set.project)).expect("écriture");
                println!("{}", path.display());
            }
            return;
        }
        Some("--evaluate") => {
            let dir = args.get(1).expect("dossier des propositions");
            println!("Indicateurs actuels de propositions enregistrées ({dir})\n");
            header();
            for name in NAMES {
                let Ok(text) = std::fs::read_to_string(format!("{dir}/{name}.json")) else { continue };
                let dump: Value = serde_json::from_str(&text).expect("json");
                let p = bench_set(name).expect("jeu").project;
                let mut q = p.clone();
                q.lessons = serde_json::from_value::<Vec<Lesson>>(dump["lessons"].clone()).expect("cours");
                rows.push(row(name, &p, &q, &dump["outcome"], dump["first_complete_ms"].as_u64(), dump["total_ms"].as_u64().unwrap_or(0)));
            }
        }
        _ => {
            let limit_ms: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(30_000);
            // Effort d'amélioration (itérations par séance) ; défaut du générateur si absent.
            let effort: Option<u64> = std::env::var("EDT_EFFORT").ok().and_then(|v| v.parse().ok());
            let only: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
            println!(
                "Limite de temps : {limit_ms} ms (recherche + optimisation) ; effort : {}\n",
                effort.map(|e| e.to_string()).unwrap_or_else(|| "défaut".into())
            );
            header();
            // Les jeux impossibles sont aussi mesurés en génération partielle explicite.
            let runs: Vec<(&str, bool)> = NAMES
                .iter()
                .flat_map(|&n| if bench_set(n).is_some_and(|s| !s.solvable) { vec![(n, false), (n, true)] } else { vec![(n, false)] })
                .collect();
            for (name, partial) in runs {
                if !only.is_empty() && !only.contains(&name) {
                    continue;
                }
                let p = bench_set(name).expect("jeu").project;
                let t = Instant::now();
                let r = generate(
                    &p,
                    &GenerationRequest {
                        class_ids: None,
                        time_limit_ms: limit_ms,
                        mode: GenerationMode::WithTeachers,
                        optimization_effort: effort,
                        allow_partial: partial,
                    },
                    &GenerationControl::default(),
                );
                let ms = t.elapsed().as_millis() as u64;
                let mut q = p.clone();
                if let Some(prop) = &r.proposal {
                    q.lessons = prop.lessons.clone();
                }
                let label = if partial { format!("{name} (partielle)") } else { name.to_string() };
                let mut v = row(&label, &p, &q, &json!(r.outcome), r.first_complete_ms, ms);
                v["optimization"] = json!(r.optimization);
                v["allow_partial"] = json!(partial);
                v["limit_ms"] = json!(limit_ms);
                rows.push(v);
            }
        }
    }
    if let Ok(path) = std::env::var("EDT_QUALITY_JSON") {
        std::fs::write(&path, serde_json::to_string_pretty(&rows).expect("json")).expect("écriture");
    }
}
