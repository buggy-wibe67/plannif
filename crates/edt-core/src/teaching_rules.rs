//! Règles particulières des enseignements : semaines, organisation des séances (durées,
//! bloc continu), créneaux autorisés, horaire fixé. Une règle ne concerne qu'un
//! enseignement (classe ou groupe, matière) et s'ajoute aux autres contraintes ; elle
//! n'autorise jamais à ignorer une fermeture, une indisponibilité ou la pause déjeuner.
//!
//! Sémantique : si une organisation des séances est donnée (`sessions`), chaque semaine
//! où le cours a lieu (toutes, paires ou impaires) comporte exactement ces séances ; une
//! séance de 120 minutes est un **bloc continu**, jamais deux séances d'1h. Le volume du
//! cycle doit être exactement Σ séances × nombre de semaines : rien n'est arrondi.

use crate::constraints::{lunch_for_day, LunchState};
use crate::model::*;
use crate::time::{day_name, fmt_duration, fmt_range, fmt_time, Minutes};

fn label(p: &Project, t: TeachingRef) -> String {
    format!("{} — {}", p.subject(t.subject_id).map(|s| s.name.clone()).unwrap_or_else(|| "?".into()), p.audience_name(t.audience))
}

/// La séance tient-elle sur des créneaux ouverts de l'établissement ?
fn open_problem(p: &Project, day: u8, start: Minutes, duration: Minutes) -> Option<String> {
    let step = p.settings.grid_step.max(1);
    let Some(d) = p.settings.day(day).filter(|d| d.enabled) else {
        return Some(format!("le {} n'est pas un jour travaillé", day_name(day)));
    };
    if start < d.start || start + duration > d.end {
        return Some(format!(
            "{} dépasse les horaires du {} ({})",
            fmt_range(start, start + duration),
            day_name(day),
            fmt_range(d.start, d.end)
        ));
    }
    if start % step != 0 || duration % step != 0 {
        return Some(format!("{} n'est pas aligné sur la grille de {}", fmt_range(start, start + duration), fmt_duration(step)));
    }
    let closed = (start..start + duration).step_by(step as usize).find(|t| !d.slot_open(*t, step));
    closed.map(|t| format!("le créneau de {} le {} est fermé", fmt_time(t), day_name(day)))
}

/// Fin de séance autorisée par la matière (heures de fin imposées) ?
fn end_ok(p: &Project, subject_id: u32, duration: Minutes, end: Minutes) -> bool {
    p.subject(subject_id).and_then(|s| s.rule(duration)).is_none_or(|r| r.allows_end(end))
}

/// Durées possibles pour cet enseignement : celles de la règle, sinon celles de la matière.
pub fn durations(p: &Project, t: TeachingRef) -> Vec<Minutes> {
    match p.teaching_rule(t).filter(|r| !r.sessions.is_empty()) {
        Some(r) => {
            let mut v = r.sessions.clone();
            v.sort_unstable();
            v.dedup();
            v
        }
        None => p.subject(t.subject_id).map(|s| s.enabled_rules().map(|r| r.minutes).collect()).unwrap_or_default(),
    }
}

/// Positions possibles (jour, début) d'une séance de `duration` pour cet enseignement :
/// créneaux ouverts, fin autorisée, créneaux autorisés et horaire fixé de la règle.
pub fn positions(p: &Project, t: TeachingRef, duration: Minutes) -> Vec<(u8, Minutes)> {
    let step = p.settings.grid_step.max(1);
    let rule = p.teaching_rule(t);
    let mut out = vec![];
    for d in p.settings.enabled_days() {
        let mut s = d.start;
        while s + duration <= d.end {
            if open_problem(p, d.day, s, duration).is_none()
                && end_ok(p, t.subject_id, duration, s + duration)
                && rule.is_none_or(|r| r.position_ok(d.day, s, duration))
            {
                out.push((d.day, s));
            }
            s += step;
        }
    }
    out
}

