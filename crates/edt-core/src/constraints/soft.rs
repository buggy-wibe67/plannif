//! Préférences (contraintes souples). Elles produisent des avertissements et une
//! pénalité, mais ne rendent jamais un planning invalide.

use std::collections::BTreeMap;

use super::hard::{lunch_for_day, LunchState};
use super::{Constraint, ConstraintKind, Context};
use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::time::{day_name, fmt_duration, fmt_range, Minutes};

fn warn(code: &str, msg: String) -> Issue {
    Issue::new(code, Severity::Warning, msg)
}

/// Fusionne les avertissements identiques des deux semaines.
fn per_week<F>(mut f: F, out: &mut Vec<Issue>)
where
    F: FnMut(Week) -> Option<(String, Issue)>,
{
    let even = f(Week::Even);
    let odd = f(Week::Odd);
    match (even, odd) {
        (Some((ke, ie)), Some((ko, _))) if ke == ko => {
            let mut i = ie;
            i.message = i.message.replace(" (semaine paire)", "");
            for s in &mut i.slots {
                s.week = None;
            }
            i.penalty *= 2;
            out.push(i);
        }
        (e, o) => {
            out.extend(e.map(|x| x.1));
            out.extend(o.map(|x| x.1));
        }
    }
}

/// Limiter les trous dans la journée (hors pause déjeuner).
pub struct Gaps;

impl Constraint for Gaps {
    fn id(&self) -> &'static str {
        "pref_gaps"
    }
    fn label(&self) -> &'static str {
        "Limiter les trous dans la journée"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Soft
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let lunch = &ctx.project.settings.lunch;
        let step = ctx.step();
        for &class_id in ctx.by_class.keys() {
            per_week(
                |week| {
                    let mut total: Minutes = 0;
                    let mut parts = vec![];
                    let mut issue = warn(codes::PREF_TROUS, String::new()).class(class_id);
                    for day in 0u8..7 {
                        let ls = ctx.day_lessons(class_id, day, week);
                        if ls.len() < 2 {
                            continue;
                        }
                        let pause = match lunch_for_day(&ls, lunch) {
                            LunchState::Ok { start, end, .. } => Some((start, end)),
                            _ => None,
                        };
                        let closed = ctx.project.settings.day(day).map(|d| d.closed_slots.clone()).unwrap_or_default();
                        let mut day_gap = 0;
                        let mut cursor = ls[0].end();
                        for l in &ls[1..] {
                            if l.start > cursor {
                                // Minutes libres du trou, hors pause et hors créneaux fermés.
                                let mut t = cursor;
                                while t < l.start {
                                    let in_pause = pause.is_some_and(|(s, e)| t >= s && t < e);
                                    if !in_pause && !closed.contains(&t) {
                                        day_gap += step;
                                    }
                                    t += step;
                                }
                                if day_gap > 0 {
                                    issue = issue.slot(day, cursor, l.start, Some(week));
                                }
                            }
                            cursor = cursor.max(l.end());
                        }
                        if day_gap > 0 {
                            total += day_gap;
                            parts.push(format!("{} {}", day_name(day), fmt_duration(day_gap)));
                        }
                    }
                    if total == 0 {
                        return None;
                    }
                    issue.message = format!(
                        "{} : {} de trous hors pause déjeuner ({}) ({}).",
                        ctx.class_name(class_id),
                        fmt_duration(total),
                        parts.join(", "),
                        week.label()
                    );
                    issue.penalty = total / step * 3;
                    let key = parts.join(",");
                    Some((key, issue))
                },
                out,
            );
        }
    }
}

/// Équilibrer la charge entre semaine paire et semaine impaire.
pub struct WeekBalance;

