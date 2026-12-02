//! Jeux de données **reproductibles** pour mesurer la qualité et la rapidité du générateur.
//!
//! Ils sont distincts du projet de démonstration : les professeurs sont **spécialisés**
//! (une matière, ou SVT + sciences de 6e), partagés entre plusieurs classes, avec un service
//! d'au plus 18h. Chaque jeu est entièrement déterminé par son nom (graine fixe) :
//!
//! | Nom | Classes | Particularités |
//! |---|---|---|
//! | `specialises-4` | 4 (1 par niveau) | mercredi après-midi fermé, indisponibilités, exceptions paire/impaire, 4 cours verrouillés |
//! | `specialises-16` | 16 (4 par niveau) | idem |
//! | `specialises-36` | 36 (9 par niveau) | idem |
//! | `impossible-16` | 16 (deux équipes indépendantes) | idem ; un professeur de la seconde équipe n'a pas assez de disponibilités : impossibilité démontrée pour 8 classes, les 8 autres restent générables |
//!
//! Réservé aux mesures et aux tests : l'application ne crée jamais d'affectations seule.

use crate::defaults::{new_project, staff_classes, NewProjectInput};
use crate::model::*;
use crate::time::Minutes;

pub const NAMES: [&str; 4] = ["specialises-4", "specialises-16", "specialises-36", "impossible-16"];

/// Générateur pseudo-aléatoire déterministe (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Un jeu de mesure.
pub struct BenchSet {
    pub name: &'static str,
    pub description: &'static str,
    pub project: Project,
    /// Vrai si une solution complète existe (connue par construction).
    pub solvable: bool,
}

fn slots(day: u8, from: Minutes, to: Minutes) -> Vec<SlotPos> {
    (from..to).step_by(30).map(|start| SlotPos { day, start }).collect()
}

fn base(name: &str, per_level: u32) -> Project {
    new_project(
        name.into(),
        &NewProjectInput {
            name: format!("Banc d'essai {name}"),
            school_year: "2026-2027".into(),
            class_counts: [per_level; 4],
            wednesday_afternoon_off: true,
        },
    )
}

/// Verrouille une séance d'EPS de 2h (13h30–15h30) pour la première classe de chaque niveau.
fn lock_eps(p: &mut Project) {
    let eps = p.subjects.iter().find(|s| s.short_name == "EPS").map(|s| s.id).expect("EPS");
    let days = [0u8, 1, 3, 4];
    for (i, lvl) in Level::ALL.iter().enumerate() {
        let Some(cid) = p.classes.iter().find(|c| c.level == *lvl).map(|c| c.id) else { continue };
        let id = p.alloc_id();
        p.lessons.push(Lesson {
            id,
            class_id: cid,
            subject_id: eps,
            day: days[i],
            start: 13 * 60 + 30,
            duration: 120,
            weeks: WeekPattern::Both,
            locked: true,
            room_id: None,
            room_fixed: false,
            group_id: None,
            align_id: None,
        });
    }
}

/// Indisponibilités déterministes : une demi-journée pour un professeur sur deux, une
/// exception paire ou impaire (2h) pour un professeur sur trois. Les créneaux des cours
/// verrouillés du professeur restent disponibles.
fn unavailabilities(p: &mut Project, seed: u64) {
    let mut rng = Rng(seed);
    let busy: Vec<(u32, u8, Minutes, Minutes)> =
        p.lessons.iter().filter_map(|l| p.lesson_teacher(l).map(|t| (t, l.day, l.start, l.end()))).collect();
    let days = [0u8, 1, 3, 4];
    for t in p.teachers.iter_mut() {
        let me = t.id;
        let free = |day: u8, from: Minutes, to: Minutes| !busy.iter().any(|&(tid, d, s, e)| tid == me && d == day && s < to && from < e);
        if rng.below(2) == 0 {
            let day = days[rng.below(4) as usize];
            let (from, to) = if rng.below(2) == 0 { (8 * 60, 12 * 60) } else { (13 * 60 + 30, 17 * 60) };
            if free(day, from, to) {
                t.unavailable_even.extend(slots(day, from, to));
                t.unavailable_odd.extend(slots(day, from, to));
            }
        }
        if rng.below(3) == 0 {
            let day = days[rng.below(4) as usize];
            let from = [8 * 60, 10 * 60, 14 * 60, 15 * 60][rng.below(4) as usize];
            if free(day, from, from + 120) {
                let target = if rng.below(2) == 0 { &mut t.unavailable_even } else { &mut t.unavailable_odd };
                for sp in slots(day, from, from + 120) {
                    if !target.contains(&sp) {
                        target.push(sp);
                    }
                }
            }
        }
        t.unavailable_even.sort();
        t.unavailable_odd.sort();
    }
}