/// Incohérences d'une règle (explications précises) : volume et décomposition, horaire
/// fixé, créneaux autorisés, pause déjeuner, disponibilités du professeur. Rien n'est
/// assoupli automatiquement.
pub fn rule_problems(p: &Project, r: &TeachingRule) -> Vec<String> {
    let mut out = vec![];
    let t = r.teaching;
    let who = label(p, t);
    let step = p.settings.grid_step.max(1);
    let weekly = p.teaching_weekly(t.audience, t.subject_id);
    let cycle = 2 * weekly;
    if weekly == 0 {
        out.push(format!("{who} : aucun volume horaire n'est prévu pour cet enseignement"));
        return out;
    }
    let pattern = r.pattern();
    let mult = pattern.map(|w| w.multiplicity()).unwrap_or(2);
    if let Some(d) = r.sessions.iter().find(|&&d| d == 0 || d % step != 0) {
        out.push(format!("{who} : une séance de {} n'est pas un multiple de {}", fmt_duration(*d), fmt_duration(step)));
    }
    if !r.sessions.is_empty() {
        let per_week: Minutes = r.sessions.iter().sum();
        if per_week * mult != cycle {
            out.push(format!(
                "{who} : {} de séances {} donnent {} sur le cycle, mais le volume prévu est de {} par semaine en moyenne ({} sur le cycle) ; ajustez le volume ou la décomposition (rien n'est arrondi)",
                fmt_duration(per_week),
                pattern.unwrap_or(WeekPattern::Both).label(),
                fmt_duration(per_week * mult),
                fmt_duration(weekly),
                fmt_duration(cycle)
            ));
        }
    } else if mult == 1 && cycle % step != 0 {
        out.push(format!("{who} : le volume du cycle ({}) n'est pas un multiple de {}", fmt_duration(cycle), fmt_duration(step)));
    }
    if r.fixed.is_some() && r.sessions.len() != 1 {
        out.push(format!("{who} : un horaire fixé s'applique à une seule séance ; indiquez sa durée (organisation « un seul bloc »)"));
    }
    for a in &r.allowed {
        if a.end <= a.start || a.start % step != 0 || a.end % step != 0 {
            out.push(format!("{who} : la plage {} du {} est invalide", fmt_range(a.start, a.end), day_name(a.day)));
        }
    }
    let teacher = p.teaching_teacher(t.audience, t.subject_id).and_then(|x| p.teacher(x));
    let weeks: Vec<Week> = pattern.unwrap_or(WeekPattern::Both).weeks().to_vec();
    // Pause déjeuner : la séance seule ne doit pas l'empêcher.
    let lunch_breaks = |day: u8, start: Minutes, dur: Minutes| -> bool {
        let fake = Lesson {
            id: 0,
            class_id: 0,
            group_id: None,
            align_id: None,
            subject_id: t.subject_id,
            day,
            start,
            duration: dur,
            weeks: WeekPattern::Both,
            locked: false,
            room_id: None,
            room_fixed: false,
        };
        matches!(lunch_for_day(&[&fake], &p.settings.lunch), LunchState::Violated { .. })
    };
    let teacher_free = |day: u8, start: Minutes, dur: Minutes| -> Option<String> {
        let tch = teacher?;
        for &w in &weeks {
            if let Some(x) = (start..start + dur).step_by(step as usize).find(|x| !tch.is_available(w, day, *x)) {
                return Some(format!("{} est indisponible le {} à {} ({})", tch.name, day_name(day), fmt_time(x), w.label()));
            }
        }
        None
    };
    if let (Some(f), [d]) = (r.fixed, r.sessions.as_slice()) {
        let d = *d;
        let at = format!("{} {}", day_name(f.day), fmt_range(f.start, f.start + d));
        if let Some(e) = open_problem(p, f.day, f.start, d) {
            out.push(format!("{who} : horaire fixé ({at}) impossible : {e}"));
        } else if !end_ok(p, t.subject_id, d, f.start + d) {
            out.push(format!(
                "{who} : horaire fixé ({at}) : la matière impose une autre heure de fin pour une séance de {}",
                fmt_duration(d)
            ));
        }
        if !r.allowed.is_empty() && !r.allowed.iter().any(|a| a.day == f.day && f.start >= a.start && f.start + d <= a.end) {
            out.push(format!("{who} : l'horaire fixé ({at}) n'est dans aucun des créneaux autorisés"));
        }
        if lunch_breaks(f.day, f.start, d) {
            let l = &p.settings.lunch;
            out.push(format!(
                "{who} : horaire fixé ({at}) incompatible avec la pause déjeuner d'au moins {} entre {} et {}",
                fmt_duration(l.min_duration),
                fmt_time(l.window_start),
                fmt_time(l.window_end)
            ));
        }
        if let Some(e) = teacher_free(f.day, f.start, d) {
            out.push(format!("{who} : horaire fixé ({at}) : {e}"));
        }
        // Salles : en mode avec salles, au moins une salle possible disponible.
        if p.settings.rooms.enabled {
            let rooms = p.fitting_rooms(t.audience, t.subject_id);
            let free = rooms
                .iter()
                .any(|room| weeks.iter().all(|&w| (f.start..f.start + d).step_by(step as usize).all(|x| room.is_available(w, f.day, x))));
            if !rooms.is_empty() && !free {
                out.push(format!("{who} : horaire fixé ({at}) : aucune salle possible n'est disponible à ce moment"));
            }
        }
    } else {
        // Organisation imposée : chaque durée doit avoir au moins une position possible ;
        // organisation libre : au moins une durée autorisée doit en avoir une.
        let mut failures = vec![];
        let ds = durations(p, t);
        for &d in &ds {
            let ps = positions(p, t, d);
            let usable = ps.iter().filter(|(day, s)| !lunch_breaks(*day, *s, d) && teacher_free(*day, *s, d).is_none()).count();
            if usable == 0 {
                let reason = if ps.is_empty() {
                    if r.allowed.is_empty() {
                        "aucun créneau ouvert ne convient".to_string()
                    } else {
                        format!(
                            "aucune des plages autorisées ({}) ne peut contenir une séance continue de cette durée sur des créneaux ouverts",
                            r.allowed.iter().map(|a| format!("{} {}", day_name(a.day), fmt_range(a.start, a.end))).collect::<Vec<_>>().join(", ")
                        )
                    }
                } else {
                    "chaque position possible empêche la pause déjeuner ou tombe sur une indisponibilité du professeur".to_string()
                };
                failures.push(format!("{who} : aucune place pour une séance de {} : {reason}", fmt_duration(d)));
            }
        }
        let blocking = if r.sessions.is_empty() { !ds.is_empty() && failures.len() == ds.len() } else { !failures.is_empty() };
        if blocking && (!r.sessions.is_empty() || !r.allowed.is_empty()) {
            out.extend(failures);
        }
    }
    out
}

