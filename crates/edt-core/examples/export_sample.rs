//! Écrit un exemple d'export HTML de la démonstration avec salles (vérification visuelle).
//! `cargo run -p edt-core --example export_sample -- /tmp/demo.html`
use edt_core::defaults::demo_rooms_project;
use edt_core::export::{timetable_html, ExportView, ExportWeeks};
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest};

fn main() {
    let mut p = demo_rooms_project("demo".into());
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
        &GenerationControl::default(),
    );
    println!("{:?} — {}", r.outcome, r.title);
    p.lessons = r.proposal.expect("proposition").lessons;
    let path = std::env::args().nth(1).unwrap_or_else(|| "demo.html".into());
    std::fs::write(&path, timetable_html(&p, ExportView::Class, ExportWeeks::Even, "02/12/2026")).unwrap();
}
