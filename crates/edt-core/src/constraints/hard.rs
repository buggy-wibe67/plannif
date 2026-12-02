//! Contraintes obligatoires.

use super::{Constraint, ConstraintKind, Context};
use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::time::{day_name, fmt_duration, fmt_range, fmt_time, Minutes};

/// Références valides (classe et matière existantes).
pub struct References;

impl Constraint for References {
    fn id(&self) -> &'static str {
        "references"
    }
    fn label(&self) -> &'static str {
        "Références de classe et de matière valides"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for l in &ctx.project.lessons {
            if !ctx.classes.contains_key(&l.class_id) {
                out.push(
                    Issue::error(codes::REFERENCE_INVALIDE, format!("Le cours #{} fait référence à une classe inexistante.", l.id))
                        .lessons([l.id]),
                );
            }
            if let Some(g) = l.group_id {
                if ctx.project.group(g).is_none() {
                    out.push(
                        Issue::error(codes::REFERENCE_INVALIDE, format!("Le cours #{} fait référence à un groupe inexistant.", l.id))
                            .class(l.class_id)
                            .lessons([l.id]),
                    );
                }
            }
            if let Some(a) = l.align_id {
                if ctx.project.alignment(a).is_none() {
                    out.push(
                        Issue::error(codes::REFERENCE_INVALIDE, format!("Le cours #{} fait référence à un alignement inexistant.", l.id))
                            .class(l.class_id)
                            .lessons([l.id]),
                    );
                }
            }
            if !ctx.subjects.contains_key(&l.subject_id) {
                out.push(
                    Issue::error(
                        codes::REFERENCE_INVALIDE,
                        format!("Le cours #{} de {} fait référence à une matière inexistante.", l.id, ctx.audience_name(l)),
                    )
                    .class(l.class_id)
                    .lessons([l.id]),
                );
            }
        }
    }
}

/// Respect de la grille, des jours et des créneaux ouverts.
pub struct OpenSlots;

impl Constraint for OpenSlots {
    fn id(&self) -> &'static str {
        "open_slots"
    }
    fn label(&self) -> &'static str {
        "Respect de la grille, des jours et des créneaux ouverts"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let step = ctx.step();
        let settings = &ctx.project.settings;
        for l in &ctx.project.lessons {
            let who = format!(
                "{} ({}, {} {})",
                ctx.subject_name(l.subject_id),
                ctx.audience_name(l),
                day_name(l.day),
                fmt_range(l.start, l.end())
            );
            let classes = ctx.lesson_classes(l);
            let base = |code: &str, msg: String| {
                Issue::error(code, msg).classes(classes.iter().copied()).lessons([l.id]).subject(l.subject_id).slot(
                    l.day,
                    l.start,
                    l.end(),
                    None,
                )
            };
            if l.duration == 0 || l.start % step != 0 || l.duration % step != 0 {
                out.push(base(
                    codes::HORS_GRILLE,
                    format!(
                        "Le cours {who} n'est pas aligné sur la grille de {} : début et durée doivent être des multiples du pas.",
                        fmt_duration(step)
                    ),
                ));
                continue;
            }
            let Some(day) = settings.day(l.day).filter(|d| d.enabled) else {
                out.push(base(codes::JOUR_FERME, format!("Le cours {who} est placé un jour non travaillé.")));
                continue;
            };
            if l.start < day.start || l.end() > day.end {
                out.push(base(
                    codes::HORS_HORAIRES,
                    format!("Le cours {who} dépasse les horaires d'ouverture du {} ({}).", day_name(l.day), fmt_range(day.start, day.end)),
                ));
                continue;
            }
            let closed: Vec<Minutes> = (l.start..l.end()).step_by(step as usize).filter(|t| day.closed_slots.contains(t)).collect();
            if let Some(&first) = closed.first() {
                out.push(base(codes::CRENEAU_FERME, format!("Le cours {who} occupe un créneau fermé (à partir de {}).", fmt_time(first))));
            }
        }
    }
}

/// Durées de séance autorisées par matière (et heures de fin imposées).
pub struct Durations;