/// Écart d'un cours à la règle de son enseignement (`None` = conforme).
pub fn lesson_problem(p: &Project, l: &Lesson) -> Option<String> {
    let r = p.teaching_rule(l.teaching())?;
    let at = format!("{} {}", day_name(l.day), fmt_range(l.start, l.end()));
    if let Some(w) = r.pattern() {
        if l.weeks != w {
            return Some(format!("le cours du {at} a lieu {} alors que cet enseignement est prévu {}", l.weeks.label(), w.label()));
        }
    }
    if !r.sessions.is_empty() && !r.sessions.contains(&l.duration) {
        return Some(format!(
            "une séance de {} ({at}) ne correspond pas à l'organisation prévue ({})",
            fmt_duration(l.duration),
            r.sessions.iter().map(|&d| fmt_duration(d)).collect::<Vec<_>>().join(" + ")
        ));
    }
    if let Some(f) = r.fixed {
        if f.day != l.day || f.start != l.start {
            return Some(format!(
                "le cours est placé le {at} alors que son horaire est fixé le {} à {}",
                day_name(f.day),
                fmt_time(f.start)
            ));
        }
    }
    if !r.position_ok(l.day, l.start, l.duration) {
        return Some(format!(
            "le cours du {at} est hors des créneaux autorisés ({})",
            r.allowed.iter().map(|a| format!("{} {}", day_name(a.day), fmt_range(a.start, a.end))).collect::<Vec<_>>().join(", ")
        ));
    }
    None
}

