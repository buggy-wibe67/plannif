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
    /// Reste à placer : enseignements de la classe entière **et** des groupes qui
    /// comprennent des élèves de la classe (V2.3).
    pub total_remaining: Minutes,
    /// Part de `total_remaining` due aux enseignements de groupes (V2.3).
    #[serde(default)]
    pub groups_remaining: Minutes,
}

/// Volumes des enseignements d'un groupe (V2.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupReport {
    pub group_id: u32,
    pub subjects: Vec<SubjectVolume>,
    pub total_remaining: Minutes,
}

/// Heures reçues par une population élémentaire dans une matière (V2.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PopulationSubject {
    pub subject_id: u32,
    /// Volume hebdomadaire prévu : somme des enseignements (classe entière et groupes)
    /// qui comprennent cette population.
    pub weekly_expected: Minutes,
    /// Volume prévu au niveau de la classe (programme).
    pub programme: Minutes,
    pub even: Minutes,
    pub odd: Minutes,
    pub cycle_placed: Minutes,
}

/// Heures reçues par une population élémentaire (V2.3) : chaque cours suivi compte une
/// fois, qu'il soit de classe entière ou de groupe ; deux cours parallèles de groupes
/// différents ne s'additionnent pas pour un même élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PopulationReport {
    /// Clé de population (identifiant de la classe si elle n'est pas découpée).
    pub pop: u32,
    pub class_id: u32,
    pub name: String,
    pub headcount: Option<u32>,
    pub subjects: Vec<PopulationSubject>,
    pub total_weekly_expected: Minutes,
    pub total_even: Minutes,
    pub total_odd: Minutes,
}

/// Pause déjeuner calculée, affichée dans l'emploi du temps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LunchBlock {
    pub class_id: u32,
    /// Population concernée (V2.3 ; clé de la classe si elle n'est pas découpée).
    #[serde(default)]
    pub pop: u32,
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
    /// Enseignements des groupes (V2.3).
    #[serde(default)]
    pub groups: Vec<GroupReport>,
    /// Heures reçues par population élémentaire (V2.3).
    #[serde(default)]
    pub populations: Vec<PopulationReport>,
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
    /// Groupe (V2.3) : enseignement d'un groupe (compté une fois dans le service).
    #[serde(default)]
    pub group_id: Option<u32>,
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
    #[serde(default)]
    pub group_id: Option<u32>,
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

/// Volume hebdomadaire prévu pour une population dans une matière : somme des
/// enseignements (classe entière et groupes) qui la comprennent.
pub fn pop_weekly(p: &Project, pop: u32, subject_id: u32) -> Minutes {
    let mut total = 0;
    if let Some(c) = p.pop_class(pop) {
        total += p.teaching_weekly(Audience::Class(c), subject_id);
    }
    for g in &p.groups {
        if g.teachings.get(&subject_id).is_some_and(|t| t.weekly > 0) && p.audience_pops(Audience::Group(g.id)).contains(&pop) {
            total += g.teachings[&subject_id].weekly;
        }
    }
    total
}

