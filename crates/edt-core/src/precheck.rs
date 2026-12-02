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
    /// Ensembles de salles dont la demande dépasse ou approche la capacité (V2.3.1).
    #[serde(default)]
    pub room_capacity: Vec<RoomCapacity>,
}

/// Demande d'un ensemble de salles comparée à ses créneaux libres sur le cycle (V2.3.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomCapacity {
    pub room_ids: Vec<u32>,
    pub room_names: Vec<String>,
    /// Heures restant à placer sur le cycle par les enseignements qui ne peuvent utiliser
    /// que ces salles.
    pub needed_minutes: Minutes,
    /// Créneaux ouverts, disponibles et libres (cours conservés déduits) de ces salles,
    /// sur le cycle, chaque salle comptée une fois.
    pub available_minutes: Minutes,
    /// Vrai : insuffisance démontrée (bloquant) ; faux : capacité tendue (avertissement).
    pub proven: bool,
    pub teachings: Vec<CapacityTeaching>,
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
        // Un même problème rattaché à plusieurs classes n'est listé qu'une fois.
        let mut seen = std::collections::HashSet::new();
        v.retain(|i| seen.insert(i.key()));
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

/// Contrôles d'une classe (cours verrouillés, volumes, durées, capacités). V2.3 : les
/// enseignements de groupes rattachés à la classe (première classe du groupe) sont
/// contrôlés ici, et la capacité horaire est vérifiée pour chaque population.
pub fn class_checks(project: &Project, class: &Class) -> Vec<Issue> {
    let s = &project.settings;
    let step = s.grid_step.max(1);
    let mut out = vec![];
    let pops = project.class_pops(class.id);

    // Cours verrouillés : cohérents entre eux et avec les règles.
    let touches = |l: &Lesson| project.lesson_pops(l).iter().any(|k| pops.contains(k));
    let locked: Vec<Lesson> = project.lessons.iter().filter(|l| l.locked && touches(l)).cloned().collect();
    let mut locked_only = project.clone();
    locked_only.lessons = locked.clone();
    locked_only.alignments.clear();
    for i in hard_issues(&locked_only).into_iter().filter(|i| i.class_ids.contains(&class.id)) {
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

    // Volumes et durées par enseignement (classe entière, puis groupes rattachés).
    let mine: Vec<TeachingRef> = project
        .teachings()
        .into_iter()
        .filter(|t| match t.audience {
            Audience::Class(c) => c == class.id,
            Audience::Group(_) => project.audience_main_class(t.audience) == Some(class.id),
        })
        .collect();
    for t in mine {
        let Some(subject) = project.subject(t.subject_id) else { continue };
        let expected = 2 * project.teaching_weekly(t.audience, t.subject_id);
        let who = project.audience_name(t.audience);
        let classes = project.audience_classes(t.audience);
        let locked_free: Minutes =
            locked.iter().filter(|l| l.teaching() == t && l.align_id.is_none()).map(|l| l.duration * l.weeks.multiplicity()).sum();
        let needed = expected.saturating_sub(locked_free + project.aligned_minutes(t));
        let base = |code: &str, msg: String| Issue::error(code, msg).classes(classes.iter().copied()).subject(subject.id);
        // Mode avec salles : au moins une salle compatible, active et assez grande.
        if s.rooms.enabled && expected > 0 && project.fitting_rooms(t.audience, subject.id).is_empty() {
            out.push(base(
                codes::SALLE_AUCUNE_COMPATIBLE,
                format!(
                    "{} : aucune salle active, compatible ({}) et assez grande{} pour {}.",
                    who,
                    if subject.room_kinds.is_empty() {
                        "tout type".to_string()
                    } else {
                        subject.room_kinds.iter().map(|k| k.label()).collect::<Vec<_>>().join(" ou ")
                    },
                    project.audience_headcount(t.audience).map(|n| format!(" ({n} élèves)")).unwrap_or_default(),
                    subject.name
                ),
            ));
        }
        if needed == 0 {
            continue;
        }
        // Règle particulière : incohérences expliquées (bloquantes) ; une organisation
        // imposée remplace les durées de la matière pour cet enseignement.
        if let Some(r) = project.teaching_rule(t) {
            for e in crate::teaching_rules::rule_problems(project, r) {
                out.push(base(codes::ENSEIGNEMENT_INCOHERENT, format!("{e}.")));
            }
            if !r.sessions.is_empty() {
                continue;
            }
        }
        let rules: Vec<&DurationRule> = subject.enabled_rules().collect();
        if rules.is_empty() {
            out.push(base(
                codes::MATIERE_SANS_DUREE,
                format!(
                    "{} : {} doit être enseignée ({} sur le cycle) mais aucune durée de séance n'est autorisée.",
                    who,
                    subject.name,
                    fmt_duration(needed)
                ),
            ));
            continue;
        }
        if needed % step != 0 {
            out.push(base(
                codes::VOLUME_NON_ALIGNE,
                format!(
                    "{} : le volume restant de {} ({}) n'est pas un multiple du pas de {}.",
                    who,
                    subject.name,
                    fmt_duration(needed),
                    fmt_duration(step)
                ),
            ));
            continue;
        }
        let coins: Vec<Minutes> = rules.iter().map(|r| r.minutes).collect();
        if !reachable(needed, &coins) {
            let list: Vec<String> = coins.iter().map(|&c| fmt_duration(c)).collect();
            out.push(base(
                codes::VOLUME_INCOMPATIBLE_DUREES,
                format!(
                    "{} : {} de {} à placer sur le cycle ne peuvent pas être obtenues avec les durées autorisées ({}).",
                    who,
                    fmt_duration(needed),
                    subject.name,
                    list.join(", ")
                ),
            ));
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
                out.push(base(
                    codes::CAPACITE_MATIERE,
                    format!(
                        "{} : {} à placer en {} sur le cycle, mais les séances autorisées (fin imposée à {}) permettent au plus {}.",
                        who,
                        fmt_duration(needed),
                        subject.name,
                        ends.join(", "),
                        fmt_duration(max_cycle)
                    ),
                ));
            }
        }
    }

    // Capacité horaire de chaque population (borne supérieure tenant compte du déjeuner) :
    // ses heures restantes (classe entière, groupes, séances alignées) doivent tenir dans
    // ses créneaux libres.
    for &pop in &pops {
        let mut total_needed = 0;
        for t in project.teachings() {
            if !project.audience_pops(t.audience).contains(&pop) {
                continue;
            }
            let expected = 2 * project.teaching_weekly(t.audience, t.subject_id);
            let placed: Minutes = locked.iter().filter(|l| l.teaching() == t).map(|l| l.duration * l.weeks.multiplicity()).sum();
            total_needed += expected.saturating_sub(placed);
        }
        let mut capacity = 0;
        for d in s.enabled_days() {
            let cap = day_capacity(d, step, &s.lunch);
            for w in Week::ALL {
                let used: Minutes = locked
                    .iter()
                    .filter(|l| l.day == d.day && l.weeks.includes(w) && project.lesson_pops(l).contains(&pop))
                    .map(|l| l.duration)
                    .sum();
                capacity += cap.saturating_sub(used);
            }
        }
        if total_needed > capacity {
            out.push(
                Issue::error(
                    codes::CAPACITE_INSUFFISANTE,
                    format!(
                        "{} : {} restent à placer sur le cycle de deux semaines, mais les créneaux ouverts (pause déjeuner déduite) en offrent au plus {}.",
                        project.pop_name(pop),
                        fmt_duration(total_needed),
                        fmt_duration(capacity)
                    ),
                )
                .class(class.id),
            );
        }
    }
    out
}

