//! Contraintes liées aux salles (V2.2). Toute salle affectée à un cours est contrôlée,
//! quel que soit le mode ; en mode « avec salles », un cours sans salle rend le planning
//! incomplet (`SALLE_MANQUANTE`).

use std::collections::BTreeMap;

use super::{Constraint, ConstraintKind, Context};
use crate::issues::{codes, Issue, Severity};
use crate::model::{Lesson, Week, WeekPattern};
use crate::time::{day_name, fmt_range, fmt_time};

fn imposed(l: &Lesson) -> &'static str {
    if l.room_fixed {
        " (salle imposée)"
    } else {
        ""
    }
}

/// Salle existante, active, compatible (types, salles autorisées), assez grande et
/// disponible.
pub struct RoomAssignment;

impl Constraint for RoomAssignment {
    fn id(&self) -> &'static str {
        "room_assignment"
    }
    fn label(&self) -> &'static str {
        "Salle compatible, active, disponible et de capacité suffisante"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let p = ctx.project;
        let step = ctx.step();
        for l in &p.lessons {
            let what = format!(
                "{} — {} le {} {}",
                ctx.audience_name(l),
                ctx.subject_name(l.subject_id),
                day_name(l.day),
                fmt_range(l.start, l.end())
            );
            let Some(rid) = l.room_id else {
                if p.settings.rooms.enabled {
                    out.push(
                        Issue::new(codes::SALLE_MANQUANTE, Severity::Incomplete, format!("{what} : aucune salle affectée."))
                            .classes(ctx.lesson_classes(l))
                            .lessons([l.id])
                            .slot(l.day, l.start, l.end(), None),
                    );
                }
                continue;
            };
            let classes = ctx.lesson_classes(l);
            let base = |code: &str, msg: String| {
                Issue::error(code, msg).classes(classes.iter().copied()).lessons([l.id]).room(rid).subject(l.subject_id).slot(
                    l.day,
                    l.start,
                    l.end(),
                    None,
                )
            };
            let Some(room) = p.room(rid) else {
                out.push(base(codes::SALLE_INCONNUE, format!("{what} : la salle affectée n'existe pas.")));
                continue;
            };
            if !room.active {
                out.push(base(codes::SALLE_INACTIVE, format!("{what} : la salle {} est désactivée{}.", room.name, imposed(l))));
            }
            if let Some(s) = p.subject(l.subject_id) {
                if !s.room_kinds.is_empty() && !s.room_kinds.contains(&room.kind) {
                    let kinds: Vec<&str> = s.room_kinds.iter().map(|k| k.label()).collect();
                    out.push(base(
                        codes::SALLE_TYPE_INCOMPATIBLE,
                        format!(
                            "{what} : la salle {} est de type « {} » alors que {} exige une salle de type {}{}.",
                            room.name,
                            room.kind.label(),
                            s.name,
                            kinds.join(" ou "),
                            imposed(l)
                        ),
                    ));
                }
            }
            let allowed: Option<Vec<u32>> = match l.group_id {
                None => p.class(l.class_id).and_then(|c| c.allowed_rooms.get(&l.subject_id)).cloned(),
                Some(g) => p.group(g).and_then(|g| g.teachings.get(&l.subject_id)).map(|t| t.allowed_rooms.clone()),
            };
            if let Some(allowed) = allowed.filter(|v| !v.is_empty()) {
                if !allowed.contains(&rid) {
                    let names: Vec<String> = allowed.iter().filter_map(|&r| p.room(r)).map(|r| r.name.clone()).collect();
                    out.push(base(
                        codes::SALLE_NON_AUTORISEE,
                        format!(
                            "{what} : la salle {} n'est pas autorisée pour cet enseignement (autorisées : {}){}.",
                            room.name,
                            names.join(", "),
                            imposed(l)
                        ),
                    ));
                }
            }
            // Effectif du public réel (chaque population comptée une seule fois).
            if let (Some(cap), Some(n)) = (room.capacity, p.audience_headcount(l.audience())) {
                if n > cap {
                    out.push(base(
                        codes::SALLE_CAPACITE,
                        format!("{what} : {} élèves pour une salle {} de {} places{}.", n, room.name, cap, imposed(l)),
                    ));
                }
            }
            for w in Week::ALL {
                if !l.weeks.includes(w) {
                    continue;
                }
                let mut t = l.start;
                while t < l.end() {
                    if !room.is_available(w, l.day, t) {
                        let week = if l.weeks == WeekPattern::Both { None } else { Some(w) };
                        out.push(
                            base(
                                codes::SALLE_INDISPONIBLE,
                                format!(
                                    "{what} : la salle {} est indisponible à {} ({}){}.",
                                    room.name,
                                    fmt_time(t),
                                    w.label(),
                                    imposed(l)
                                ),
                            )
                            .slot(l.day, t, t + step, week),
                        );
                        break;
                    }
                    t += step;
                }
            }
        }
    }
}

/// Une salle ne reçoit pas deux cours simultanés sur une semaine commune.
pub struct RoomOverlap;

impl Constraint for RoomOverlap {
    fn id(&self) -> &'static str {
        "room_overlap"
    }
    fn label(&self) -> &'static str {
        "Une salle ne reçoit pas deux cours simultanément"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let mut by_room: BTreeMap<u32, Vec<&Lesson>> = BTreeMap::new();
        for l in &ctx.project.lessons {
            if let Some(r) = l.room_id {
                by_room.entry(r).or_default().push(l);
            }
        }
        for (rid, mut ls) in by_room {
            ls.sort_by_key(|l| (l.day, l.start, l.id));
            let name = ctx.project.room(rid).map(|r| r.name.clone()).unwrap_or_else(|| format!("#{rid}"));
            for (i, a) in ls.iter().enumerate() {
                for b in ls[i + 1..].iter() {
                    if b.day != a.day {
                        break;
                    }
                    // Population commune : déjà signalé par le chevauchement des élèves.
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
                            codes::SALLE_CHEVAUCHEMENT,
                            format!(
                                "La salle {} reçoit deux cours en même temps le {} de {}{} : {} {} et {} {}.",
                                name,
                                day_name(a.day),
                                fmt_range(start, end),
                                match week {
                                    None => String::new(),
                                    Some(w) => format!(" ({})", w.label()),
                                },
                                ctx.audience_name(a),
                                ctx.subject_name(a.subject_id),
                                ctx.audience_name(b),
                                ctx.subject_name(b.subject_id)
                            ),
                        )
                        .room(rid)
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
