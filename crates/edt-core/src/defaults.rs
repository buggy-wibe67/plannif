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
        preferences: PreferenceSettings { week_balance_tolerance: 60, weights: PreferenceWeights::default() },
        teacher_lunch: TeacherLunchSettings::default(),
        rooms: RoomSettings::default(),
        staffing: StaffingSettings::default(),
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
                room_kinds: vec![],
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
        rooms: vec![],
        populations: vec![],
        groups: vec![],
        alignments: vec![],
        teaching_rules: vec![],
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
                headcount: None,
                allowed_rooms: BTreeMap::new(),
                fixed_assignments: Default::default(),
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

/// Équipe et affectations **de démonstration** : pour chaque matière, des professeurs
/// sont créés et reçoivent les classes dans l'ordre jusqu'à atteindre `max_weekly`
/// minutes de service hebdomadaire. Sert uniquement au projet de démonstration et aux
/// mesures de performance : l'application ne crée jamais d'affectations d'elle-même.
pub fn demo_staffing(project: &mut Project, max_weekly: Minutes) {
    let ids: Vec<u32> = project.classes.iter().map(|c| c.id).collect();
    staff_classes(project, &ids, max_weekly, 0);
}

/// Comme [`demo_staffing`], pour un sous-ensemble de classes : crée une équipe propre à ces
/// classes (professeurs spécialisés par matière, partagés entre ces classes). `first_name`
/// décale les noms attribués. Renvoie le nombre de professeurs créés. Réservé aux
/// démonstrations et aux mesures.
pub fn staff_classes(project: &mut Project, class_ids: &[u32], max_weekly: Minutes, first_name: usize) -> usize {
    const NAMES: [&str; 40] = [
        "Martin",
        "Bernard",
        "Dubois",
        "Thomas",
        "Robert",
        "Richard",
        "Petit",
        "Durand",
        "Leroy",
        "Moreau",
        "Simon",
        "Laurent",
        "Lefebvre",
        "Michel",
        "Garcia",
        "David",
        "Bertrand",
        "Roux",
        "Vincent",
        "Fournier",
        "Morel",
        "Girard",
        "André",
        "Lefèvre",
        "Mercier",
        "Dupont",
        "Lambert",
        "Bonnet",
        "François",
        "Martinez",
        "Legrand",
        "Garnier",
        "Faure",
        "Rousseau",
        "Blanc",
        "Guerin",
        "Muller",
        "Henry",
        "Roussel",
        "Nicolas",
    ];
    let mut n = first_name;
    let subjects = project.subjects.clone();
    let classes: Vec<Class> = project.classes.iter().filter(|c| class_ids.contains(&c.id)).cloned().collect();
    // Le bloc de sciences de 6e et la SVT sont assurés par les mêmes professeurs (SVT).
    let group_of = |s: &Subject| -> String {
        if s.short_name == "SCI" {
            "SVT".into()
        } else {
            s.short_name.clone()
        }
    };
    let mut groups: Vec<(String, Vec<&Subject>)> = vec![];
    for s in &subjects {
        let g = group_of(s);
        match groups.iter_mut().find(|(k, _)| *k == g) {
            Some((_, v)) => v.push(s),
            None => groups.push((g, vec![s])),
        }
    }
    for (_, group) in groups {
        let mut current: Option<(u32, Minutes)> = None;
        for class in &classes {
            for s in &group {
                let weekly = project.weekly_expected(class, s);
                if weekly == 0 {
                    continue;
                }
                let need_new = match current {
                    None => true,
                    Some((_, load)) => load + weekly > max_weekly,
                };
                if need_new {
                    let name = NAMES[n % NAMES.len()];
                    let short: String = name.chars().filter(|c| c.is_ascii_alphabetic()).take(3).collect::<String>().to_uppercase();
                    let short = if n >= NAMES.len() { format!("{short}{}", n / NAMES.len()) } else { short };
                    let civ = if n % 2 == 0 { "Mme" } else { "M." };
                    n += 1;
                    let id = project.alloc_id();
                    project.teachers.push(Teacher {
                        id,
                        name: format!("{civ} {name}"),
                        short_name: short,
                        subject_ids: group.iter().map(|x| x.id).collect(),
                        service_target: Some(18 * 60),
                        unavailable_even: vec![],
                        unavailable_odd: vec![],
                        home_room: None,
                        level_wishes: Default::default(),
                    });
                    current = Some((id, 0));
                }
                let (tid, load) = current.expect("professeur courant");
                current = Some((tid, load + weekly));
                project.classes.iter_mut().find(|c| c.id == class.id).expect("classe").assignments.insert(s.id, tid);
            }
        }
    }
    n - first_name
}