/// Durée acceptée pour un cours de cet enseignement grâce à sa règle (durée propre,
/// indépendante des durées de la matière).
pub fn duration_from_rule(p: &Project, l: &Lesson) -> bool {
    p.teaching_rule(l.teaching()).is_some_and(|r| r.sessions.contains(&l.duration))
}

/// Nombre de séances de chaque durée attendues sur le cycle pour une règle à
/// organisation imposée (une séance « toutes les semaines » compte une fois).
pub fn expected_sessions(r: &TeachingRule) -> Vec<(Minutes, usize)> {
    let mut v: Vec<(Minutes, usize)> = vec![];
    for &d in &r.sessions {
        match v.iter_mut().find(|x| x.0 == d) {
            Some(x) => x.1 += 1,
            None => v.push((d, 1)),
        }
    }
    v
}

// ---------------------------------------------------------------- opérations

use serde::{Deserialize, Serialize};

use crate::issues::codes;
use crate::ops::{OpResult, Refusal};

/// Matière d'un enseignement particulier : existante (catalogue) ou à créer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SubjectChoice {
    Existing { id: u32 },
    New { name: String, short_name: String },
}

/// Professeur d'un enseignement particulier.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TeacherChoice {
    /// À affecter plus tard (ou par un recalcul de la répartition, sur demande).
    #[default]
    Later,
    Existing {
        id: u32,
    },
    /// Nouveau professeur de la matière (« Latin 1 »), avec sa salle personnelle.
    New,
}

/// Contraintes particulières saisies (toutes facultatives).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleDraft {
    #[serde(default)]
    pub weeks: Option<WeekPattern>,
    #[serde(default)]
    pub sessions: Vec<Minutes>,
    #[serde(default)]
    pub allowed: Vec<TimeRange>,
    #[serde(default)]
    pub fixed: Option<SlotPos>,
}

impl RuleDraft {
    fn rule(&self, t: TeachingRef) -> TeachingRule {
        let mut allowed = self.allowed.clone();
        allowed.sort_unstable();
        allowed.dedup();
        TeachingRule { teaching: t, weeks: self.weeks, sessions: self.sessions.clone(), allowed, fixed: self.fixed }
    }
}

/// Ajout d'une matière ou d'une option à une ou plusieurs classes précises.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialTeachingRequest {
    pub subject: SubjectChoice,
    /// Classes concernées : un enseignement **distinct** par classe (aucun regroupement
    /// supposé).
    #[serde(default)]
    pub class_ids: Vec<u32>,
    /// Public : un groupe existant (option suivie par une partie des élèves) au lieu des
    /// classes entières.
    #[serde(default)]
    pub group_id: Option<u32>,
    /// Volume hebdomadaire moyen.
    pub weekly: Minutes,
    #[serde(default)]
    pub teacher: TeacherChoice,
    #[serde(default)]
    pub rule: RuleDraft,
    /// Salle (facultative) : seule salle autorisée pour ces enseignements.
    #[serde(default)]
    pub room_id: Option<u32>,
}

const COLORS: [&str; 8] = ["#9575cd", "#4fc3f7", "#ff8a65", "#a5d6a7", "#f48fb1", "#ffd54f", "#80cbc4", "#bcaaa4"];

fn create_subject(p: &mut Project, name: &str, short: &str) -> OpResult<u32> {
    let name = name.trim();
    let short = short.trim();
    if name.is_empty() || short.is_empty() || short.chars().count() > 8 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Indiquez le nom de la matière et un libellé court de 1 à 8 caractères."));
    }
    if let Some(s) = p.subjects.iter().find(|s| s.name.eq_ignore_ascii_case(name)) {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!("La matière « {} » existe déjà : choisissez-la dans la liste (pas de doublon).", s.name),
        ));
    }
    if p.subjects.iter().any(|s| s.short_name.eq_ignore_ascii_case(short)) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Le libellé court « {short} » est déjà utilisé.")));
    }
    let id = p.alloc_id();
    let color = COLORS[p.subjects.len() % COLORS.len()].to_string();
    p.subjects.push(Subject {
        id,
        name: name.into(),
        short_name: short.into(),
        color,
        volumes: Default::default(),
        durations: crate::defaults::default_durations(false),
        room_kinds: vec![],
    });
    Ok(id)
}

