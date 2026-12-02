//! Contrôles préalables à la génération : cohérence des paramètres, capacités
//! horaires évidentes, compatibilité volumes / durées et cours verrouillés.
//!
//! Une erreur de ces contrôles est une **impossibilité démontrée** (ou un
//! paramétrage incohérent) : la recherche n'est pas nécessaire pour la constater.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::time::{day_name, fmt_duration, fmt_range, fmt_time, Minutes};
use crate::validate::hard_issues;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Precheck {
    /// Problèmes de paramétrage global : bloquent toute génération s'ils sont des erreurs.
    pub global: Vec<Issue>,
    /// Problèmes propres à chaque classe (erreur = impossibilité démontrée pour la classe).
    pub per_class: BTreeMap<u32, Vec<Issue>>,
    /// Problèmes propres à chaque professeur (mode avec professeurs). Une erreur bloque
    /// uniquement la composante des classes de ce professeur, pas toute la génération.
    #[serde(default)]
    pub per_teacher: BTreeMap<u32, Vec<Issue>>,
    /// Professeurs dont la charge dépasse les disponibilités (détail pour l'interface).
    #[serde(default)]
    pub capacity: Vec<TeacherCapacity>,
}

/// Charge d'un professeur supérieure à ses disponibilités : **preuve** d'impossibilité
/// (chaque créneau disponible ne peut accueillir qu'un cours du professeur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeacherCapacity {
    pub teacher_id: u32,
    pub teacher_name: String,
    /// Heures restant à placer sur le cycle (cours verrouillés et autres classes déduits).
    pub needed_minutes: Minutes,
    /// Créneaux ouverts, disponibles et libres du professeur sur le cycle.
    pub available_minutes: Minutes,
    /// Créneaux ouverts de l'établissement sur le cycle.
    pub open_minutes: Minutes,
    /// Indisponibilités déclarées sur des créneaux ouverts, sur le cycle.
    pub unavailable_minutes: Minutes,
    /// Enseignements concernés (classes du périmètre).
    pub teachings: Vec<CapacityTeaching>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapacityTeaching {
    pub class_id: u32,
    pub class_name: String,
    pub subject_id: u32,
    pub subject_name: String,
    /// Volume restant sur le cycle.
    pub minutes: Minutes,
}

impl Precheck {
    pub fn global_blocking(&self) -> bool {
        self.global.iter().any(|i| i.severity == Severity::Error)
    }

    pub fn class_blocking(&self, class_id: u32) -> bool {
        self.per_class.get(&class_id).is_some_and(|v| v.iter().any(|i| i.severity == Severity::Error))
    }

    pub fn teacher_blocking(&self, teacher_id: u32) -> bool {
        self.per_teacher.get(&teacher_id).is_some_and(|v| v.iter().any(|i| i.severity == Severity::Error))
    }

    pub fn all_issues(&self) -> Vec<Issue> {
        let mut v = self.global.clone();
        for issues in self.per_class.values() {
            v.extend(issues.iter().cloned());
        }
        for issues in self.per_teacher.values() {
            v.extend(issues.iter().cloned());
        }
        v
    }
}

/// Minutes ouvertes d'un jour dans [from, to).
fn open_minutes(day: &DayConfig, step: Minutes, from: Minutes, to: Minutes) -> Minutes {
    let mut t = day.start;
    let mut n = 0;
    while t + step <= day.end {
        if t >= from && t + step <= to && day.slot_open(t, step) {
            n += step;
        }
        t += step;
    }
    n
}

