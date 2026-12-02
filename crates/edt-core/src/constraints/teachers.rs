//! Contraintes liées aux professeurs (V2).

use std::collections::BTreeMap;

use super::hard::{lunch_for_day, LunchState};
use super::{Constraint, ConstraintKind, Context};
use crate::issues::{codes, Issue};
use crate::model::{LunchSettings, Week, WeekPattern};
use crate::time::{day_name, fmt_duration, fmt_range, fmt_time};

/// Affectations cohérentes : le professeur affecté existe et enseigne la matière.
pub struct Assignments;

impl Constraint for Assignments {
    fn id(&self) -> &'static str {
        "assignments"
    }
    fn label(&self) -> &'static str {
        "Affectations compatibles avec les matières des professeurs"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for class in &ctx.project.classes {
            for (&sid, &tid) in &class.assignments {
                let subject = ctx.subject_name(sid);
                match ctx.teachers.get(&tid) {
                    None => out.push(
                        Issue::error(codes::REFERENCE_INVALIDE, format!("{} : l'enseignement de {} est affecté à un professeur inexistant.", class.name, subject))
                            .class(class.id)
                            .subject(sid),
                    ),
                    Some(t) if !t.teaches(sid) => out.push(
                        Issue::error(
                            codes::AFFECTATION_INCOMPATIBLE,
                            format!(
                                "{} : {} est affecté(e) en {} mais cette matière ne figure pas parmi ses matières. Ajoutez-la à ses matières ou choisissez un autre professeur.",
                                class.name, t.name, subject
                            ),
                        )
                        .class(class.id)
                        .subject(sid)
                        .teacher(tid),
                    ),
                    Some(_) => {}
                }
            }
        }
        for g in &ctx.project.groups {
            let classes = ctx.project.audience_classes(crate::model::Audience::Group(g.id));
            for (&sid, gt) in &g.teachings {
                let Some(tid) = gt.teacher_id else { continue };
                let subject = ctx.subject_name(sid);
                match ctx.teachers.get(&tid) {
                    None => out.push(
                        Issue::error(codes::REFERENCE_INVALIDE, format!("{} : l'enseignement de {} est affecté à un professeur inexistant.", g.name, subject))
                            .classes(classes.iter().copied())
                            .subject(sid),
                    ),
                    Some(t) if !t.teaches(sid) => out.push(
                        Issue::error(
                            codes::AFFECTATION_INCOMPATIBLE,
                            format!(
                                "{} : {} est affecté(e) en {} mais cette matière ne figure pas parmi ses matières. Ajoutez-la à ses matières ou choisissez un autre professeur.",
                                g.name, t.name, subject
                            ),
                        )
                        .classes(classes.iter().copied())
                        .subject(sid)
                        .teacher(tid),
                    ),
                    Some(_) => {}
                }
            }
        }
    }
}

/// Cours regroupés par professeur (via les affectations), triés par (jour, début).
fn by_teacher<'a>(ctx: &Context<'a>) -> BTreeMap<u32, Vec<&'a crate::model::Lesson>> {
    let mut map: BTreeMap<u32, Vec<&crate::model::Lesson>> = BTreeMap::new();
    for l in &ctx.project.lessons {
        if let Some(tid) = ctx.project.lesson_teacher(l) {
            if ctx.teachers.contains_key(&tid) {
                map.entry(tid).or_default().push(l);
            }
        }
    }
    for v in map.values_mut() {
        v.sort_by_key(|l| (l.day, l.start, l.id));
    }
    map
}

fn week_suffix(w: Option<Week>) -> String {
    match w {
        None => String::new(),
        Some(w) => format!(" en {}", w.label()),
    }
}

/// Un professeur ne peut pas assurer deux cours simultanément (sur une semaine commune).
pub struct TeacherOverlap;