impl Constraint for Durations {
    fn id(&self) -> &'static str {
        "durations"
    }
    fn label(&self) -> &'static str {
        "Durées de séance autorisées"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for l in &ctx.project.lessons {
            let Some(subject) = ctx.subjects.get(&l.subject_id) else { continue };
            let classes = ctx.lesson_classes(l);
            let issue = |code: &str, msg: String| {
                Issue::error(code, msg).classes(classes.iter().copied()).lessons([l.id]).subject(l.subject_id).slot(
                    l.day,
                    l.start,
                    l.end(),
                    None,
                )
            };
            // Durée propre à l'enseignement (règle particulière) : acceptée pour lui seul ;
            // une heure de fin imposée par la matière pour cette durée reste exigée.
            let own = crate::teaching_rules::duration_from_rule(ctx.project, l);
            match subject.rule(l.duration) {
                None if own => {}
                None => {
                    let allowed: Vec<String> = subject.enabled_rules().map(|r| fmt_duration(r.minutes)).collect();
                    out.push(issue(
                        codes::DUREE_NON_AUTORISEE,
                        format!(
                            "Une séance de {} n'est pas autorisée en {} ({}). Durées autorisées : {}.",
                            fmt_duration(l.duration),
                            subject.name,
                            ctx.audience_name(l),
                            if allowed.is_empty() { "aucune".to_string() } else { allowed.join(", ") }
                        ),
                    ));
                }
                Some(rule) if !rule.allows_end(l.end()) => {
                    let ends: Vec<String> = rule.allowed_ends.iter().map(|&e| fmt_time(e)).collect();
                    out.push(issue(
                        codes::FIN_DE_SEANCE_NON_AUTORISEE,
                        format!(
                            "Une séance de {} de {} ({}) doit se terminer à {} ; elle se termine à {}.",
                            fmt_duration(l.duration),
                            subject.name,
                            ctx.audience_name(l),
                            ends.join(" ou "),
                            fmt_time(l.end())
                        ),
                    ));
                }
                Some(_) => {}
            }
        }
    }
}

/// Aucun chevauchement pour une même classe, sur les semaines réellement concernées.
pub struct NoOverlap;

impl Constraint for NoOverlap {
    fn id(&self) -> &'static str {
        "no_overlap"
    }
    fn label(&self) -> &'static str {
        "Aucun chevauchement pour une même classe"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        // V2.3 : deux cours sont en conflit s'ils ont au moins une population commune
        // (classe entière contre sous-groupe, groupes qui se recoupent…). Chaque paire n'est
        // signalée qu'une fois, avec les populations concernées.
        let mut seen = std::collections::HashSet::new();
        for lessons in ctx.by_pop.values() {
            for (i, a) in lessons.iter().enumerate() {
                for b in lessons[i + 1..].iter() {
                    if b.day != a.day {
                        break; // triés par jour puis début
                    }
                    if !a.overlaps_in_time(b) || !seen.insert((a.id.min(b.id), a.id.max(b.id))) {
                        continue;
                    }
                    let shared: Vec<u32> = ctx.pops(a).iter().copied().filter(|p| ctx.pops(b).contains(p)).collect();
                    let classes: Vec<u32> = shared.iter().filter_map(|p| ctx.pop_class.get(p).copied()).collect();
                    let week = match (a.weeks, b.weeks) {
                        (WeekPattern::Both, WeekPattern::Both) => None,
                        (WeekPattern::Even, _) | (_, WeekPattern::Even) => Some(Week::Even),
                        _ => Some(Week::Odd),
                    };
                    let start = a.start.max(b.start);
                    let end = a.end().min(b.end());
                    let who = |l: &Lesson| {
                        if l.group_id.is_some() {
                            format!("{} — {}", ctx.subject_name(l.subject_id), ctx.audience_name(l))
                        } else {
                            ctx.subject_name(l.subject_id)
                        }
                    };
                    out.push(
                        Issue::error(
                            codes::CHEVAUCHEMENT,
                            format!(
                                "{} : {} ({}) et {} ({}) se chevauchent le {} de {}{}.",
                                ctx.pops_label(&shared),
                                who(a),
                                fmt_range(a.start, a.end()),
                                who(b),
                                fmt_range(b.start, b.end()),
                                day_name(a.day),
                                fmt_range(start, end),
                                match week {
                                    None => String::new(),
                                    Some(w) => format!(" en {}", w.label()),
                                }
                            ),
                        )
                        .classes(classes)
                        .lessons([a.id, b.id])
                        .slot(a.day, start, end, week),
                    );
                }
            }
        }
    }
}

/// Résultat de l'analyse du déjeuner pour une classe, un jour et une semaine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LunchState {
    /// Aucun cours ce jour-là.
    NotNeeded,
    /// Pause respectée : plus longue plage libre dans la fenêtre. `between_lessons` indique
    /// qu'elle sépare des cours (journée complète) : elle est alors affichée ; pour une
    /// demi-journée (plage avant le premier ou après le dernier cours), rien n'est affiché.
    Ok { start: Minutes, end: Minutes, between_lessons: bool },
    /// Pause impossible : plus longue plage libre trouvée (éventuellement vide).
    Violated { longest: Option<(Minutes, Minutes)> },
}