/// Borne supérieure du nombre de minutes de cours plaçables un jour donné,
/// compte tenu de la pause déjeuner obligatoire.
pub fn day_capacity(day: &DayConfig, step: Minutes, lunch: &LunchSettings) -> Minutes {
    if !day.enabled {
        return 0;
    }
    // Toute journée avec cours doit laisser une plage libre de `min_duration` dans la
    // fenêtre : on retire le minimum de minutes ouvertes qu'une telle plage peut couvrir.
    let all = open_minutes(day, step, 0, 24 * 60);
    let mut best = 0;
    if lunch.window_end >= lunch.window_start + lunch.min_duration {
        let mut g = lunch.window_start;
        let mut min_lost = Minutes::MAX;
        while g + lunch.min_duration <= lunch.window_end {
            min_lost = min_lost.min(open_minutes(day, step, g, g + lunch.min_duration));
            g += step;
        }
        best = best.max(all - min_lost);
    }
    best
}

/// Plus petit ensemble des sommes atteignables avec des durées (somme de pièces).
fn reachable(target: Minutes, coins: &[Minutes]) -> bool {
    if target == 0 {
        return true;
    }
    if coins.is_empty() {
        return false;
    }
    let g = coins.iter().copied().fold(0, gcd);
    if g == 0 || target % g != 0 {
        return false;
    }
    let n = (target / g) as usize;
    let cs: Vec<usize> = coins.iter().map(|c| (c / g) as usize).collect();
    let mut dp = vec![false; n + 1];
    dp[0] = true;
    for i in 1..=n {
        dp[i] = cs.iter().any(|&c| c <= i && dp[i - c]);
    }
    dp[n]
}

