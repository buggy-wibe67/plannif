//! Aperçu de la répartition automatique du parcours simplifié.
//! `cargo run -p edt-core --example staffing_demo -- 4 4 4 4`
use edt_core::staffing::{simple_project, staffing_report};
use edt_core::time::fmt_duration;

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).filter_map(|x| x.parse().ok()).collect();
    let counts =
        [a.first().copied().unwrap_or(4), a.get(1).copied().unwrap_or(4), a.get(2).copied().unwrap_or(4), a.get(3).copied().unwrap_or(4)];
    let t = std::time::Instant::now();
    let (p, plan) = simple_project("x".into(), "Démo", "2026-2027", counts).expect("projet");
    println!("Classes {:?} — {} professeurs, {} salles ({} ms)", counts, p.teachers.len(), p.rooms.len(), t.elapsed().as_millis());
    for s in &plan.subjects {
        println!(
            "  {:<28} besoin {:>6}  {} prof(s) : {}{}",
            s.subject_name,
            fmt_duration(s.need_weekly),
            s.teachers,
            s.loads.iter().map(|&l| fmt_duration(l)).collect::<Vec<_>>().join(", "),
            s.explanation.as_ref().map(|e| format!("\n      → {e}")).unwrap_or_default()
        );
    }
    let r = staffing_report(&p);
    for t in r.teachers.iter().take(4) {
        println!(
            "  {} ({}) — {} — {} — {}",
            t.name,
            t.room_name.clone().unwrap_or_default(),
            t.teachings.iter().map(|x| x.audience_name.clone()).collect::<Vec<_>>().join(", "),
            t.summary,
            fmt_duration(t.assigned_weekly)
        );
    }
    println!(
        "  enseignements affectés {}/{}, services incomplets {}, surchargés {}",
        r.teachings_assigned, r.teachings_total, r.under, r.over
    );
}
