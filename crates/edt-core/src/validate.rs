//! Validation centralisée : utilisée pour l'édition manuelle, l'écran de
//! validation et la vérification indépendante des résultats générés.

use serde::{Deserialize, Serialize};

use crate::constraints::{lunch_for_day, registry, ConstraintKind, Context};
use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::time::{fmt_range, Minutes};

/// État global d'un planning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanningStatus {
    /// Toutes les contraintes obligatoires respectées et tous les volumes placés.
    Complete,
    /// Aucune violation obligatoire, mais des heures restent à placer.
    Incomplete,
    /// Au moins une contrainte obligatoire violée.
    Invalid,
}

impl PlanningStatus {
    pub fn label(self) -> &'static str {
        match self {
            PlanningStatus::Complete => "complet",
            PlanningStatus::Incomplete => "incomplet",
            PlanningStatus::Invalid => "invalide",
        }
    }
}

/// Volumes d'une matière pour une classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectVolume {
    pub subject_id: u32,
    /// Volume hebdomadaire moyen attendu.
    pub weekly_expected: Minutes,
    /// Volume attendu sur le cycle de deux semaines.
    pub cycle_expected: Minutes,
    /// Volume placé en semaine paire.
    pub even: Minutes,
    /// Volume placé en semaine impaire.
    pub odd: Minutes,
    /// Volume placé sur le cycle (paire + impaire).
    pub cycle_placed: Minutes,
    /// Moyenne hebdomadaire placée (cycle / 2), en minutes (peut être demi-entière : arrondie à l'inférieur).
    pub average: Minutes,
    /// Volume restant à placer sur le cycle (0 si dépassement).
    pub remaining: Minutes,
    /// Volume excédentaire sur le cycle.
    pub excess: Minutes,
}

/// Volumes et état d'une classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassReport {
    pub class_id: u32,
    pub status: PlanningStatus,
    pub subjects: Vec<SubjectVolume>,
    pub total_weekly_expected: Minutes,
    pub total_even: Minutes,
    pub total_odd: Minutes,
    pub total_remaining: Minutes,
}

/// Pause déjeuner calculée, affichée dans l'emploi du temps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LunchBlock {
    pub class_id: u32,
    pub week: Week,
    pub day: u8,
    pub start: Minutes,
    pub end: Minutes,
}

/// Rapport de validation complet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub status: PlanningStatus,
    pub issues: Vec<Issue>,
    pub classes: Vec<ClassReport>,
    pub lunches: Vec<LunchBlock>,
    /// Somme des pénalités des préférences (plus bas = meilleur).
    pub preference_penalty: u32,
    pub error_count: usize,
    pub incomplete_count: usize,
    pub warning_count: usize,
    /// Service de chaque professeur (affecté d'après les volumes, puis placé).
    pub teachers: Vec<TeacherReport>,
    /// Enseignements (classe, matière avec volume) sans professeur.
    pub unassigned: Vec<UnassignedTeaching>,
    /// Vrai si le projet a des professeurs, que tous les enseignements sont affectés et que
    /// les affectations sont compatibles : condition pour parler d'emploi du temps « avec
    /// professeurs ».
    pub teachers_ready: bool,
}

/// Un enseignement affecté à un professeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeacherAssignment {
    pub class_id: u32,
    pub subject_id: u32,
    /// Volume hebdomadaire moyen attendu.
    pub weekly: Minutes,
}

/// Service d'un professeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeacherReport {
    pub teacher_id: u32,
    pub assignments: Vec<TeacherAssignment>,
    /// Service calculé à partir des volumes affectés : moyenne hebdomadaire et cycle.
    pub assigned_weekly: Minutes,
    pub assigned_cycle: Minutes,
    /// Heures effectivement placées.
    pub placed_even: Minutes,
    pub placed_odd: Minutes,
    pub placed_cycle: Minutes,
    /// Objectif de service hebdomadaire (informatif) et écart service affecté − objectif.
    pub target: Option<Minutes>,
    pub target_gap: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnassignedTeaching {
    pub class_id: u32,
    pub subject_id: u32,
    pub weekly: Minutes,
}