/// Crée les enseignements demandés (une opération). Rien n'est ajouté aux autres classes
/// du niveau ; aucune affectation existante n'est réorganisée ; un professeur n'est créé
/// que si on le demande. Refusé, avec l'explication, si les contraintes particulières
/// sont incohérentes.
pub fn add_special_teaching(p: &mut Project, req: &SpecialTeachingRequest) -> OpResult<Vec<TeachingRef>> {
    let step = p.settings.grid_step.max(1);
    if req.weekly == 0 || (2 * req.weekly) % step != 0 {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!("Le volume doit être positif et son double (cycle) un multiple de {}.", fmt_duration(step)),
        ));
    }
    if req.group_id.is_none() && req.class_ids.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Choisissez au moins une classe (ou un groupe)."));
    }
    if let Some(r) = req.room_id {
        if p.room(r).is_none() {
            return Err(Refusal::new(codes::INTROUVABLE, "Salle introuvable."));
        }
    }
    let mut q = p.clone();
    let subject_id = match &req.subject {
        SubjectChoice::Existing { id } => {
            q.subject(*id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Matière introuvable."))?;
            *id
        }
        SubjectChoice::New { name, short_name } => create_subject(&mut q, name, short_name)?,
    };
    let teacher = match &req.teacher {
        TeacherChoice::Later => None,
        TeacherChoice::Existing { id } => {
            let t = q.teacher(*id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Professeur introuvable."))?;
            if !t.teaches(subject_id) {
                // Professeur choisi : la matière est ajoutée à ses matières (choix explicite).
                let id = *id;
                q.teachers.iter_mut().find(|x| x.id == id).expect("vérifié").subject_ids.push(subject_id);
            }
            Some(*id)
        }
        TeacherChoice::New => Some(crate::staffing::add_subject_teacher(&mut q, subject_id)?),
    };
    let subject_name = q.subject(subject_id).map(|s| s.name.clone()).unwrap_or_default();
    let mut created = vec![];
    if let Some(g) = req.group_id {
        let group = q.group(g).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Groupe introuvable."))?;
        if group.teachings.get(&subject_id).is_some_and(|t| t.weekly > 0) {
            return Err(Refusal::new(
                codes::SAISIE_INVALIDE,
                format!("{} a déjà un enseignement de {} : modifiez-le.", group.name, subject_name),
            ));
        }
        crate::group_ops::set_group_teaching(
            &mut q,
            g,
            subject_id,
            Some(GroupTeaching { weekly: req.weekly, teacher_id: teacher, allowed_rooms: req.room_id.into_iter().collect() }),
            false,
        )?;
        created.push(TeachingRef { audience: Audience::Group(g), subject_id });
    } else {
        for &cid in &req.class_ids {
            let class = q.class(cid).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
            if q.teaching_weekly(Audience::Class(cid), subject_id) > 0 {
                return Err(Refusal::new(
                    codes::SAISIE_INVALIDE,
                    format!("{} a déjà un enseignement de {} : modifiez-le plutôt que d'en ajouter un.", class.name, subject_name),
                ));
            }
            let c = q.classes.iter_mut().find(|c| c.id == cid).expect("vérifié");
            c.overrides.insert(subject_id, req.weekly);
            if let Some(t) = teacher {
                c.assignments.insert(subject_id, t);
            }
            if let Some(r) = req.room_id {
                c.allowed_rooms.insert(subject_id, vec![r]);
            }
            created.push(TeachingRef { audience: Audience::Class(cid), subject_id });
        }
    }
    for &t in &created {
        let rule = req.rule.rule(t);
        if !rule.is_empty() {
            q.teaching_rules.retain(|r| r.teaching != t);
            q.teaching_rules.push(rule);
        }
    }
    let problems: Vec<String> = created.iter().filter_map(|&t| q.teaching_rule(t)).flat_map(|r| rule_problems(&q, r)).collect();
    if !problems.is_empty() {
        return Err(Refusal::new(codes::ENSEIGNEMENT_INCOHERENT, format!("Contraintes incompatibles : {}.", problems.join(" ; "))));
    }
    *p = q;
    Ok(created)
}

/// Modifie un enseignement (sans toucher aux autres) : volume, professeur, contraintes
/// particulières, salle. Les cours déjà placés qui ne respectent plus la règle sont
/// signalés par la validation (`ENSEIGNEMENT_REGLE`) et replacés par la génération.
pub fn update_teaching(
    p: &mut Project,
    t: TeachingRef,
    weekly: Minutes,
    teacher: Option<u32>,
    rule: &RuleDraft,
    room_id: Option<u32>,
) -> OpResult<()> {
    let step = p.settings.grid_step.max(1);
    if weekly == 0 || (2 * weekly) % step != 0 {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!("Le volume doit être positif et son double (cycle) un multiple de {}.", fmt_duration(step)),
        ));
    }
    if let Some(x) = teacher {
        if p.teacher(x).is_none() {
            return Err(Refusal::new(codes::INTROUVABLE, "Professeur introuvable."));
        }
    }
    let mut q = p.clone();
    match t.audience {
        Audience::Class(cid) => {
            let c = q.classes.iter_mut().find(|c| c.id == cid).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
            c.overrides.insert(t.subject_id, weekly);
            match teacher {
                Some(x) => c.assignments.insert(t.subject_id, x),
                None => c.assignments.remove(&t.subject_id),
            };
            match room_id {
                Some(r) => c.allowed_rooms.insert(t.subject_id, vec![r]),
                None => c.allowed_rooms.remove(&t.subject_id),
            };
        }
        Audience::Group(g) => {
            crate::group_ops::set_group_teaching(
                &mut q,
                g,
                t.subject_id,
                Some(GroupTeaching { weekly, teacher_id: teacher, allowed_rooms: room_id.into_iter().collect() }),
                false,
            )?;
        }
    }
    q.teaching_rules.retain(|r| r.teaching != t);
    let r = rule.rule(t);
    if !r.is_empty() {
        let problems = {
            let mut probe = q.clone();
            probe.teaching_rules.push(r.clone());
            rule_problems(&probe, &r)
        };
        if !problems.is_empty() {
            return Err(Refusal::new(codes::ENSEIGNEMENT_INCOHERENT, format!("Contraintes incompatibles : {}.", problems.join(" ; "))));
        }
        q.teaching_rules.push(r);
    }
    *p = q;
    Ok(())
}

