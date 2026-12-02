//! Régénère le fichier de démonstration `demo/college-demo.edt.json`.
//!
//! `cargo run --release -p edt-core --example export_demo -- demo/college-demo.edt.json`

use edt_core::defaults::demo_project;
use edt_core::format::export_json;
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest, Outcome};

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "demo/college-demo.edt.json".into());
    let mut p = demo_project("demo-college".into());
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    let prop = r.proposal.expect("proposition");
    p.lessons = prop.lessons;
    p.next_id = prop.next_id;
    std::fs::write(&path, export_json(&p)).expect("écriture du fichier");
    println!("{path} écrit ({} cours).", p.lessons.len());
}