fn gcd(a: Minutes, b: Minutes) -> Minutes {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

pub fn global_checks(project: &Project) -> Vec<Issue> {
    let s = &project.settings;
    let mut out = vec![];
    let step = s.grid_step;
    if step == 0 || 60 % step != 0 {
        out.push(Issue::error(codes::PARAM_GRILLE, "Le pas de la grille doit diviser une heure (15, 30 ou 60 minutes)."));
        return out;
    }
    let mut any_open = false;
    for d in s.enabled_days() {
        if d.start >= d.end || d.start % step != 0 || d.end % step != 0 {
            out.push(Issue::error(
                codes::PARAM_JOURS,
                format!("Horaires du {} incohérents ({}).", day_name(d.day), fmt_range(d.start, d.end)),
            ));
        }
        if open_minutes(d, step, 0, 24 * 60) > 0 {
            any_open = true;
        }
    }
    if !any_open {
        out.push(Issue::error(codes::PARAM_JOURS, "Aucun jour ne comporte de créneau ouvert."));
    }
    let l = &s.lunch;
    if l.min_duration == 0 || l.min_duration % step != 0 || l.window_start % step != 0 || l.window_end % step != 0 {
        out.push(Issue::error(
            codes::PARAM_DEJEUNER,
            format!("La durée minimale et la fenêtre de la pause déjeuner doivent être des multiples de {}.", fmt_duration(step)),
        ));
    } else if l.window_end < l.window_start + l.min_duration {
        out.push(Issue::error(
            codes::PARAM_DEJEUNER,
            format!(
                "La pause déjeuner est impossible : la fenêtre {} ({}) est plus courte que la durée minimale demandée ({}). \
                 Toute journée avec des cours le matin et l'après-midi serait invalide. Élargissez la fenêtre ou réduisez la durée minimale.",
                fmt_range(l.window_start, l.window_end),
                fmt_duration(l.window_end.saturating_sub(l.window_start)),
                fmt_duration(l.min_duration)
            ),
        ));
    }
    for d in s.enabled_days() {
        if d.start > l.window_end || d.end < l.window_start {
            out.push(Issue::new(
                codes::PARAM_DEJEUNER_HORS_OUVERTURE,
                Severity::Warning,
                format!(
                    "Le {} ({}) ne recouvre pas la fenêtre déjeuner {} : la pause n'y sera jamais nécessaire.",
                    day_name(d.day),
                    fmt_range(d.start, d.end),
                    fmt_range(l.window_start, l.window_end)
                ),
            ));
        }
    }
    out
}

/// Contrôles d'une classe (cours verrouillés, volumes, durées, capacités).
pub fn class_checks(project: &Project, class: &Class) -> Vec<Issue> {
    let s = &project.settings;
    let step = s.grid_step.max(1);
    let mut out = vec![];

    // Cours verrouillés : cohérents entre eux et avec les règles.
    let locked: Vec<Lesson> = project.lessons.iter().filter(|l| l.class_id == class.id && (l.locked || l.room_fixed)).cloned().collect();
    let mut locked_only = project.clone();
    locked_only.lessons = locked.clone();
    locked_only.classes.retain(|c| c.id == class.id);
    for i in hard_issues(&locked_only) {
        match i.severity {
            Severity::Error if i.code == codes::VOLUME_DEPASSE => {
                let mut i = i;
                i.code = codes::VERROU_DEPASSE.into();
                i.message = format!("Cours verrouillés : {}", i.message);
                out.push(i);
            }
            Severity::Error => {
                let mut i = i;
                i.message = format!("Cours verrouillés incompatibles avec les règles : {}", i.message);
                i.code = codes::VERROU_INVALIDE.into();
                out.push(i);
            }
            _ => {}
        }
    }

    // Volumes et durées par matière.
    let mut total_needed = 0;
    for subject in &project.subjects {
        let expected = project.cycle_expected(class, subject);
        let locked_min: Minutes = locked.iter().filter(|l| l.subject_id == subject.id).map(|l| l.duration * l.weeks.multiplicity()).sum();
        let needed = expected.saturating_sub(locked_min);
        if needed == 0 {
            continue;
        }
        total_needed += needed;
        // Mode avec salles : au moins une salle compatible, active et assez grande.
        if s.rooms.enabled {
            let ok = project
                .compatible_rooms(class.id, subject.id)
                .iter()
                .any(|r| !matches!((r.capacity, class.headcount), (Some(cap), Some(n)) if n > cap));
            if !ok {
                out.push(
                    Issue::error(
                        codes::SALLE_AUCUNE_COMPATIBLE,
                        format!(
                            "{} : aucune salle active, compatible ({}) et assez grande{} pour {}.",
                            class.name,
                            if subject.room_kinds.is_empty() {
                                "tout type".to_string()
                            } else {
                                subject.room_kinds.iter().map(|k| k.label()).collect::<Vec<_>>().join(" ou ")
                            },
                            class.headcount.map(|n| format!(" ({n} élèves)")).unwrap_or_default(),
                            subject.name
                        ),
                    )
                    .class(class.id)
                    .subject(subject.id),
                );
            }
        }
        let rules: Vec<&DurationRule> = subject.enabled_rules().collect();
        if rules.is_empty() {
            out.push(
                Issue::error(
                    codes::MATIERE_SANS_DUREE,
                    format!(
                        "{} : {} doit être enseignée ({} sur le cycle) mais aucune durée de séance n'est autorisée.",
                        class.name,
                        subject.name,
                        fmt_duration(needed)
                    ),
                )
                .class(class.id)
                .subject(subject.id),
            );
            continue;
        }
        if needed % step != 0 {
            out.push(
                Issue::error(
                    codes::VOLUME_NON_ALIGNE,
                    format!(
                        "{} : le volume restant de {} ({}) n'est pas un multiple du pas de {}.",
                        class.name,
                        subject.name,
                        fmt_duration(needed),
                        fmt_duration(step)
                    ),
                )
                .class(class.id)
                .subject(subject.id),
            );
            continue;
        }
        let coins: Vec<Minutes> = rules.iter().map(|r| r.minutes).collect();
        if !reachable(needed, &coins) {
            let list: Vec<String> = coins.iter().map(|&c| fmt_duration(c)).collect();
            out.push(
                Issue::error(
                    codes::VOLUME_INCOMPATIBLE_DUREES,
                    format!(
                        "{} : {} de {} à placer sur le cycle ne peuvent pas être obtenues avec les durées autorisées ({}).",
                        class.name,
                        fmt_duration(needed),
                        subject.name,
                        list.join(", ")
                    ),
                )
                .class(class.id)
                .subject(subject.id),
            );
            continue;
        }
        // Capacité propre à la matière quand toutes ses durées ont des heures de fin imposées.
        if rules.iter().all(|r| !r.allowed_ends.is_empty()) {
            let mut max_cycle = 0;
            for r in &rules {
                for d in s.enabled_days() {
                    for &end in &r.allowed_ends {
                        if end < r.minutes {
                            continue;
                        }
                        let start = end - r.minutes;
                        let ok = (start..end).step_by(step as usize).all(|t| d.slot_open(t, step));
                        if ok && start % step == 0 {
                            max_cycle += 2 * r.minutes;
                        }
                    }
                }
            }
            if needed > max_cycle {
                let ends: Vec<String> = rules.iter().flat_map(|r| r.allowed_ends.iter().map(|&e| fmt_time(e))).collect();
                out.push(
                    Issue::error(
                        codes::CAPACITE_MATIERE,
                        format!(
                            "{} : {} à placer en {} sur le cycle, mais les séances autorisées (fin imposée à {}) permettent au plus {}.",
                            class.name,
                            fmt_duration(needed),
                            subject.name,
                            ends.join(", "),
                            fmt_duration(max_cycle)
                        ),
                    )
                    .class(class.id)
                    .subject(subject.id),
                );
            }
        }
    }

    // Capacité horaire globale de la classe (borne supérieure tenant compte du déjeuner).
    let mut capacity = 0;
    for d in s.enabled_days() {
        let cap = day_capacity(d, step, &s.lunch);
        for w in Week::ALL {
            let used: Minutes = locked.iter().filter(|l| l.day == d.day && l.weeks.includes(w)).map(|l| l.duration).sum();
            capacity += cap.saturating_sub(used);
        }
    }
    if total_needed > capacity {
        out.push(
            Issue::error(
                codes::CAPACITE_INSUFFISANTE,
                format!(
                    "{} : {} restent à placer sur le cycle de deux semaines, mais les créneaux ouverts (pause déjeuner déduite) en offrent au plus {}.",
                    class.name,
                    fmt_duration(total_needed),
                    fmt_duration(capacity)
                ),
            )
            .class(class.id),
        );
    }
    out
}

/// Contrôles préalables complets pour les classes visées (mode « classes seules »).
pub fn precheck(project: &Project, class_ids: &[u32]) -> Precheck {
    precheck_mode(project, class_ids, GenerationMode::ClassesOnly)
}

/// Le code concerne-t-il les professeurs ?
pub fn is_teacher_code(code: &str) -> bool {
    code.starts_with("PROF_")
        || code == codes::AFFECTATION_INCOMPATIBLE
        || code == codes::AFFECTATION_MANQUANTE
        || code == codes::CAPACITE_PROFESSEUR
}

/// Contrôles préalables pour un mode de génération donné.
pub fn precheck_mode(project: &Project, class_ids: &[u32], mode: GenerationMode) -> Precheck {
    let mut global = global_checks(project);
    let mut per_class = BTreeMap::new();
    if global.iter().all(|i| i.severity != Severity::Error) {
        for c in project.classes.iter().filter(|c| class_ids.contains(&c.id)) {
            per_class.insert(c.id, class_checks(project, c));
        }
        global.extend(locked_cross_checks(project, class_ids, mode));
        if mode == GenerationMode::WithTeachers {
            let (issues, capacity) = teacher_checks(project, class_ids);
            let mut per_teacher: BTreeMap<u32, Vec<Issue>> = BTreeMap::new();
            for i in issues {
                match i.teacher_ids.first() {
                    Some(&t) => per_teacher.entry(t).or_default().push(i),
                    None => match i.class_ids.first() {
                        Some(&c) => per_class.entry(c).or_insert_with(Vec::new).push(i),
                        None => global.push(i),
                    },
                }
            }
            return Precheck { global, per_class, per_teacher, capacity };
        }
    }
    Precheck { global, per_class, per_teacher: BTreeMap::new(), capacity: vec![] }
}

/// Cours conservés par une génération des classes `scope` : cours des autres classes,
/// cours verrouillés et cours à salle imposée (V2.2 : la recherche ne déplace pas encore
/// les cours avec leur salle ; un cours à salle imposée garde donc aussi sa position).
pub fn fixed_lessons<'a>(project: &'a Project, scope: &[u32]) -> Vec<&'a Lesson> {
    project.lessons.iter().filter(|l| !scope.contains(&l.class_id) || l.locked || l.room_fixed).collect()
}