/// Retire un enseignement particulier : ses cours (confirmation s'il y en a), sa règle,
/// son professeur et sa salle. Les autres enseignements ne changent pas.
pub fn remove_teaching(p: &mut Project, t: TeachingRef, confirm: bool) -> OpResult<usize> {
    let lessons: Vec<&Lesson> = p.lessons.iter().filter(|l| l.teaching() == t).collect();
    if lessons.iter().any(|l| l.locked) {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            "Des cours verrouillés de cet enseignement existent : déverrouillez-les d'abord.",
        ));
    }
    let n = lessons.len();
    if n > 0 && !confirm {
        return Err(Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!("Retirer cet enseignement supprime ses {n} cours placés (les autres enseignements ne changent pas). Confirmez."),
        ));
    }
    p.lessons.retain(|l| l.teaching() != t);
    p.teaching_rules.retain(|r| r.teaching != t);
    match t.audience {
        Audience::Class(cid) => {
            let level_volume =
                p.class(cid).and_then(|c| p.subject(t.subject_id).and_then(|s| s.volumes.get(&c.level).copied())).unwrap_or(0);
            if let Some(c) = p.classes.iter_mut().find(|c| c.id == cid) {
                if level_volume > 0 {
                    c.overrides.insert(t.subject_id, 0);
                } else {
                    c.overrides.remove(&t.subject_id);
                }
                c.assignments.remove(&t.subject_id);
                c.allowed_rooms.remove(&t.subject_id);
                c.fixed_assignments.retain(|&s| s != t.subject_id);
            }
        }
        Audience::Group(g) => {
            crate::group_ops::set_group_teaching(p, g, t.subject_id, None, true)?;
        }
    }
    Ok(n)
}

