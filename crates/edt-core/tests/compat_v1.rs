//! Compatibilité : un projet exporté par la V1 (format JSON 1) reste ouvrable et utilisable
//! en mode « classes seules ».

use edt_core::format::{export_json, import_json, FORMAT_VERSION};
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest, Outcome};

const V1: &str = include_str!("fixtures/projet-v1.edt.json");

#[test]
fn import_d_un_projet_v1() {
    assert!(V1.contains("\"format_version\": 1"));
    let p = import_json(V1).expect("import V1");
    // Aucun professeur, aucune affectation ; cours et paramètres conservés.
    assert!(p.teachers.is_empty());
    assert!(p.classes.iter().all(|c| c.assignments.is_empty()));
    assert_eq!(p.lessons.len(), 107);
    assert_eq!((p.settings.lunch.window_start, p.settings.lunch.window_end), (660, 780), "fenêtre V1 enregistrée conservée");
    assert!(!p.settings.teacher_lunch.enabled);
    // Réexport au format courant, sans perte.
    let text = export_json(&p);
    assert!(text.contains(&format!("\"format_version\": {FORMAT_VERSION}")));
    assert_eq!(import_json(&text).unwrap(), p);
}

#[test]
fn projet_v1_utilisable_en_mode_classes_seules() {
    let mut p = import_json(V1).unwrap();
    // La fenêtre V1 (11h00–13h00) reste modifiable ; on l'élargit à 13h30.
    p.settings.lunch.window_end = 13 * 60 + 30;
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::ClassesOnly, ..Default::default() },
        &GenerationControl::default(),
    );
    assert_eq!(r.outcome, Outcome::Complete, "{}", r.message);
    // Sans professeur, le mode « avec professeurs » ne peut rien affirmer.
    let r = generate(
        &p,
        &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
        &GenerationControl::default(),
    );
    assert!(!r.teachers_complete);
}