/// Analyse du déjeuner à partir des cours d'une journée (une classe ou un professeur, une semaine).
///
/// Règle : dès qu'une journée comporte au moins un cours, il doit exister une plage libre
/// continue d'au moins `min_duration` entièrement comprise dans la fenêtre
/// `[window_start, window_end]`. Cette plage peut se situer entre deux cours, avant le
/// premier cours ou après le dernier (demi-journée). Aucune notion de « milieu de journée ».
pub fn lunch_for_day(lessons: &[&Lesson], lunch: &LunchSettings) -> LunchState {
    if lessons.is_empty() {
        return LunchState::NotNeeded;
    }
    // Plages libres dans la fenêtre [window_start, window_end].
    let mut busy: Vec<(Minutes, Minutes)> = lessons
        .iter()
        .filter(|l| l.start < lunch.window_end && l.end() > lunch.window_start)
        .map(|l| (l.start.max(lunch.window_start), l.end().min(lunch.window_end)))
        .collect();
    busy.sort_unstable();
    let mut cursor = lunch.window_start;
    let mut best: Option<(Minutes, Minutes)> = None;
    let consider = |s: Minutes, e: Minutes, best: &mut Option<(Minutes, Minutes)>| {
        if e > s && best.is_none_or(|(bs, be)| e - s > be - bs) {
            *best = Some((s, e));
        }
    };
    for (s, e) in busy {
        if s > cursor {
            consider(cursor, s, &mut best);
        }
        cursor = cursor.max(e);
    }
    if lunch.window_end > cursor {
        consider(cursor, lunch.window_end, &mut best);
    }
    match best {
        Some((s, e)) if e - s >= lunch.min_duration => LunchState::Ok {
            start: s,
            end: e,
            between_lessons: lessons.iter().any(|l| l.end() <= s) && lessons.iter().any(|l| l.start >= e),
        },
        other => LunchState::Violated { longest: other },
    }
}

/// Pause du midi pour chaque classe, chaque jour et chaque semaine.
pub struct Lunch;

impl Constraint for Lunch {
    fn id(&self) -> &'static str {
        "lunch"
    }
    fn label(&self) -> &'static str {
        "Pause déjeuner continue dans la fenêtre configurée"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let lunch = &ctx.project.settings.lunch;
        // V2.3 : calculée pour chaque population élémentaire, sur les cours qu'elle suit
        // réellement (classe entière et groupes). Les populations ayant exactement le même
        // problème sont signalées ensemble.
        type LunchKey = (u8, Option<Week>, Vec<u32>, String);
        let mut found: Vec<(LunchKey, Vec<u32>)> = vec![];
        for &pop in ctx.by_pop.keys() {
            for day in 0u8..7 {
                // Même résultat les deux semaines si aucun cours n'est spécifique : on fusionne.
                let states: Vec<(Week, LunchState, Vec<u32>)> = Week::ALL
                    .iter()
                    .map(|&w| {
                        let ls = ctx.pop_day_lessons(pop, day, w);
                        let ids = ls.iter().map(|l| l.id).collect();
                        (w, lunch_for_day(&ls, lunch), ids)
                    })
                    .collect();
                let violated: Vec<_> = states.iter().filter(|(_, s, _)| matches!(s, LunchState::Violated { .. })).collect();
                let merge = violated.len() == 2 && violated[0].1 == violated[1].1 && violated[0].2 == violated[1].2;
                for (i, (w, state, ids)) in violated.iter().enumerate() {
                    if merge && i == 1 {
                        break;
                    }
                    let LunchState::Violated { longest } = state else { continue };
                    let week = if merge { None } else { Some(*w) };
                    let detail = match longest {
                        Some((s, e)) => format!("la plus longue plage libre est {} ({})", fmt_range(*s, *e), fmt_duration(e - s)),
                        None => "aucune plage n'est libre".to_string(),
                    };
                    let key = (day, week, ids.clone(), detail);
                    match found.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, pops)) => pops.push(pop),
                        None => found.push((key, vec![pop])),
                    }
                }
            }
        }
        for ((day, week, ids, detail), pops) in found {
            let classes: Vec<u32> = pops.iter().filter_map(|p| ctx.pop_class.get(p).copied()).collect();
            out.push(
                Issue::error(
                    codes::PAUSE_DEJEUNER,
                    format!(
                        "{} : le {}{}, la pause déjeuner d'au moins {} entre {} et {} n'est pas respectée : {}.",
                        ctx.pops_label(&pops),
                        day_name(day),
                        match week {
                            None => String::new(),
                            Some(w) => format!(" ({})", w.label()),
                        },
                        fmt_duration(lunch.min_duration),
                        fmt_time(lunch.window_start),
                        fmt_time(lunch.window_end),
                        detail
                    ),
                )
                .classes(classes)
                .lessons(ids.iter().copied())
                .slot(day, lunch.window_start, lunch.window_end, week),
            );
        }
    }
}