/// Enseignement particulier d'une classe, pour l'affichage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialTeachingInfo {
    pub teaching: TeachingRef,
    pub subject_name: String,
    pub audience_name: String,
    pub weekly: Minutes,
    pub teacher_id: Option<u32>,
    pub teacher_name: Option<String>,
    pub room_id: Option<u32>,
    pub rule: Option<TeachingRule>,
    /// Résumé lisible des contraintes particulières.
    pub summary: String,
    pub placed_cycle: Minutes,
    /// Incohérences de la règle (explications).
    pub problems: Vec<String>,
}

pub fn rule_summary(r: &TeachingRule) -> String {
    let mut parts = vec![];
    if let Some(w) = r.weeks {
        parts.push(w.label().to_string());
    }
    if !r.sessions.is_empty() {
        parts.push(if r.sessions.len() == 1 {
            format!("une séance continue de {}", fmt_duration(r.sessions[0]))
        } else {
            format!("séances de {}", r.sessions.iter().map(|&d| fmt_duration(d)).collect::<Vec<_>>().join(" + "))
        });
    }
    if let (Some(f), Some(&d)) = (r.fixed, r.sessions.first()) {
        parts.push(format!("fixé le {} {}", day_name(f.day), fmt_range(f.start, f.start + d)));
    }
    if !r.allowed.is_empty() {
        parts.push(format!(
            "uniquement {}",
            r.allowed.iter().map(|a| format!("{} {}", day_name(a.day), fmt_range(a.start, a.end))).collect::<Vec<_>>().join(" ou ")
        ));
    }
    parts.join(", ")
}

/// Enseignements particuliers concernant une classe : matières hors du programme du niveau
/// pour cette classe (options), enseignements à règles particulières, et enseignements de
/// groupes de la classe qui ont une règle ou une matière hors niveau.
pub fn special_teachings_of_class(p: &Project, class_id: u32) -> Vec<SpecialTeachingInfo> {
    let Some(class) = p.class(class_id) else { return vec![] };
    let pops = p.class_pops(class_id);
    p.teachings()
        .into_iter()
        .filter(|t| match t.audience {
            Audience::Class(c) => c == class_id,
            Audience::Group(_) => p.audience_pops(t.audience).iter().any(|k| pops.contains(k)),
        })
        .filter(|t| {
            let off_level = p.subject(t.subject_id).is_none_or(|s| !s.volumes.contains_key(&class.level));
            p.teaching_rule(*t).is_some()
                || (off_level && matches!(t.audience, Audience::Class(_)))
                || (off_level && matches!(t.audience, Audience::Group(_)))
        })
        .map(|t| {
            let teacher_id = p.teaching_teacher(t.audience, t.subject_id);
            let room_id = match t.audience {
                Audience::Class(c) => {
                    p.class(c).and_then(|c| c.allowed_rooms.get(&t.subject_id)).and_then(|v| (v.len() == 1).then(|| v[0]))
                }
                Audience::Group(g) => p
                    .group(g)
                    .and_then(|g| g.teachings.get(&t.subject_id))
                    .and_then(|x| (x.allowed_rooms.len() == 1).then(|| x.allowed_rooms[0])),
            };
            let rule = p.teaching_rule(t).cloned();
            SpecialTeachingInfo {
                teaching: t,
                subject_name: p.subject(t.subject_id).map(|s| s.name.clone()).unwrap_or_default(),
                audience_name: p.audience_name(t.audience),
                weekly: p.teaching_weekly(t.audience, t.subject_id),
                teacher_id,
                teacher_name: teacher_id.and_then(|x| p.teacher(x)).map(|x| x.name.clone()),
                room_id,
                summary: rule.as_ref().map(rule_summary).unwrap_or_default(),
                problems: rule.as_ref().map(|r| rule_problems(p, r)).unwrap_or_default(),
                placed_cycle: p.lessons.iter().filter(|l| l.teaching() == t).map(|l| l.duration * l.weeks.multiplicity()).sum(),
                rule,
            }
        })
        .collect()
}
