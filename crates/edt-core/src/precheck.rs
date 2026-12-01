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
}

impl Precheck {
    pub fn global_blocking(&self) -> bool {
        self.global.iter().any(|i| i.severity == Severity::Error)
    }

    pub fn class_blocking(&self, class_id: u32) -> bool {
        self.per_class.get(&class_id).is_some_and(|v| v.iter().any(|i| i.severity == Severity::Error))
    }

    pub fn all_issues(&self) -> Vec<Issue> {
        let mut v = self.global.clone();
        for issues in self.per_class.values() {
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
    let mid = lunch.midday();
    let all = open_minutes(day, step, 0, 24 * 60);
    let morning_only = open_minutes(day, step, 0, mid);
    let afternoon_only = open_minutes(day, step, mid, 24 * 60);
    let mut best = morning_only.max(afternoon_only);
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
    let locked: Vec<Lesson> = project.lessons.iter().filter(|l| l.class_id == class.id && l.locked).cloned().collect();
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

/// Contrôles préalables complets pour les classes visées.
pub fn precheck(project: &Project, class_ids: &[u32]) -> Precheck {
    let global = global_checks(project);
    let mut per_class = BTreeMap::new();
    if global.iter().all(|i| i.severity != Severity::Error) {
        for c in project.classes.iter().filter(|c| class_ids.contains(&c.id)) {
            per_class.insert(c.id, class_checks(project, c));
        }
    }
    Precheck { global, per_class }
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