impl Report {
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|i| i.severity == Severity::Error)
    }

    pub fn class(&self, id: u32) -> Option<&ClassReport> {
        self.classes.iter().find(|c| c.class_id == id)
    }
}

/// Vérifie uniquement les contraintes obligatoires (et l'incomplétude).
pub fn hard_issues(project: &Project) -> Vec<Issue> {
    let ctx = Context::new(project);
    let mut out = vec![];
    for c in registry().iter().filter(|c| c.kind() == ConstraintKind::Hard) {
        c.check(&ctx, &mut out);
    }
    out
}

/// Validation complète d'un projet.
pub fn validate(project: &Project) -> Report {
    let ctx = Context::new(project);
    let mut issues = vec![];
    for c in registry() {
        c.check(&ctx, &mut issues);
    }
    issues.sort_by_key(|i| i.severity);

    let classes: Vec<ClassReport> = project
        .classes
        .iter()
        .map(|class| {
            let lessons = ctx.by_class.get(&class.id).map(|v| v.as_slice()).unwrap_or(&[]);
            let subjects: Vec<SubjectVolume> = project
                .subjects
                .iter()
                .filter_map(|s| {
                    let mine = lessons.iter().filter(|l| l.subject_id == s.id);
                    let mut even = 0;
                    let mut odd = 0;
                    for l in mine {
                        if l.weeks.includes(Week::Even) {
                            even += l.duration;
                        }
                        if l.weeks.includes(Week::Odd) {
                            odd += l.duration;
                        }
                    }
                    let weekly = project.weekly_expected(class, s);
                    if weekly == 0 && even + odd == 0 {
                        return None;
                    }
                    let cycle_expected = 2 * weekly;
                    let cycle_placed = even + odd;
                    Some(SubjectVolume {
                        subject_id: s.id,
                        weekly_expected: weekly,
                        cycle_expected,
                        even,
                        odd,
                        cycle_placed,
                        average: cycle_placed / 2,
                        remaining: cycle_expected.saturating_sub(cycle_placed),
                        excess: cycle_placed.saturating_sub(cycle_expected),
                    })
                })
                .collect();
            let has = |sev: Severity| issues.iter().any(|i| i.severity == sev && i.class_ids.contains(&class.id));
            let status = if has(Severity::Error) {
                PlanningStatus::Invalid
            } else if has(Severity::Incomplete) {
                PlanningStatus::Incomplete
            } else {
                PlanningStatus::Complete
            };
            ClassReport {
                class_id: class.id,
                status,
                total_weekly_expected: subjects.iter().map(|s| s.weekly_expected).sum(),
                total_even: subjects.iter().map(|s| s.even).sum(),
                total_odd: subjects.iter().map(|s| s.odd).sum(),
                total_remaining: subjects.iter().map(|s| s.remaining).sum(),
                subjects,
            }
        })
        .collect();

    let mut lunches = vec![];
    for class in &project.classes {
        for day in 0u8..7 {
            for w in Week::ALL {
                let ls = ctx.day_lessons(class.id, day, w);
                if let crate::constraints::LunchState::Ok { start, end, between_lessons: true } =
                    lunch_for_day(&ls, &project.settings.lunch)
                {
                    lunches.push(LunchBlock { class_id: class.id, week: w, day, start, end });
                }
            }
        }
    }

    let count = |sev| issues.iter().filter(|i| i.severity == sev).count();
    let error_count = count(Severity::Error);
    let incomplete_count = count(Severity::Incomplete);
    let warning_count = count(Severity::Warning);
    let status = if error_count > 0 {
        PlanningStatus::Invalid
    } else if incomplete_count > 0 {
        PlanningStatus::Incomplete
    } else {
        PlanningStatus::Complete
    };
    let teachers: Vec<TeacherReport> = project
        .teachers
        .iter()
        .map(|t| {
            let mut assignments = vec![];
            for c in &project.classes {
                for (&sid, &tid) in &c.assignments {
                    if tid == t.id {
                        let weekly = project.subject(sid).map(|s| project.weekly_expected(c, s)).unwrap_or(0);
                        assignments.push(TeacherAssignment { class_id: c.id, subject_id: sid, weekly });
                    }
                }
            }
            let mut placed = [0; 2];
            for l in &project.lessons {
                if project.lesson_teacher(l) == Some(t.id) {
                    for w in Week::ALL {
                        if l.weeks.includes(w) {
                            placed[w.index()] += l.duration;
                        }
                    }
                }
            }
            let assigned_weekly: Minutes = assignments.iter().map(|a| a.weekly).sum();
            TeacherReport {
                teacher_id: t.id,
                assignments,
                assigned_weekly,
                assigned_cycle: 2 * assigned_weekly,
                placed_even: placed[0],
                placed_odd: placed[1],
                placed_cycle: placed[0] + placed[1],
                target: t.service_target,
                target_gap: t.service_target.map(|g| assigned_weekly as i64 - g as i64),
            }
        })
        .collect();
    let mut unassigned = vec![];
    for c in &project.classes {
        for s in &project.subjects {
            let weekly = project.weekly_expected(c, s);
            if weekly > 0 && !c.assignments.contains_key(&s.id) {
                unassigned.push(UnassignedTeaching { class_id: c.id, subject_id: s.id, weekly });
            }
        }
    }
    let teachers_ready = !project.teachers.is_empty()
        && unassigned.is_empty()
        && !issues.iter().any(|i| {
            i.code == codes::AFFECTATION_INCOMPATIBLE
                || (i.code == codes::REFERENCE_INVALIDE && !i.subject_ids.is_empty() && i.lesson_ids.is_empty())
        });
    Report {
        teachers,
        unassigned,
        teachers_ready,
        status,
        preference_penalty: issues.iter().map(|i| i.penalty).sum(),
        issues,
        classes,
        lunches,
        error_count,
        incomplete_count,
        warning_count,
    }
}

