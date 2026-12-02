//! Salles (V2.2) : salles possibles pour un cours et affectation automatique des salles
//! à des cours **déjà placés**.
//!
//! L'affectation automatique ne déplace aucun cours : elle choisit, pour chaque cours sans
//! salle, une salle compatible (types, salles autorisées), active, disponible, assez
//! grande et libre. C'est une heuristique gloutonne (cours les plus contraints d'abord) :
//! un cours laissé sans salle n'est **pas** une preuve d'impossibilité.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::ops::LessonDraft;
use crate::time::{fmt_range, fmt_time, Minutes};

/// Salle envisageable pour un cours, avec les raisons d'un refus.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomOption {
    pub room_id: u32,
    pub ok: bool,
    pub reasons: Vec<String>,
}

fn overlaps(a: &Lesson, day: u8, start: u32, end: u32, weeks: WeekPattern) -> bool {
    a.day == day && a.weeks.intersects(weeks) && crate::time::overlaps(a.start, a.end(), start, end)
}

/// Raisons pour lesquelles `room` ne convient pas au cours décrit (vide = convient).
pub fn room_reasons(p: &Project, room: &Room, d: &LessonDraft, lesson_id: Option<u32>) -> Vec<String> {
    let mut out = vec![];
    if !room.active {
        out.push("salle désactivée".into());
    }
    if let Some(s) = p.subject(d.subject_id) {
        if !s.room_kinds.is_empty() && !s.room_kinds.contains(&room.kind) {
            out.push(format!("type « {} » non prévu pour {}", room.kind.label(), s.name));
        }
    }
    let audience = match d.group_id {
        Some(g) => Audience::Group(g),
        None => Audience::Class(d.class_id),
    };
    let allowed: Option<Vec<u32>> = match audience {
        Audience::Class(c) => p.class(c).and_then(|c| c.allowed_rooms.get(&d.subject_id)).cloned(),
        Audience::Group(g) => p.group(g).and_then(|g| g.teachings.get(&d.subject_id)).map(|t| t.allowed_rooms.clone()),
    };
    if let Some(allowed) = allowed.filter(|v| !v.is_empty()) {
        if !allowed.contains(&room.id) {
            out.push("non autorisée pour cet enseignement".into());
        }
    }
    if let (Some(cap), Some(n)) = (room.capacity, p.audience_headcount(audience)) {
        if n > cap {
            out.push(format!("{cap} places pour {n} élèves"));
        }
    }
    let step = p.settings.grid_step.max(1);
    'w: for w in Week::ALL {
        if !d.weeks.includes(w) {
            continue;
        }
        let mut t = d.start;
        while t < d.start + d.duration {
            if !room.is_available(w, d.day, t) {
                out.push(format!("indisponible à {} ({})", fmt_time(t), w.label()));
                break 'w;
            }
            t += step;
        }
    }
    if let Some(o) = p
        .lessons
        .iter()
        .find(|o| Some(o.id) != lesson_id && o.room_id == Some(room.id) && overlaps(o, d.day, d.start, d.start + d.duration, d.weeks))
    {
        out.push(format!(
            "occupée par {} {} ({})",
            p.audience_name(o.audience()),
            p.subject(o.subject_id).map(|s| s.short_name.as_str()).unwrap_or("?"),
            fmt_range(o.start, o.end())
        ));
    }
    out
}

/// Toutes les salles (actives d'abord), avec leur compatibilité pour le cours décrit.
pub fn room_options(p: &Project, d: &LessonDraft, lesson_id: Option<u32>) -> Vec<RoomOption> {
    let mut v: Vec<RoomOption> = p
        .rooms
        .iter()
        .map(|r| {
            let reasons = room_reasons(p, r, d, lesson_id);
            RoomOption { room_id: r.id, ok: reasons.is_empty(), reasons }
        })
        .collect();
    v.sort_by_key(|o| !o.ok);
    v
}

/// Bilan d'une affectation automatique.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RoomAssignOutcome {
    pub assigned: usize,
    /// Cours restés sans salle (aucune salle compatible et libre à leur position).
    pub unassigned: Vec<u32>,
}

fn draft_of(l: &Lesson) -> LessonDraft {
    LessonDraft {
        class_id: l.class_id,
        subject_id: l.subject_id,
        day: l.day,
        start: l.start,
        duration: l.duration,
        weeks: l.weeks,
        locked: l.locked,
        room_id: None,
        room_fixed: false,
        group_id: l.group_id,
    }
}