/// Projet de démonstration V2 : une classe par niveau, professeurs partagés entre les
/// classes, quelques indisponibilités (dont des exceptions paire / impaire).
pub fn demo_project(id: String) -> Project {
    let mut p = new_project(id, &demo_input());
    demo_staffing(&mut p, 18 * 60);
    let half_day =
        |day: u8, from: Minutes, to: Minutes| -> Vec<SlotPos> { (from..to).step_by(30).map(|start| SlotPos { day, start }).collect() };
    for t in p.teachers.iter_mut() {
        match t.short_name.as_str() {
            // Français : pas de cours le lundi matin.
            "MAR" => {
                t.unavailable_even = half_day(0, 8 * 60, 12 * 60);
                t.unavailable_odd = half_day(0, 8 * 60, 12 * 60);
            }
            // Mathématiques : indisponible le vendredi après-midi en semaine impaire.
            "BER" => t.unavailable_odd = half_day(4, 13 * 60 + 30, 17 * 60),
            // Histoire-géographie : indisponible le jeudi matin en semaine paire.
            "DUB" => t.unavailable_even = half_day(3, 8 * 60, 12 * 60),
            _ => {}
        }
    }
    p
}

/// Démonstration V2.2 : 8 classes (2 par niveau), professeurs partagés et **salles
/// partagées** : salles ordinaires, laboratoires de sciences, technologie, arts,
/// musique, informatique, gymnase et plateau sportif. Mode « avec salles » activé.
pub fn demo_rooms_project(id: String) -> Project {
    rooms_project(id, 2)
}

/// Collège avec salles partagées : `per_level` classes par niveau, salles ordinaires
/// (une par classe) et salles spécialisées en nombre proportionnel. Démonstration et
/// mesures uniquement.
pub fn rooms_project(id: String, per_level: u32) -> Project {
    let mut p = new_project(
        id,
        &NewProjectInput {
            name: "Collège de démonstration (salles)".into(),
            school_year: "2026-2027".into(),
            class_counts: [per_level; 4],
            wednesday_afternoon_off: true,
        },
    );
    demo_staffing(&mut p, 18 * 60);
    let kinds = |short: &str| -> Vec<RoomKind> {
        match short {
            "SCI" | "SVT" | "PC" => vec![RoomKind::Science],
            "TECH" => vec![RoomKind::Technology, RoomKind::Computer],
            "AP" => vec![RoomKind::Arts],
            "MUS" => vec![RoomKind::Music],
            "EPS" => vec![RoomKind::Sports],
            _ => vec![],
        }
    };
    for s in p.subjects.iter_mut() {
        s.room_kinds = kinds(&s.short_name);
    }
    for (i, c) in p.classes.iter_mut().enumerate() {
        c.headcount = Some(24 + (i as u32 * 3) % 6);
    }
    let room = |name: &str, short: &str, kind: RoomKind, capacity: Option<u32>| Room {
        id: 0,
        name: name.into(),
        short_name: short.into(),
        kind,
        capacity,
        active: true,
        unavailable_even: vec![],
        unavailable_odd: vec![],
    };
    let mut rooms = vec![];
    for n in 1..=(4 * per_level) {
        rooms.push(room(&format!("Salle {n}"), &format!("S{n}"), RoomKind::Ordinary, Some(30)));
    }
    rooms.push(room("Laboratoire 1", "LAB1", RoomKind::Science, Some(30)));
    rooms.push(room("Laboratoire 2", "LAB2", RoomKind::Science, Some(28)));
    for n in 3..=per_level {
        rooms.push(room(&format!("Laboratoire {n}"), &format!("LAB{n}"), RoomKind::Science, Some(30)));
    }
    if per_level >= 4 {
        rooms.push(room("Atelier technologie 2", "TECH2", RoomKind::Technology, Some(30)));
        rooms.push(room("Gymnase 2", "GYM2", RoomKind::Sports, None));
    }
    rooms.push(room("Atelier technologie", "TECH", RoomKind::Technology, Some(30)));
    rooms.push(room("Salle informatique", "INFO", RoomKind::Computer, Some(30)));
    rooms.push(room("Salle d'arts plastiques", "ARTS", RoomKind::Arts, Some(30)));
    rooms.push(room("Salle de musique", "MUS", RoomKind::Music, Some(30)));
    let mut gym = room("Gymnase", "GYM", RoomKind::Sports, None);
    // Gymnase réservé au club le vendredi après-midi en semaine impaire.
    gym.unavailable_odd = (13 * 60 + 30..17 * 60).step_by(30).map(|start| SlotPos { day: 4, start }).collect();
    rooms.push(gym);
    rooms.push(room("Plateau sportif", "PLAT", RoomKind::Sports, None));
    for mut r in rooms {
        r.id = p.alloc_id();
        p.rooms.push(r);
    }
    p.settings.rooms.enabled = true;
    p
}