impl Constraint for WeekBalance {
    fn id(&self) -> &'static str {
        "pref_week_balance"
    }
    fn label(&self) -> &'static str {
        "Équilibrer la charge entre les deux semaines"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Soft
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let tol = ctx.project.settings.preferences.week_balance_tolerance;
        let step = ctx.step();
        for (&class_id, lessons) in &ctx.by_class {
            let load = |w: Week| -> Minutes { lessons.iter().filter(|l| l.weeks.includes(w)).map(|l| l.duration).sum() };
            let (e, o) = (load(Week::Even), load(Week::Odd));
            let diff = e.abs_diff(o);
            if diff > tol {
                out.push(
                    warn(
                        codes::PREF_EQUILIBRE_SEMAINES,
                        format!(
                            "{} : charge déséquilibrée entre semaine paire ({}) et semaine impaire ({}), écart de {}.",
                            ctx.class_name(class_id),
                            fmt_duration(e),
                            fmt_duration(o),
                            fmt_duration(diff)
                        ),
                    )
                    .class(class_id)
                    .with_penalty(diff / step * 2),
                );
            }
        }
    }
}

/// Répartir chaque matière sur plusieurs jours.
pub struct SubjectSpread;

impl Constraint for SubjectSpread {
    fn id(&self) -> &'static str {
        "pref_subject_spread"
    }
    fn label(&self) -> &'static str {
        "Répartir les matières sur plusieurs jours"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Soft
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for &class_id in ctx.by_class.keys() {
            for day in 0u8..7 {
                per_week(
                    |week| {
                        let ls = ctx.day_lessons(class_id, day, week);
                        let mut by_subject: BTreeMap<u32, Vec<&Lesson>> = BTreeMap::new();
                        for l in ls {
                            by_subject.entry(l.subject_id).or_default().push(l);
                        }
                        let multi: Vec<_> = by_subject.into_iter().filter(|(_, v)| v.len() > 1).collect();
                        if multi.is_empty() {
                            return None;
                        }
                        let mut issue = warn(codes::PREF_MATIERE_MEME_JOUR, String::new()).class(class_id);
                        let mut names = vec![];
                        for (sid, v) in &multi {
                            names.push(format!("{} ({} séances)", ctx.subject_name(*sid), v.len()));
                            issue = issue.subject(*sid).lessons(v.iter().map(|l| l.id));
                            for l in v {
                                issue = issue.slot(day, l.start, l.end(), Some(week));
                            }
                        }
                        issue.message = format!(
                            "{} : le {}, plusieurs séances de la même matière : {} (semaine paire).",
                            ctx.class_name(class_id),
                            day_name(day),
                            names.join(", ")
                        );
                        if week == Week::Odd {
                            issue.message = issue.message.replace("(semaine paire)", "(semaine impaire)");
                        }
                        issue.penalty = multi.len() as u32 * 4;
                        Some((names.join(","), issue))
                    },
                    out,
                );
            }
        }
    }
}

/// Éviter les journées inutilement étalées : peu d'heures réparties sur une longue amplitude.
pub struct SpreadDays;

/// Une journée de 2h de cours ou moins étalée sur 4h ou plus est signalée.
const LIGHT_DAY: Minutes = 120;
const LONG_SPAN: Minutes = 240;

impl Constraint for SpreadDays {
    fn id(&self) -> &'static str {
        "pref_spread_days"
    }
    fn label(&self) -> &'static str {
        "Éviter les journées inutilement étalées"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Soft
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let step = ctx.step();
        for &class_id in ctx.by_class.keys() {
            for day in 0u8..7 {
                per_week(
                    |week| {
                        let ls = ctx.day_lessons(class_id, day, week);
                        if ls.len() < 2 {
                            return None;
                        }
                        let first = ls.iter().map(|l| l.start).min()?;
                        let last = ls.iter().map(|l| l.end()).max()?;
                        let busy: Minutes = ls.iter().map(|l| l.duration).sum();
                        let span = last - first;
                        if busy > LIGHT_DAY || span < LONG_SPAN {
                            return None;
                        }
                        let issue = warn(
                            codes::PREF_JOURNEE_ETALEE,
                            format!(
                                "{} : le {} ({}), seulement {} de cours étalées sur {} ({}).",
                                ctx.class_name(class_id),
                                day_name(day),
                                week.label(),
                                fmt_duration(busy),
                                fmt_duration(span),
                                fmt_range(first, last)
                            ),
                        )
                        .class(class_id)
                        .slot(day, first, last, Some(week))
                        .with_penalty((span - busy) / step);
                        Some((format!("{first}-{last}-{busy}"), issue))
                    },
                    out,
                );
            }
        }
    }
}
