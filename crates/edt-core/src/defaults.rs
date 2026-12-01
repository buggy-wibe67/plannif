//! Profils de départ (modifiables) : paramètres, matières et volumes horaires.
//! Ces valeurs ne sont pas des constantes du programme officiel.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::time::Minutes;

pub const DEFAULT_STEP: Minutes = 30;

/// Paramètres initiaux : lundi–vendredi, 08h00–17h00, samedi désactivé,
/// pause de 90 min dans la fenêtre 11h00–13h30.
pub fn default_settings() -> Settings {
    let days = (0u8..6).map(|d| DayConfig { day: d, enabled: d < 5, start: 8 * 60, end: 17 * 60, closed_slots: vec![] }).collect();
    Settings {
        grid_step: DEFAULT_STEP,
        days,
        lunch: LunchSettings { min_duration: 90, window_start: 11 * 60, window_end: 13 * 60 + 30 },
        generation: GenerationSettings { time_limit_seconds: 20 },
        preferences: PreferenceSettings { week_balance_tolerance: 60 },
        teacher_lunch: TeacherLunchSettings::default(),
    }
}

/// Ferme l'après-midi d'un jour (créneaux à partir de `from`).
pub fn close_afternoon(settings: &mut Settings, day: u8, from: Minutes) {
    let step = settings.grid_step;
    if let Some(d) = settings.days.iter_mut().find(|d| d.day == day) {
        let mut t = from;
        while t + step <= d.end {
            if !d.closed_slots.contains(&t) {
                d.closed_slots.push(t);
            }
            t += step;
        }
        d.closed_slots.sort_unstable();
    }
}

/// Règles de durée initiales : 60 min ; 90 min si fin à 11h30 ; 30 min désactivée ;
/// 120 min uniquement pour l'EPS.
pub fn default_durations(allow_120: bool) -> Vec<DurationRule> {
    vec![
        DurationRule { minutes: 30, enabled: false, allowed_ends: vec![] },
        DurationRule { minutes: 60, enabled: true, allowed_ends: vec![] },
        DurationRule { minutes: 90, enabled: true, allowed_ends: vec![11 * 60 + 30] },
        DurationRule { minutes: 120, enabled: allow_120, allowed_ends: vec![] },
    ]
}

fn h(hours: u32, minutes: u32) -> Minutes {
    hours * 60 + minutes
}

/// Profil horaire de départ (volumes hebdomadaires moyens).
pub fn default_subjects() -> Vec<Subject> {
    // (nom, court, couleur, [6e, 5e, 4e, 3e], 120 min autorisées)
    let rows: [(&str, &str, &str, [Option<Minutes>; 4], bool); 12] = [
        ("Français", "FRA", "#e57373", [Some(h(4, 30)), Some(h(4, 30)), Some(h(4, 30)), Some(h(4, 0))], false),
        ("Mathématiques", "MATH", "#64b5f6", [Some(h(4, 30)), Some(h(3, 30)), Some(h(3, 30)), Some(h(3, 30))], false),
        ("Histoire-géographie et EMC", "HG", "#ffb74d", [Some(h(3, 0)), Some(h(3, 0)), Some(h(3, 0)), Some(h(3, 30))], false),
        ("LV1", "LV1", "#ba68c8", [Some(h(4, 0)), Some(h(3, 0)), Some(h(3, 0)), Some(h(3, 0))], false),
        ("LV2", "LV2", "#f06292", [None, Some(h(2, 30)), Some(h(2, 30)), Some(h(2, 30))], false),
        ("SVT et physique-chimie", "SCI", "#4db6ac", [Some(h(3, 0)), None, None, None], false),
        ("SVT", "SVT", "#81c784", [None, Some(h(1, 30)), Some(h(1, 30)), Some(h(1, 30))], false),
        ("Physique-chimie", "PC", "#4dd0e1", [None, Some(h(1, 30)), Some(h(1, 30)), Some(h(1, 30))], false),
        ("Technologie", "TECH", "#a1887f", [None, Some(h(1, 30)), Some(h(1, 30)), Some(h(1, 30))], false),
        ("Arts plastiques", "AP", "#fff176", [Some(h(1, 0)), Some(h(1, 0)), Some(h(1, 0)), Some(h(1, 0))], false),
        ("Éducation musicale", "MUS", "#aed581", [Some(h(1, 0)), Some(h(1, 0)), Some(h(1, 0)), Some(h(1, 0))], false),
        ("EPS", "EPS", "#90a4ae", [Some(h(4, 0)), Some(h(3, 0)), Some(h(3, 0)), Some(h(3, 0))], true),
    ];
    rows.iter()
        .enumerate()
        .map(|(i, (name, short, color, vols, eps))| {
            let mut volumes = BTreeMap::new();
            for (lvl, v) in Level::ALL.iter().zip(vols.iter()) {
                if let Some(v) = v {
                    volumes.insert(*lvl, *v);
                }
            }
            Subject {
                id: i as u32 + 1,
                name: name.to_string(),
                short_name: short.to_string(),
                color: color.to_string(),
                volumes,
                durations: default_durations(*eps),
            }
        })
        .collect()
}