/// Démonstration V2.3 : deux classes de 5e découpées en demi-groupes, dédoublement
/// sciences / technologie aligné, groupes de LV2 réunissant des populations des deux
/// classes, professeurs et salles partagés. Démonstration et mesures uniquement.
pub fn demo_groups_project(id: String) -> Project {
    groups_project(id, 1)
}

/// Collège de `pairs` paires de classes de 5e, chacune organisée comme la démonstration
/// V2.3 (voir [`demo_groups_project`]). Les volumes des groupes **remplacent** ceux de la
/// classe entière : chaque élève reçoit exactement les volumes du niveau. Démonstration et
/// mesures uniquement.
pub fn groups_project(id: String, pairs: u32) -> Project {
    use crate::group_ops::{self, GroupDraft};
    let mut p = new_project(
        id,
        &NewProjectInput {
            name: "Collège de démonstration (groupes)".into(),
            school_year: "2026-2027".into(),
            class_counts: [0, 2 * pairs, 0, 0],
            wednesday_afternoon_off: true,
        },
    );
    demo_staffing(&mut p, 18 * 60);
    let kinds = |short: &str| -> Vec<RoomKind> {
        match short {
            "SVT" | "PC" => vec![RoomKind::Science],
            "TECH" => vec![RoomKind::Technology],
            "AP" => vec![RoomKind::Arts],
            "MUS" => vec![RoomKind::Music],
            "EPS" => vec![RoomKind::Sports],
            _ => vec![],
        }
    };
    for s in p.subjects.iter_mut() {
        s.room_kinds = kinds(&s.short_name);
    }
    let room = |name: String, short: String, kind: RoomKind, capacity: Option<u32>| Room {
        id: 0,
        name,
        short_name: short,
        kind,
        capacity,
        active: true,
        unavailable_even: vec![],
        unavailable_odd: vec![],
    };
    let mut rooms = vec![];
    for n in 1..=(2 * pairs + 1) {
        rooms.push(room(format!("Salle {n}"), format!("S{n}"), RoomKind::Ordinary, Some(30)));
    }
    for n in 1..=pairs {
        rooms.push(room(format!("Laboratoire {n}"), format!("LAB{n}"), RoomKind::Science, Some(28)));
        rooms.push(room(format!("Atelier technologie {n}"), format!("TECH{n}"), RoomKind::Technology, Some(28)));
    }
    rooms.push(room("Salle d'arts plastiques".into(), "ARTS".into(), RoomKind::Arts, Some(30)));
    rooms.push(room("Salle de musique".into(), "MUS".into(), RoomKind::Music, Some(30)));
    // Un gymnase pour 4 paires de classes au plus (3h d'EPS par classe et par semaine).
    for n in 1..=pairs.div_ceil(4) {
        let (name, short) = if n == 1 { ("Gymnase".to_string(), "GYM".to_string()) } else { (format!("Gymnase {n}"), format!("GYM{n}")) };
        rooms.push(room(name, short, RoomKind::Sports, None));
    }
    for mut r in rooms {
        r.id = p.alloc_id();
        p.rooms.push(r);
    }
    let sid = |p: &Project, s: &str| p.subjects.iter().find(|x| x.short_name == s).map(|x| x.id).expect("matière");
    let (svt, tech, lv2) = (sid(&p, "SVT"), sid(&p, "TECH"), sid(&p, "LV2"));
    let class_ids: Vec<u32> = p.classes.iter().map(|c| c.id).collect();
    for (k, pair) in class_ids.chunks(2).enumerate() {
        let mut halves: Vec<[u32; 2]> = vec![];
        for &c in pair {
            let name = p.class(c).expect("classe").name.clone();
            p.classes.iter_mut().find(|x| x.id == c).expect("classe").headcount = Some(25);
            let pops = group_ops::split_population(&mut p, c, [format!("{name}-1"), format!("{name}-2")], [Some(12), Some(13)])
                .expect("découpage");
            halves.push(pops);
            let svt_t = p.assigned_teacher(c, svt);
            let tech_t = p.assigned_teacher(c, tech);
            let mut g = [0u32; 2];
            for i in 0..2 {
                g[i] = group_ops::upsert_group(
                    &mut p,
                    &GroupDraft {
                        id: 0,
                        name: format!("{name} gr{}", i + 1),
                        short_name: format!("{name}g{}", i + 1),
                        population_ids: vec![pops[i]],
                    },
                )
                .expect("groupe");
            }
            // Sciences et technologie : 30 min en classe entière (1h une semaine sur deux)
            // et 1h en demi-groupe chaque semaine, alternées par deux alignements.
            let parts =
                |t: Option<u32>| g.iter().map(|&gid| group_ops::SplitPart { group_id: gid, weekly: 60, teacher_id: t }).collect::<Vec<_>>();
            group_ops::split_teaching(&mut p, c, svt, 30, &parts(svt_t)).expect("répartition SVT");
            group_ops::split_teaching(&mut p, c, tech, 30, &parts(tech_t)).expect("répartition technologie");
            for (i, (s1, s2)) in [(svt, tech), (tech, svt)].into_iter().enumerate() {
                group_ops::upsert_alignment(
                    &mut p,
                    Alignment {
                        id: 0,
                        name: format!("{name} sciences / technologie {}", i + 1),
                        members: vec![
                            TeachingRef { audience: Audience::Group(g[0]), subject_id: s1 },
                            TeachingRef { audience: Audience::Group(g[1]), subject_id: s2 },
                        ],
                        duration: 60,
                        weeks: WeekPattern::Both,
                        sessions: 1,
                    },
                )
                .expect("alignement");
            }
        }
        // LV2 : deux groupes de langue réunissant une moitié de chaque classe ; le volume
        // de la classe entière est remplacé (0), pas doublé.
        let esp_t = pair.iter().find_map(|&c| p.assigned_teacher(c, lv2));
        let all_t = crate::ops::upsert_teacher(
            &mut p,
            Teacher {
                id: 0,
                name: format!("Weber {}", k + 1),
                short_name: format!("WEB{}", k + 1),
                subject_ids: vec![lv2],
                service_target: None,
                unavailable_even: vec![],
                unavailable_odd: vec![],
                home_room: None,
                level_wishes: Default::default(),
            },
        )
        .expect("professeur");
        let names: Vec<String> = pair.iter().filter_map(|&c| p.class(c)).map(|c| c.name.clone()).collect();
        let tag = names.join("-");
        let mut lang = [0u32; 2];
        for (i, label) in ["espagnol", "allemand"].iter().enumerate() {
            lang[i] = group_ops::upsert_group(
                &mut p,
                &GroupDraft {
                    id: 0,
                    name: format!("LV2 {label} {tag}"),
                    short_name: format!("{}{}", label[..3].to_uppercase(), k + 1),
                    population_ids: halves.iter().map(|h| h[i]).collect(),
                },
            )
            .expect("groupe de langue");
        }
        for &c in pair {
            let _ = crate::ops::set_assignment(&mut p, c, lv2, None);
            crate::ops::set_class_override(&mut p, c, lv2, Some(0)).expect("LV2");
        }
        for (i, t) in [esp_t, Some(all_t)].into_iter().enumerate() {
            group_ops::set_group_teaching(
                &mut p,
                lang[i],
                lv2,
                Some(GroupTeaching { weekly: 150, teacher_id: t, allowed_rooms: vec![] }),
                false,
            )
            .expect("enseignement de langue");
        }
        group_ops::upsert_alignment(
            &mut p,
            Alignment {
                id: 0,
                name: format!("Barrette LV2 {tag}"),
                members: lang.iter().map(|&g| TeachingRef { audience: Audience::Group(g), subject_id: lv2 }).collect(),
                duration: 60,
                weeks: WeekPattern::Both,
                sessions: 2,
            },
        )
        .expect("barrette");
    }
    p.settings.rooms.enabled = true;
    p
}