/// Volumes par matière sur le cycle : dépassement = erreur ; manque = incomplet.
pub struct Volumes;

impl Constraint for Volumes {
    fn id(&self) -> &'static str {
        "volumes"
    }
    fn label(&self) -> &'static str {
        "Volumes horaires par matière sur le cycle de deux semaines"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for class in &ctx.project.classes {
            let lessons = ctx.by_class.get(&class.id).map(|v| v.as_slice()).unwrap_or(&[]);
            for subject in &ctx.project.subjects {
                let expected = ctx.project.cycle_expected(class, subject);
                let mine: Vec<&&Lesson> = lessons.iter().filter(|l| l.subject_id == subject.id).collect();
                let placed: Minutes = mine.iter().map(|l| l.duration * l.weeks.multiplicity()).sum();
                if placed > expected {
                    let msg = if expected == 0 {
                        format!(
                            "{} : {} n'est pas prévue pour cette classe mais {} sont placées sur le cycle.",
                            class.name,
                            subject.name,
                            fmt_duration(placed)
                        )
                    } else {
                        format!(
                            "{} : {} dépasse le volume attendu sur le cycle ({} placées pour {} attendues, soit {} de trop).",
                            class.name,
                            subject.name,
                            fmt_duration(placed),
                            fmt_duration(expected),
                            fmt_duration(placed - expected)
                        )
                    };
                    out.push(
                        Issue::error(codes::VOLUME_DEPASSE, msg).class(class.id).subject(subject.id).lessons(mine.iter().map(|l| l.id)),
                    );
                } else if placed < expected {
                    out.push(
                        Issue::new(
                            codes::VOLUME_INCOMPLET,
                            Severity::Incomplete,
                            format!(
                                "{} : il reste {} de {} à placer sur le cycle ({} placées sur {}).",
                                class.name,
                                fmt_duration(expected - placed),
                                subject.name,
                                fmt_duration(placed),
                                fmt_duration(expected)
                            ),
                        )
                        .class(class.id)
                        .subject(subject.id),
                    );
                }
            }
        }
        // V2.3 : enseignements des groupes (un cours commun compte une fois pour
        // l'enseignement et pour chacune des populations du groupe).
        for g in &ctx.project.groups {
            let classes = ctx.project.audience_classes(Audience::Group(g.id));
            let mut subjects: Vec<u32> = g.teachings.keys().copied().collect();
            for l in ctx.project.lessons.iter().filter(|l| l.group_id == Some(g.id)) {
                if !subjects.contains(&l.subject_id) {
                    subjects.push(l.subject_id);
                }
            }
            for sid in subjects {
                let Some(subject) = ctx.subjects.get(&sid) else { continue };
                let expected = 2 * ctx.project.teaching_weekly(Audience::Group(g.id), sid);
                let mine: Vec<&Lesson> = ctx.project.lessons.iter().filter(|l| l.group_id == Some(g.id) && l.subject_id == sid).collect();
                let placed: Minutes = mine.iter().map(|l| l.duration * l.weeks.multiplicity()).sum();
                if placed > expected {
                    let msg = if expected == 0 {
                        format!(
                            "{} : {} n'est pas un enseignement de ce groupe mais {} sont placées sur le cycle.",
                            g.name,
                            subject.name,
                            fmt_duration(placed)
                        )
                    } else {
                        format!(
                            "{} : {} dépasse le volume attendu sur le cycle ({} placées pour {} attendues, soit {} de trop).",
                            g.name,
                            subject.name,
                            fmt_duration(placed),
                            fmt_duration(expected),
                            fmt_duration(placed - expected)
                        )
                    };
                    out.push(
                        Issue::error(codes::VOLUME_DEPASSE, msg)
                            .classes(classes.iter().copied())
                            .subject(sid)
                            .lessons(mine.iter().map(|l| l.id)),
                    );
                } else if placed < expected {
                    out.push(
                        Issue::new(
                            codes::VOLUME_INCOMPLET,
                            Severity::Incomplete,
                            format!(
                                "{} : il reste {} de {} à placer sur le cycle ({} placées sur {}).",
                                g.name,
                                fmt_duration(expected - placed),
                                subject.name,
                                fmt_duration(placed),
                                fmt_duration(expected)
                            ),
                        )
                        .classes(classes.iter().copied())
                        .subject(sid),
                    );
                }
            }
        }
    }
}