/// Alignements contradictoires (V2.3) parmi ceux qui concernent les classes visées.
pub fn alignment_checks(project: &Project, scope: &[u32]) -> Vec<Issue> {
    let mut out = vec![];
    for a in &project.alignments {
        let classes: Vec<u32> = a.members.iter().flat_map(|m| project.audience_classes(m.audience)).collect();
        if !classes.iter().any(|c| scope.contains(c)) {
            continue;
        }
        let problems = crate::group_ops::alignment_problems(project, a);
        if !problems.is_empty() {
            out.push(
                Issue::error(codes::ALIGNEMENT_CONTRADICTOIRE, format!("Alignement « {} » impossible : {}.", a.name, problems.join(" ; ")))
                    .classes(classes),
            );
        }
    }
    out
}

/// Seuil de l'avertissement « capacité tendue » : demande ≥ 90 % des créneaux libres.
const ROOM_TIGHT_PERCENT: u64 = 90;

/// Capacité des salles (V2.3.1), mode avec salles uniquement. **Condition nécessaire**
/// (lemme de Hall) : pour tout ensemble de salles U, les enseignements qui ne peuvent
/// utiliser **que** des salles de U doivent tenir dans les créneaux libres de U. Chaque
/// minute de cours occupe une minute d'une salle distincte ; une salle n'est comptée
/// qu'une fois dans U ; un cours commun (enseignement de groupe) n'est compté qu'une fois ;
/// les séances alignées, simultanées, n'exigent rien de moins. Une violation est donc
/// une **preuve** d'impossibilité. Les ensembles U examinés : les salles possibles de
/// chaque enseignement, et toutes les salles actives d'un même type. Prudence :
/// - la demande déduit tous les cours conservés de l'enseignement, même sans salle
///   (sous-estimation) ;
/// - la capacité compte tous les créneaux ouverts et disponibles, pause déjeuner comprise
///   (surestimation).
///
/// Le contrôle peut donc laisser passer un cas impossible, jamais refuser un cas soluble.
/// Une demande d'au moins 90 % de la capacité donne un simple avertissement.
pub fn room_capacity_checks(project: &Project, scope: &[u32]) -> (Vec<Issue>, Vec<RoomCapacity>) {
    let s = &project.settings;
    if !s.rooms.enabled {
        return (vec![], vec![]);
    }
    let step = s.grid_step.max(1);
    let fixed = fixed_lessons(project, scope);
    // Créneaux libres de chaque salle active sur le cycle.
    let free_of = |r: &Room| -> Minutes {
        let mut total = 0;
        for w in Week::ALL {
            for d in s.enabled_days() {
                let mut t = d.start;
                while t + step <= d.end {
                    let busy = fixed
                        .iter()
                        .any(|l| l.room_id == Some(r.id) && l.day == d.day && l.weeks.includes(w) && l.start <= t && t < l.end());
                    if d.slot_open(t, step) && r.is_available(w, d.day, t) && !busy {
                        total += step;
                    }
                    t += step;
                }
            }
        }
        total
    };
    let free: std::collections::BTreeMap<u32, Minutes> = project.rooms.iter().filter(|r| r.active).map(|r| (r.id, free_of(r))).collect();
    // Demande restante de chaque enseignement du périmètre et ses salles possibles.
    struct Need {
        t: TeachingRef,
        rooms: Vec<u32>,
        minutes: Minutes,
    }
    let needs: Vec<Need> = project
        .teachings_of_classes(scope)
        .into_iter()
        .filter_map(|t| {
            let expected = 2 * project.teaching_weekly(t.audience, t.subject_id);
            let kept: Minutes = fixed.iter().filter(|l| l.teaching() == t).map(|l| l.duration * l.weeks.multiplicity()).sum();
            let minutes = expected.saturating_sub(kept);
            let mut rooms: Vec<u32> = project.fitting_rooms(t.audience, t.subject_id).iter().map(|r| r.id).collect();
            rooms.sort_unstable();
            (minutes > 0 && !rooms.is_empty()).then_some(Need { t, rooms, minutes })
        })
        .collect();
    // Ensembles de salles examinés.
    let mut sets: Vec<Vec<u32>> = needs.iter().map(|n| n.rooms.clone()).collect();
    for kind in RoomKind::ALL {
        let v: Vec<u32> = project.rooms.iter().filter(|r| r.active && r.kind == kind).map(|r| r.id).collect();
        if !v.is_empty() {
            sets.push(v);
        }
    }
    sets.sort();
    sets.dedup();
    let mut issues = vec![];
    let mut details = vec![];
    for u in sets {
        let concerned: Vec<&Need> = needs.iter().filter(|n| n.rooms.iter().all(|r| u.contains(r))).collect();
        if concerned.is_empty() {
            continue;
        }
        let needed: Minutes = concerned.iter().map(|n| n.minutes).sum();
        let available: Minutes = u.iter().map(|r| free.get(r).copied().unwrap_or(0)).sum();
        let proven = needed > available;
        let tight = !proven && needed as u64 * 100 >= available as u64 * ROOM_TIGHT_PERCENT;
        if !proven && !tight {
            continue;
        }
        let names: Vec<String> = u.iter().filter_map(|&r| project.room(r)).map(|r| r.name.clone()).collect();
        let teachings: Vec<CapacityTeaching> = concerned
            .iter()
            .map(|n| CapacityTeaching {
                class_id: project.audience_main_class(n.t.audience).unwrap_or(0),
                class_name: project.audience_name(n.t.audience),
                subject_id: n.t.subject_id,
                subject_name: project.subject(n.t.subject_id).map(|x| x.name.clone()).unwrap_or_default(),
                minutes: n.minutes,
            })
            .collect();
        let list: Vec<String> =
            teachings.iter().map(|x| format!("{} {} ({})", x.subject_name, x.class_name, fmt_duration(x.minutes))).collect();
        let classes: Vec<u32> = concerned.iter().flat_map(|n| project.audience_classes(n.t.audience)).collect();
        let what = if names.len() == 1 { format!("Salle {}", names[0]) } else { format!("Salles {}", names.join(", ")) };
        let mut issue = if proven {
            Issue::error(
                codes::SALLE_CAPACITE_INSUFFISANTE,
                format!(
                    "{what} : {} à placer sur le cycle par les enseignements qui ne peuvent utiliser que ces salles, pour {} de créneaux ouverts, disponibles et libres. Insuffisance démontrée : ajoutez une salle compatible, élargissez les types ou salles autorisés, ou réduisez les volumes. Enseignements : {}.",
                    fmt_duration(needed),
                    fmt_duration(available),
                    list.join(", ")
                ),
            )
        } else {
            Issue::new(
                codes::SALLE_CAPACITE_TENDUE,
                Severity::Warning,
                format!(
                    "{what} : {} à placer sur le cycle pour {} de créneaux libres ({} %). Ce n'est pas une impossibilité, mais la recherche peut être longue. Enseignements : {}.",
                    fmt_duration(needed),
                    fmt_duration(available),
                    needed as u64 * 100 / (available.max(1) as u64),
                    list.join(", ")
                ),
            )
        }
        .classes(classes);
        for &r in &u {
            issue = issue.room(r);
        }
        issues.push(issue);
        details.push(RoomCapacity {
            room_ids: u.clone(),
            room_names: names,
            needed_minutes: needed,
            available_minutes: available,
            proven,
            teachings,
        });
    }
    (issues, details)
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
    let mut room_capacity = vec![];
    if global.iter().all(|i| i.severity != Severity::Error) {
        for c in project.classes.iter().filter(|c| class_ids.contains(&c.id)) {
            per_class.insert(c.id, class_checks(project, c));
        }
        // Un alignement contradictoire bloque la composante de ses classes (elles sont
        // toujours recherchées ensemble).
        for i in alignment_checks(project, class_ids) {
            let first = i.class_ids.iter().copied().find(|c| class_ids.contains(c)).unwrap_or(i.class_ids[0]);
            per_class.entry(first).or_insert_with(Vec::new).push(i);
        }
        // Capacité des salles : une insuffisance démontrée bloque chaque classe concernée
        // (listée une seule fois) ; une capacité tendue n'est qu'un avertissement.
        let (room_issues, rc) = room_capacity_checks(project, class_ids);
        room_capacity = rc;
        for i in room_issues {
            if i.severity == Severity::Error {
                for &c in i.class_ids.iter().filter(|c| class_ids.contains(c)) {
                    per_class.entry(c).or_insert_with(Vec::new).push(i.clone());
                }
            } else {
                global.push(i);
            }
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
            return Precheck { global, per_class, per_teacher, capacity, room_capacity };
        }
    }
    Precheck { global, per_class, per_teacher: BTreeMap::new(), capacity: vec![], room_capacity }
}

