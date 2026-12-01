//! Le fichier de démonstration versionné s'importe et constitue un planning complet valide.

use edt_core::format::{export_json, import_json};
use edt_core::validate::{validate, PlanningStatus};

#[test]
fn fichier_de_demonstration_valide() {
    let text = include_str!("../../../demo/college-demo.edt.json");
    let p = import_json(text).expect("import");
    assert_eq!(p.classes.len(), 4);
    let levels: Vec<_> = p.classes.iter().map(|c| c.level.label()).collect();
    assert_eq!(levels, ["6e", "5e", "4e", "3e"]);
    let r = validate(&p);
    assert_eq!(r.status, PlanningStatus::Complete, "{:?}", r.errors().collect::<Vec<_>>());
    // V2 : professeurs partagés entre plusieurs classes, affectations complètes, aucun conflit.
    assert!(r.teachers_ready);
    assert!(r.teachers.iter().any(|t| t.assignments.iter().map(|a| a.class_id).collect::<std::collections::HashSet<_>>().len() >= 2));
    assert!(
        p.teachers.iter().any(|t| !t.unavailable_even.is_empty() && t.unavailable_even != t.unavailable_odd),
        "exception paire/impaire"
    );
    for t in &r.teachers {
        assert_eq!(t.placed_cycle, t.assigned_cycle);
    }
    // Aller-retour export / import sans perte.
    assert_eq!(import_json(&export_json(&p)).unwrap(), p);
}

#[test]
fn import_refuse_les_fichiers_invalides() {
    assert!(import_json("pas du json").unwrap_err().contains("illisible"));
    assert!(import_json(r#"{"format":"autre","format_version":1}"#).unwrap_err().contains("n'est pas un projet"));
    assert!(import_json(r#"{"format":"edt-college","format_version":99,"project":{}}"#).unwrap_err().contains("plus récente"));
    let text = include_str!("../../../demo/college-demo.edt.json");
    // Référence cassée : un cours vers une classe inexistante.
    let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
    v["project"]["lessons"][0]["class_id"] = serde_json::json!(9999);
    let err = import_json(&v.to_string()).unwrap_err();
    assert!(err.contains("classe inexistante"), "{err}");
}