fn volume(subject_id: u32, weekly: Minutes, lessons: &[&Lesson]) -> SubjectVolume {
    let mut even = 0;
    let mut odd = 0;
    for l in lessons {
        if l.weeks.includes(Week::Even) {
            even += l.duration;
        }
        if l.weeks.includes(Week::Odd) {
            odd += l.duration;
        }
    }
    let cycle_expected = 2 * weekly;
    let cycle_placed = even + odd;
    SubjectVolume {
        subject_id,
        weekly_expected: weekly,
        cycle_expected,
        even,
        odd,
        cycle_placed,
        average: cycle_placed / 2,
        remaining: cycle_expected.saturating_sub(cycle_placed),
        excess: cycle_placed.saturating_sub(cycle_expected),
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

    let groups: Vec<GroupReport> = project
        .groups
        .iter()
        .map(|g| {
            let mut sids: Vec<u32> = g.teachings.keys().copied().collect();
            for l in project.lessons.iter().filter(|l| l.group_id == Some(g.id)) {
                if !sids.contains(&l.subject_id) {
                    sids.push(l.subject_id);
                }
            }
            let subjects: Vec<SubjectVolume> = sids
                .into_iter()
                .filter(|sid| project.subject(*sid).is_some())
                .map(|sid| {
                    let ls: Vec<&Lesson> = project.lessons.iter().filter(|l| l.group_id == Some(g.id) && l.subject_id == sid).collect();
                    volume(sid, project.teaching_weekly(Audience::Group(g.id), sid), &ls)
                })
                .filter(|v| v.weekly_expected > 0 || v.cycle_placed > 0)
                .collect();
            GroupReport { group_id: g.id, total_remaining: subjects.iter().map(|s| s.remaining).sum(), subjects }
        })
        .collect();
    let populations: Vec<PopulationReport> = project
        .all_pops()
        .into_iter()
        .filter_map(|pop| {
            let class = project.class(project.pop_class(pop)?)?;
            let lessons = ctx.by_pop.get(&pop).map(|v| v.as_slice()).unwrap_or(&[]);
            let subjects: Vec<PopulationSubject> = project
                .subjects
                .iter()
                .filter_map(|s| {
                    let v = volume(
                        s.id,
                        pop_weekly(project, pop, s.id),
                        &lessons.iter().copied().filter(|l| l.subject_id == s.id).collect::<Vec<_>>(),
                    );
                    let programme = s.volumes.get(&class.level).copied().unwrap_or(0);
                    (v.weekly_expected > 0 || v.cycle_placed > 0).then_some(PopulationSubject {
                        subject_id: s.id,
                        weekly_expected: v.weekly_expected,
                        programme,
                        even: v.even,
                        odd: v.odd,
                        cycle_placed: v.cycle_placed,
                    })
                })
                .collect();
            Some(PopulationReport {
                pop,
                class_id: class.id,
                name: project.pop_name(pop),
                headcount: project.pop_headcount(pop),
                total_weekly_expected: subjects.iter().map(|s| s.weekly_expected).sum(),
                total_even: subjects.iter().map(|s| s.even).sum(),
                total_odd: subjects.iter().map(|s| s.odd).sum(),
                subjects,
            })
        })
        .collect();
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
            let groups_remaining: Minutes = groups
                .iter()
                .filter(|g| project.audience_classes(Audience::Group(g.group_id)).contains(&class.id))
                .map(|g| g.total_remaining)
                .sum();
            ClassReport {
                class_id: class.id,
                status,
                total_weekly_expected: subjects.iter().map(|s| s.weekly_expected).sum(),
                total_even: subjects.iter().map(|s| s.even).sum(),
                total_odd: subjects.iter().map(|s| s.odd).sum(),
                total_remaining: subjects.iter().map(|s| s.remaining).sum::<Minutes>() + groups_remaining,
                groups_remaining,
                subjects,
            }
        })
        .collect();

    let mut lunches = vec![];
    for pop in project.all_pops() {
        let class_id = ctx.pop_class.get(&pop).copied().unwrap_or(pop);
        for day in 0u8..7 {
            for w in Week::ALL {
                let ls = ctx.pop_day_lessons(pop, day, w);
                if let crate::constraints::LunchState::Ok { start, end, between_lessons: true } =
                    lunch_for_day(&ls, &project.settings.lunch)
                {
                    lunches.push(LunchBlock { class_id, pop, week: w, day, start, end });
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
                        assignments.push(TeacherAssignment { class_id: c.id, group_id: None, subject_id: sid, weekly });
                    }
                }
            }
            // Un enseignement de groupe compte une seule fois, même si le groupe réunit
            // des élèves de plusieurs classes.
            for g in &project.groups {
                for (&sid, gt) in &g.teachings {
                    if gt.teacher_id == Some(t.id) {
                        let class_id = project.audience_main_class(Audience::Group(g.id)).unwrap_or(0);
                        assignments.push(TeacherAssignment { class_id, group_id: Some(g.id), subject_id: sid, weekly: gt.weekly });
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
                unassigned.push(UnassignedTeaching { class_id: c.id, group_id: None, subject_id: s.id, weekly });
            }
        }
    }
    for g in &project.groups {
        for (&sid, gt) in &g.teachings {
            if gt.weekly > 0 && gt.teacher_id.is_none() && project.subject(sid).is_some() {
                let class_id = project.audience_main_class(Audience::Group(g.id)).unwrap_or(0);
                unassigned.push(UnassignedTeaching { class_id, group_id: Some(g.id), subject_id: sid, weekly: gt.weekly });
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
        groups,
        populations,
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