/// Données saisies dans l'assistant de création.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewProjectInput {
    pub name: String,
    pub school_year: String,
    /// Nombre de classes par niveau, dans l'ordre 6e, 5e, 4e, 3e.
    pub class_counts: [u32; 4],
    /// Fermer le mercredi après-midi dès la création (désactivé par défaut).
    #[serde(default)]
    pub wednesday_afternoon_off: bool,
}

/// Nom automatique de la n-ième classe d'un niveau : 6A, 6B, …, 6Z, 6AA…
pub fn class_name(level: Level, index: u32) -> String {
    let mut n = index;
    let mut letters = String::new();
    loop {
        letters.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    format!("{}{}", level.prefix(), letters)
}

/// Premier nom automatique libre pour un niveau.
pub fn next_class_name(project: &Project, level: Level) -> String {
    (0..).map(|i| class_name(level, i)).find(|n| !project.classes.iter().any(|c| &c.name == n)).expect("suite infinie")
}

/// Crée un projet à partir de l'assistant.
pub fn new_project(id: String, input: &NewProjectInput) -> Project {
    let mut settings = default_settings();
    if input.wednesday_afternoon_off {
        close_afternoon(&mut settings, 2, 12 * 60);
    }
    let subjects = default_subjects();
    let mut project = Project {
        id,
        name: input.name.trim().to_string(),
        school_year: input.school_year.trim().to_string(),
        settings,
        next_id: subjects.len() as u32 + 1,
        subjects,
        classes: vec![],
        lessons: vec![],
        teachers: vec![],
    };
    for (lvl, &count) in Level::ALL.iter().zip(input.class_counts.iter()) {
        for i in 0..count {
            let id = project.alloc_id();
            project.classes.push(Class {
                id,
                name: class_name(*lvl, i),
                level: *lvl,
                overrides: BTreeMap::new(),
                assignments: BTreeMap::new(),
            });
        }
    }
    project
}

/// Projet de démonstration : une classe de chaque niveau, mercredi après-midi libéré.
pub fn demo_input() -> NewProjectInput {
    NewProjectInput {
        name: "Collège de démonstration".into(),
        school_year: "2026-2027".into(),
        class_counts: [1, 1, 1, 1],
        wednesday_afternoon_off: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_of_default_profile() {
        let subjects = default_subjects();
        let total = |lvl: Level| -> Minutes { subjects.iter().filter_map(|s| s.volumes.get(&lvl)).sum() };
        assert_eq!(total(Level::Sixieme), 25 * 60);
        assert_eq!(total(Level::Cinquieme), 26 * 60);
        assert_eq!(total(Level::Quatrieme), 26 * 60);
        assert_eq!(total(Level::Troisieme), 26 * 60);
    }

    #[test]
    fn class_names() {
        assert_eq!(class_name(Level::Sixieme, 0), "6A");
        assert_eq!(class_name(Level::Cinquieme, 1), "5B");
        assert_eq!(class_name(Level::Troisieme, 25), "3Z");
        assert_eq!(class_name(Level::Troisieme, 26), "3AA");
        let p = new_project(
            "p".into(),
            &NewProjectInput {
                name: "X".into(),
                school_year: "2026-2027".into(),
                class_counts: [3, 2, 0, 1],
                wednesday_afternoon_off: false,
            },
        );
        let names: Vec<_> = p.classes.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["6A", "6B", "6C", "5A", "5B", "3A"]);
    }
}