impl Constraint for TeacherOverlap {
    fn id(&self) -> &'static str {
        "teacher_overlap"
    }
    fn label(&self) -> &'static str {
        "Un professeur n'assure pas deux cours simultanément"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for (tid, lessons) in by_teacher(ctx) {
            for (i, a) in lessons.iter().enumerate() {
                for b in lessons[i + 1..].iter() {
                    if b.day != a.day {
                        break;
                    }
                    // Population commune : déjà signalé par le chevauchement des élèves. Deux
                    // groupes disjoints d'une même classe sont bien signalés ici.
                    if ctx.share_pops(a, b) || !a.weeks.intersects(b.weeks) || !crate::time::overlaps(a.start, a.end(), b.start, b.end()) {
                        continue;
                    }
                    let week = match (a.weeks, b.weeks) {
                        (WeekPattern::Both, WeekPattern::Both) => None,
                        (WeekPattern::Even, _) | (_, WeekPattern::Even) => Some(Week::Even),
                        _ => Some(Week::Odd),
                    };
                    let (start, end) = (a.start.max(b.start), a.end().min(b.end()));
                    out.push(
                        Issue::error(
                            codes::PROF_CHEVAUCHEMENT,
                            format!(
                                "{} a deux cours en même temps le {} de {}{} : {} en {} ({}) et {} en {} ({}).",
                                ctx.teacher_name(tid),
                                day_name(a.day),
                                fmt_range(start, end),
                                week_suffix(week),
                                ctx.subject_name(a.subject_id),
                                ctx.audience_name(a),
                                fmt_range(a.start, a.end()),
                                ctx.subject_name(b.subject_id),
                                ctx.audience_name(b),
                                fmt_range(b.start, b.end())
                            ),
                        )
                        .teacher(tid)
                        .classes(ctx.lesson_classes(a))
                        .classes(ctx.lesson_classes(b))
                        .lessons([a.id, b.id])
                        .slot(a.day, start, end, week),
                    );
                }
            }
        }
    }
}

/// Chaque cours respecte les disponibilités de son professeur (semaines concernées).
pub struct TeacherAvailability;

impl Constraint for TeacherAvailability {
    fn id(&self) -> &'static str {
        "teacher_availability"
    }
    fn label(&self) -> &'static str {
        "Respect des disponibilités des professeurs"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let step = ctx.step();
        for (tid, lessons) in by_teacher(ctx) {
            let t = ctx.teachers[&tid];
            for l in lessons {
                let bad: Vec<Week> = l
                    .weeks
                    .weeks()
                    .iter()
                    .copied()
                    .filter(|&w| (l.start..l.end()).step_by(step as usize).any(|s| !t.is_available(w, l.day, s)))
                    .collect();
                if bad.is_empty() {
                    continue;
                }
                let week = if bad.len() == 2 { None } else { Some(bad[0]) };
                let first = (l.start..l.end())
                    .step_by(step as usize)
                    .find(|&s| bad.iter().any(|&w| !t.is_available(w, l.day, s)))
                    .unwrap_or(l.start);
                out.push(
                    Issue::error(
                        codes::PROF_INDISPONIBLE,
                        format!(
                            "{} est indisponible le {} à {}{} : cours de {} en {} ({}).",
                            t.name,
                            day_name(l.day),
                            fmt_time(first),
                            week_suffix(week),
                            ctx.subject_name(l.subject_id),
                            ctx.audience_name(l),
                            fmt_range(l.start, l.end())
                        ),
                    )
                    .teacher(tid)
                    .classes(ctx.lesson_classes(l))
                    .lessons([l.id])
                    .slot(l.day, l.start, l.end(), week),
                );
            }
        }
    }
}

/// Pause déjeuner des professeurs : règle distincte, désactivée par défaut.
pub struct TeacherLunch;

impl Constraint for TeacherLunch {
    fn id(&self) -> &'static str {
        "teacher_lunch"
    }
    fn label(&self) -> &'static str {
        "Pause déjeuner des professeurs (si activée)"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let rule = &ctx.project.settings.teacher_lunch;
        if !rule.enabled {
            return;
        }
        let lunch = LunchSettings {
            min_duration: rule.min_duration,
            window_start: ctx.project.settings.lunch.window_start,
            window_end: ctx.project.settings.lunch.window_end,
        };
        for (tid, lessons) in by_teacher(ctx) {
            for day in 0u8..7 {
                for w in Week::ALL {
                    let ls: Vec<_> = lessons.iter().copied().filter(|l| l.day == day && l.weeks.includes(w)).collect();
                    if let LunchState::Violated { .. } = lunch_for_day(&ls, &lunch) {
                        out.push(
                            Issue::error(
                                codes::PROF_PAUSE_DEJEUNER,
                                format!(
                                    "{} : le {} ({}), pas de pause d'au moins {} entre {} et {}.",
                                    ctx.teacher_name(tid),
                                    day_name(day),
                                    w.label(),
                                    fmt_duration(lunch.min_duration),
                                    fmt_time(lunch.window_start),
                                    fmt_time(lunch.window_end)
                                ),
                            )
                            .teacher(tid)
                            .lessons(ls.iter().map(|l| l.id))
                            .slot(day, lunch.window_start, lunch.window_end, Some(w)),
                        );
                    }
                }
            }
        }
    }
}