/// Cours conservés par une génération des classes `scope` : cours des autres classes,
/// cours verrouillés (position).
pub fn fixed_lessons<'a>(project: &'a Project, scope: &[u32]) -> Vec<&'a Lesson> {
    project.lessons.iter().filter(|l| l.locked || !project.lesson_classes(l).iter().any(|c| scope.contains(c))).collect()
}

/// Conflits entre cours verrouillés de classes différentes (ou avec les cours conservés
/// des autres classes), notamment via un professeur commun.
fn locked_cross_checks(project: &Project, scope: &[u32], mode: GenerationMode) -> Vec<Issue> {
    let locked: Vec<u32> =
        project.lessons.iter().filter(|l| l.locked && project.lesson_classes(l).iter().any(|c| scope.contains(c))).map(|l| l.id).collect();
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
    // Enseignements du périmètre : classes entières, puis groupes (un enseignement de
    // groupe compte une seule fois dans la charge du professeur).
    let mut missing: BTreeMap<Audience, Vec<String>> = BTreeMap::new();
    for t in project.teachings_of_classes(scope) {
        let Some(subject) = project.subject(t.subject_id) else { continue };
        let expected = 2 * project.teaching_weekly(t.audience, t.subject_id);
        let who = project.audience_name(t.audience);
        let classes = project.audience_classes(t.audience);
        let locked: Minutes = fixed.iter().filter(|l| l.teaching() == t).map(|l| l.duration * l.weeks.multiplicity()).sum();
        let remaining = expected.saturating_sub(locked);
        let Some(tid) = project.teaching_teacher(t.audience, t.subject_id) else {
            missing.entry(t.audience).or_default().push(subject.short_name.clone());
            continue;
        };
        let Some(teacher) = project.teacher(tid) else { continue };
        if !teacher.teaches(subject.id) {
            out.push(
                Issue::error(
                    codes::AFFECTATION_INCOMPATIBLE,
                    format!(
                        "{} : {} est affecté(e) en {} sans enseigner cette matière. Corrigez l'affectation avant de générer.",
                        who, teacher.name, subject.name
                    ),
                )
                .classes(classes.iter().copied())
                .subject(subject.id)
                .teacher(tid),
            );
        }
        *need.entry(tid).or_default() += remaining;
        if remaining == 0 {
            continue;
        }
        teachings.entry(tid).or_default().push(CapacityTeaching {
            class_id: classes.first().copied().unwrap_or(0),
            class_name: who.clone(),
            subject_id: subject.id,
            subject_name: subject.name.clone(),
            minutes: remaining,
        });
        // Au moins un placement possible compte tenu des disponibilités.
        let possible = subject.enabled_rules().any(|r| {
            s.enabled_days().any(|d| {
                let mut st = d.start;
                while st + r.minutes <= d.end {
                    let ok = r.allows_end(st + r.minutes)
                        && Week::ALL.iter().any(|&w| {
                            (st..st + r.minutes).step_by(step as usize).all(|x| d.slot_open(x, step) && teacher.is_available(w, d.day, x))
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
                        who, subject.name, teacher.name
                    ),
                )
                .classes(classes.iter().copied())
                .subject(subject.id)
                .teacher(tid),
            );
        }
    }
    for (a, list) in missing {
        out.push(
            Issue::new(
                codes::AFFECTATION_MANQUANTE,
                Severity::Warning,
                format!("{} : {} enseignement(s) sans professeur ({}).", project.audience_name(a), list.len(), list.join(", ")),
            )
            .classes(project.audience_classes(a)),
        );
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