fn specialised(name: &'static str, per_level: u32, seed: u64) -> Project {
    let mut p = base(name, per_level);
    let ids: Vec<u32> = p.classes.iter().map(|c| c.id).collect();
    staff_classes(&mut p, &ids, 18 * 60, 0);
    lock_eps(&mut p);
    unavailabilities(&mut p, seed);
    p
}

fn impossible() -> Project {
    let mut p = base("impossible-16", 4);
    // Deux équipes indépendantes : 6e + 5e d'un côté, 4e + 3e de l'autre.
    let a: Vec<u32> = p.classes.iter().filter(|c| matches!(c.level, Level::Sixieme | Level::Cinquieme)).map(|c| c.id).collect();
    let b: Vec<u32> = p.classes.iter().filter(|c| matches!(c.level, Level::Quatrieme | Level::Troisieme)).map(|c| c.id).collect();
    let n = staff_classes(&mut p, &a, 18 * 60, 0);
    staff_classes(&mut p, &b, 18 * 60, n);
    lock_eps(&mut p);
    unavailabilities(&mut p, 0x5EED_0016);
    // Le professeur de mathématiques de l'équipe B n'est disponible que le lundi matin :
    // sa charge dépasse ses disponibilités (impossibilité démontrée).
    let math = p.subjects.iter().find(|s| s.short_name == "MATH").map(|s| s.id).expect("MATH");
    let tid = p.class(b[0]).and_then(|c| c.assignments.get(&math).copied()).expect("professeur de maths");
    let t = p.teachers.iter_mut().find(|t| t.id == tid).expect("professeur");
    let mut all = vec![];
    for d in [0u8, 1, 2, 3, 4] {
        all.extend(slots(d, 8 * 60, 17 * 60));
    }
    all.retain(|sp| !(sp.day == 0 && sp.start < 12 * 60));
    t.unavailable_even = all.clone();
    t.unavailable_odd = all;
    p
}

/// Construit un jeu par son nom.
pub fn bench_set(name: &str) -> Option<BenchSet> {
    Some(match name {
        "specialises-4" => BenchSet {
            name: "specialises-4",
            description: "4 classes, professeurs spécialisés partagés",
            project: specialised("specialises-4", 1, 0x5EED_0004),
            solvable: true,
        },
        "specialises-16" => BenchSet {
            name: "specialises-16",
            description: "16 classes, professeurs spécialisés partagés",
            project: specialised("specialises-16", 4, 0x5EED_0016),
            solvable: true,
        },
        "specialises-36" => BenchSet {
            name: "specialises-36",
            description: "36 classes, professeurs spécialisés partagés",
            project: specialised("specialises-36", 9, 0x5EED_0036),
            solvable: true,
        },
        "impossible-16" => BenchSet {
            name: "impossible-16",
            description: "16 classes en deux équipes ; un professeur surchargé dans la seconde",
            project: impossible(),
            solvable: false,
        },
        _ => return None,
    })
}

pub fn bench_sets() -> Vec<BenchSet> {
    NAMES.iter().filter_map(|n| bench_set(n)).collect()
}