/// Conflits entre cours verrouillés de classes différentes (ou avec les cours conservés
/// des autres classes), notamment via un professeur commun.
fn locked_cross_checks(project: &Project, scope: &[u32], mode: GenerationMode) -> Vec<Issue> {
    let locked: Vec<u32> =
        project.lessons.iter().filter(|l| (l.locked || l.room_fixed) && scope.contains(&l.class_id)).map(|l| l.id).collect();
    if locked.is_empty() {
        return vec![];
    }
    let mut fixed = project.clone();
    fixed.lessons = fixed_lessons(project, scope).into_iter().cloned().collect();
    hard_issues(&fixed)
        .into_iter()
        .filter(|i| i.severity == Severity::Error && i.lesson_ids.iter().any(|id| locked.contains(id)))
        // Les problèmes propres à une classe sont déjà signalés par `class_checks`.
        .filter(|i| i.class_ids.len() > 1 || is_teacher_code(&i.code))
        .filter(|i| mode == GenerationMode::WithTeachers || !is_teacher_code(&i.code))
        .map(|mut i| {
            i.message = format!("Cours verrouillés incompatibles : {}", i.message);
            i.code = codes::VERROU_INVALIDE.into();
            i
        })
        .collect()
}

/// Contrôles propres aux professeurs (mode « avec professeurs »).
fn teacher_checks(project: &Project, scope: &[u32]) -> (Vec<Issue>, Vec<TeacherCapacity>) {
    let s = &project.settings;
    let step = s.grid_step.max(1);
    let mut out = vec![];
    let fixed = fixed_lessons(project, scope);
    // Besoin restant par professeur (cycle) et enseignements concernés.
    let mut need: BTreeMap<u32, Minutes> = BTreeMap::new();
    let mut teachings: BTreeMap<u32, Vec<CapacityTeaching>> = BTreeMap::new();
    let mut capacity = vec![];
    for class in project.classes.iter().filter(|c| scope.contains(&c.id)) {
        let mut missing = vec![];
        for subject in &project.subjects {
            let expected = project.cycle_expected(class, subject);
            if expected == 0 {
                continue;
            }
            let locked: Minutes = fixed
                .iter()
                .filter(|l| l.class_id == class.id && l.subject_id == subject.id)
                .map(|l| l.duration * l.weeks.multiplicity())
                .sum();
            let remaining = expected.saturating_sub(locked);
            let Some(&tid) = class.assignments.get(&subject.id) else {
                missing.push(subject.short_name.clone());
                continue;
            };
            let Some(t) = project.teacher(tid) else { continue };
            if !t.teaches(subject.id) {
                out.push(
                    Issue::error(
                        codes::AFFECTATION_INCOMPATIBLE,
                        format!(
                            "{} : {} est affecté(e) en {} sans enseigner cette matière. Corrigez l'affectation avant de générer.",
                            class.name, t.name, subject.name
                        ),
                    )
                    .class(class.id)
                    .subject(subject.id)
                    .teacher(tid),
                );
            }
            *need.entry(tid).or_default() += remaining;
            if remaining > 0 {
                teachings.entry(tid).or_default().push(CapacityTeaching {
                    class_id: class.id,
                    class_name: class.name.clone(),
                    subject_id: subject.id,
                    subject_name: subject.name.clone(),
                    minutes: remaining,
                });
            }
            if remaining == 0 {
                continue;
            }
            // Au moins un placement possible compte tenu des disponibilités.
            let possible = subject.enabled_rules().any(|r| {
                s.enabled_days().any(|d| {
                    let mut st = d.start;
                    while st + r.minutes <= d.end {
                        let ok = r.allows_end(st + r.minutes)
                            && Week::ALL.iter().any(|&w| {
                                (st..st + r.minutes).step_by(step as usize).all(|x| d.slot_open(x, step) && t.is_available(w, d.day, x))
                            });
                        if ok {
                            return true;
                        }
                        st += step;
                    }
                    false
                })
            });
            if !possible {
                out.push(
                    Issue::error(
                        codes::PROF_AUCUN_CRENEAU,
                        format!(
                            "{} : aucune séance de {} ne peut être placée avec les disponibilités de {} et les durées autorisées.",
                            class.name, subject.name, t.name
                        ),
                    )
                    .class(class.id)
                    .subject(subject.id)
                    .teacher(tid),
                );
            }
        }
        if !missing.is_empty() {
            out.push(
                Issue::new(
                    codes::AFFECTATION_MANQUANTE,
                    Severity::Warning,
                    format!("{} : {} enseignement(s) sans professeur ({}).", class.name, missing.len(), missing.join(", ")),
                )
                .class(class.id),
            );
        }
    }
    // Charge affectée par rapport aux disponibilités.
    for (tid, needed) in need {
        let Some(t) = project.teacher(tid) else { continue };
        if needed == 0 {
            continue;
        }
        let mut available = 0;
        let mut open = 0;
        let mut unavailable = 0;
        for d in s.enabled_days() {
            for w in Week::ALL {
                let mut x = d.start;
                while x + step <= d.end {
                    let busy = fixed.iter().any(|l| {
                        l.day == d.day && l.weeks.includes(w) && l.start <= x && x < l.end() && project.lesson_teacher(l) == Some(tid)
                    });
                    if d.slot_open(x, step) {
                        open += step;
                        if !t.is_available(w, d.day, x) {
                            unavailable += step;
                        } else if !busy {
                            available += step;
                        }
                    }
                    x += step;
                }
            }
        }
        if needed > available {
            let list = teachings.remove(&tid).unwrap_or_default();
            let mut classes: Vec<String> = list.iter().map(|x| x.class_name.clone()).collect();
            classes.dedup();
            let mut issue = Issue::error(
                codes::CAPACITE_PROFESSEUR,
                format!(
                    "{} doit assurer {} sur le cycle ({}) mais ne dispose que de {} de créneaux disponibles et libres (sur {} ouverts, {} indisponibles). Impossibilité démontrée pour ces classes.",
                    t.name,
                    fmt_duration(needed),
                    classes.join(", "),
                    fmt_duration(available),
                    fmt_duration(open),
                    fmt_duration(unavailable)
                ),
            )
            .teacher(tid);
            for x in &list {
                issue = issue.class(x.class_id);
            }
            out.push(issue);
            capacity.push(TeacherCapacity {
                teacher_id: tid,
                teacher_name: t.name.clone(),
                needed_minutes: needed,
                available_minutes: available,
                open_minutes: open,
                unavailable_minutes: unavailable,
                teachings: list,
            });
        }
    }
    (out, capacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coin_reachability() {
        assert!(reachable(180, &[60]));
        assert!(reachable(180, &[60, 90]));
        assert!(!reachable(90, &[60, 120]));
        assert!(reachable(0, &[]));
        assert!(!reachable(60, &[]));
    }
}
