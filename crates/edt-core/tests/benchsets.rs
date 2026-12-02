//! Les jeux de mesure sont reproductibles et conformes aux fichiers versionnés.

use edt_core::benchsets::{bench_set, NAMES};
use edt_core::format::export_json;
use edt_core::precheck::precheck_mode;
use edt_core::validate::validate;
use edt_core::{GenerationMode, Severity};

#[test]
fn jeux_identiques_aux_fichiers_versionnes() {
    for name in NAMES {
        let set = bench_set(name).unwrap();
        let path = format!("{}/../../bench/datasets/{name}.edt.json", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read_to_string(&path).unwrap();
        assert_eq!(export_json(&set.project), file, "{name} : régénérer avec `--example quality -- --export bench/datasets`");
        // Deux constructions successives donnent le même projet (graine fixe).
        assert_eq!(bench_set(name).unwrap().project, set.project);
    }
}

#[test]
fn jeux_coherents() {
    for name in NAMES {
        let set = bench_set(name).unwrap();
        let p = &set.project;
        let rep = validate(p);
        assert_eq!(rep.error_count, 0, "{name} : cours verrouillés valides");
        assert!(rep.teachers_ready, "{name} : affectations complètes");
        assert!(p.lessons.iter().all(|l| l.locked));
        assert!(p.teachers.iter().any(|t| t.unavailable_even != t.unavailable_odd), "{name} : exceptions paire/impaire");
        // Professeurs spécialisés : au plus deux matières (SVT + sciences de 6e).
        assert!(p.teachers.iter().all(|t| t.subject_ids.len() <= 2));
        let ids: Vec<u32> = p.classes.iter().map(|c| c.id).collect();
        let errors =
            precheck_mode(p, &ids, GenerationMode::WithTeachers).all_issues().into_iter().filter(|i| i.severity == Severity::Error).count();
        assert_eq!(errors == 0, set.solvable, "{name}");
    }
}