/// Affecte une salle aux cours `targets` qui n'en ont pas, sans déplacer de cours.
/// Préférences : salle déjà utilisée par la classe pour cette matière, puis par la
/// classe, puis la plus petite capacité suffisante.
pub fn assign_rooms(p: &mut Project, targets: &[u32]) -> RoomAssignOutcome {
    let mut todo: Vec<(usize, u32)> = targets
        .iter()
        .filter(|&&id| p.lesson(id).is_some_and(|l| l.room_id.is_none()))
        .map(|&id| {
            let l = p.lesson(id).expect("cours");
            (p.compatible_rooms_for(l.audience(), l.subject_id).len(), id)
        })
        .collect();
    // Les plus contraints d'abord, puis les plus longs.
    todo.sort_by_key(|&(n, id)| (n, std::cmp::Reverse(p.lesson(id).map(|l| l.duration).unwrap_or(0)), id));
    let mut out = RoomAssignOutcome::default();
    let mut usage: HashMap<(u32, u32), usize> = HashMap::new();
    for l in &p.lessons {
        if let Some(r) = l.room_id {
            *usage.entry((l.class_id, r)).or_default() += 1;
        }
    }
    for (_, id) in todo {
        let l = p.lesson(id).expect("cours").clone();
        let d = draft_of(&l);
        let same_subject: Vec<u32> =
            p.lessons.iter().filter(|o| o.audience() == l.audience() && o.subject_id == l.subject_id).filter_map(|o| o.room_id).collect();
        let mut cands: Vec<&Room> = p
            .compatible_rooms_for(l.audience(), l.subject_id)
            .into_iter()
            .filter(|r| room_reasons(p, r, &d, Some(id)).is_empty())
            .collect();
        cands.sort_by_key(|r| {
            (
                !same_subject.contains(&r.id),
                std::cmp::Reverse(usage.get(&(l.class_id, r.id)).copied().unwrap_or(0)),
                r.capacity.unwrap_or(u32::MAX),
                r.id,
            )
        });
        match cands.first().map(|r| r.id) {
            Some(rid) => {
                let x = p.lessons.iter_mut().find(|x| x.id == id).expect("cours");
                x.room_id = Some(rid);
                *usage.entry((l.class_id, rid)).or_default() += 1;
                out.assigned += 1;
            }
            None => out.unassigned.push(id),
        }
    }
    out
}

/// Salle envisageable comme salle autorisée d'un enseignement (V2.3.1), indépendamment
/// de tout horaire : `reasons` = incompatibilités (le cours ne pourrait jamais y avoir
/// lieu), `notes` = informations (disponibilités partielles, capacité ou effectif
/// inconnus). Mêmes règles que la validation (`RoomAssignment`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeachingRoomOption {
    pub room_id: u32,
    pub ok: bool,
    pub reasons: Vec<String>,
    pub notes: Vec<String>,
}

pub fn teaching_room_options(p: &Project, audience: Audience, subject_id: u32) -> Vec<TeachingRoomOption> {
    let step = p.settings.grid_step.max(1);
    let headcount = p.audience_headcount(audience);
    let subject = p.subject(subject_id);
    let open: Minutes = Week::ALL
        .iter()
        .map(|_| {
            p.settings
                .enabled_days()
                .map(|d| (d.start..d.end).step_by(step as usize).filter(|&t| d.slot_open(t, step)).count() as Minutes * step)
                .sum::<Minutes>()
        })
        .sum();
    p.rooms
        .iter()
        .map(|r| {
            let mut reasons = vec![];
            let mut notes = vec![];
            if !r.active {
                reasons.push("salle désactivée".to_string());
            }
            if let Some(s) = subject {
                if !s.room_kinds.is_empty() && !s.room_kinds.contains(&r.kind) {
                    let kinds: Vec<&str> = s.room_kinds.iter().map(|k| k.label()).collect();
                    reasons.push(format!("type « {} » alors que {} exige : {}", r.kind.label(), s.name, kinds.join(" ou ")));
                }
            }
            match (r.capacity, headcount) {
                (Some(cap), Some(n)) if n > cap => reasons.push(format!("{cap} places pour {n} élèves")),
                (None, Some(_)) => notes.push("capacité inconnue (non bloquante)".to_string()),
                (Some(_), None) => notes.push("effectif inconnu (capacité non vérifiée)".to_string()),
                _ => {}
            }
            let available: Minutes = Week::ALL
                .iter()
                .map(|&w| {
                    p.settings
                        .enabled_days()
                        .map(|d| {
                            (d.start..d.end).step_by(step as usize).filter(|&t| d.slot_open(t, step) && r.is_available(w, d.day, t)).count()
                                as Minutes
                                * step
                        })
                        .sum::<Minutes>()
                })
                .sum();
            if available == 0 {
                reasons.push("jamais disponible sur les créneaux ouverts".to_string());
            } else if available < open {
                notes.push(format!(
                    "disponible {} sur {} ouvertes (cycle)",
                    crate::time::fmt_duration(available),
                    crate::time::fmt_duration(open)
                ));
            }
            TeachingRoomOption { room_id: r.id, ok: reasons.is_empty(), reasons, notes }
        })
        .collect()
}