/// Vérifie que tous les cours verrouillés de `base` sont présents à l'identique dans `result`
/// (position, matière, occurrence) et que les salles imposées sont conservées (V2.2 : un
/// cours verrouillé sans salle imposée peut changer de salle ; un cours à salle imposée non
/// verrouillé peut changer d'horaire).
pub fn check_locked_preserved(base: &Project, result: &Project) -> Vec<Issue> {
    // Position verrouillée : position, matière, occurrence et verrou conservés ; la salle
    // peut changer sauf si elle est imposée.
    let same = |a: &Lesson, b: &Lesson| {
        let mut x = b.clone();
        if !a.room_fixed {
            x.room_id = a.room_id;
        }
        *a == x
    };
    let mut out: Vec<Issue> = base
        .lessons
        .iter()
        .filter(|l| l.room_fixed && !l.locked)
        .filter(|l| result.lesson(l.id).is_none_or(|r| r.room_id != l.room_id))
        .map(|l| {
            Issue::error(codes::VERROU_NON_RESPECTE, format!("La salle imposée du cours #{} n'a pas été conservée.", l.id))
                .class(l.class_id)
                .lessons([l.id])
        })
        .collect();
    out.extend(
        base.lessons
            .iter()
            .filter(|l| l.locked)
            .filter(|l| !result.lesson(l.id).is_some_and(|r| same(l, r)))
            .map(|l| {
                Issue::error(
                    codes::VERROU_NON_RESPECTE,
                    format!(
                        "Le cours verrouillé #{} ({} {}) n'a pas été conservé à l'identique.",
                        l.id,
                        crate::time::day_name(l.day),
                        fmt_range(l.start, l.end())
                    ),
                )
                .class(l.class_id)
                .lessons([l.id])
            })
            .collect::<Vec<_>>(),
    );
    out
}
