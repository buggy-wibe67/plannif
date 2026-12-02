//! Opérations d'édition du projet. Toute modification d'emploi du temps passe par
//! le validateur central : une modification qui introduit une nouvelle violation
//! d'une contrainte obligatoire est refusée et le projet reste inchangé.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::defaults::next_class_name;
use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::time::{fmt_duration, fmt_time, Minutes};
use crate::validate::hard_issues;

/// Refus d'une opération, avec code stable et explication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub issues: Vec<Issue>,
}

impl Refusal {
    pub fn new(code: &str, message: impl Into<String>) -> Refusal {
        Refusal { code: code.to_string(), message: message.into(), issues: vec![] }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} : {}", self.code, self.message)
    }
}

pub type OpResult<T> = Result<T, Refusal>;

/// Données d'un cours saisies dans l'interface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonDraft {
    pub class_id: u32,
    pub subject_id: u32,
    pub day: u8,
    pub start: Minutes,
    pub duration: Minutes,
    pub weeks: WeekPattern,
    #[serde(default)]
    pub locked: bool,
    /// Salle du cours (V2.2) ; la position verrouillée n'empêche pas de la changer.
    #[serde(default)]
    pub room_id: Option<u32>,
    #[serde(default)]
    pub room_fixed: bool,
    /// Groupe (V2.3) : absent = classe entière. Pour un groupe, `class_id` est ignoré
    /// (classe de rattachement calculée).
    #[serde(default)]
    pub group_id: Option<u32>,
}

/// Clé de comparaison avant / après pour détecter les violations nouvelles.
fn edit_key(i: &Issue) -> String {
    match i.code.as_str() {
        // Ces problèmes sont identifiés par leur portée (classe, jour, semaine, matière),
        // pas par la liste des cours, afin de permettre une réparation progressive.
        codes::PAUSE_DEJEUNER | codes::PROF_PAUSE_DEJEUNER | codes::VOLUME_DEPASSE => {
            format!("{}|{:?}|{:?}|{:?}", i.code, i.class_ids, i.subject_ids, i.slots)
        }
        _ => i.key(),
    }
}

/// Applique `change` sur une copie ; refuse si de nouvelles erreurs obligatoires apparaissent.
pub(crate) fn guarded<T>(project: &mut Project, change: impl FnOnce(&mut Project) -> OpResult<T>) -> OpResult<T> {
    let before: HashSet<String> = hard_issues(project).iter().filter(|i| i.severity == Severity::Error).map(edit_key).collect();
    let mut candidate = project.clone();
    let value = change(&mut candidate)?;
    let new_errors: Vec<Issue> =
        hard_issues(&candidate).into_iter().filter(|i| i.severity == Severity::Error && !before.contains(&edit_key(i))).collect();
    if let Some(first) = new_errors.first() {
        let mut r = Refusal::new(&first.code, format!("Modification refusée : {}", first.message));
        r.issues = new_errors;
        return Err(r);
    }
    *project = candidate;
    Ok(value)
}

fn check_draft(project: &Project, d: &LessonDraft) -> OpResult<()> {
    if let Some(g) = d.group_id {
        if project.group(g).is_none() {
            return Err(Refusal::new(codes::INTROUVABLE, "Groupe introuvable."));
        }
    } else if project.class(d.class_id).is_none() {
        return Err(Refusal::new(codes::INTROUVABLE, "Classe introuvable."));
    }
    if project.subject(d.subject_id).is_none() {
        return Err(Refusal::new(codes::INTROUVABLE, "Matière introuvable."));
    }
    if d.duration == 0 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "La durée d'un cours doit être positive."));
    }
    Ok(())
}

fn locked_refusal(l: &Lesson) -> Refusal {
    Refusal::new(
        codes::COURS_VERROUILLE,
        format!(
            "Ce cours ({} à {}) est verrouillé : déverrouillez-le avant de le modifier, de le déplacer ou de le supprimer.",
            crate::time::day_name(l.day),
            fmt_time(l.start)
        ),
    )
}

/// Ajoute un cours. Retourne son identifiant.
pub fn add_lesson(project: &mut Project, d: &LessonDraft) -> OpResult<u32> {
    check_draft(project, d)?;
    let class_id = draft_class(project, d);
    guarded(project, |p| {
        let id = p.alloc_id();
        p.lessons.push(Lesson {
            id,
            class_id,
            group_id: d.group_id,
            subject_id: d.subject_id,
            day: d.day,
            start: d.start,
            duration: d.duration,
            weeks: d.weeks,
            locked: d.locked,
            room_id: d.room_id,
            room_fixed: d.room_fixed && d.room_id.is_some(),
            align_id: None,
        });
        Ok(id)
    })
}

/// Classe de rattachement d'un cours saisi (première classe du groupe).
fn draft_class(project: &Project, d: &LessonDraft) -> u32 {
    match d.group_id {
        Some(g) => project.audience_main_class(Audience::Group(g)).unwrap_or(d.class_id),
        None => d.class_id,
    }
}

/// Modifie un cours (matière, jour, horaire, durée, occurrence, verrou).
pub fn update_lesson(project: &mut Project, id: u32, d: &LessonDraft) -> OpResult<()> {
    check_draft(project, d)?;
    let current = project.lesson(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Cours introuvable."))?;
    let class_id = draft_class(project, d);
    let changes_position = current.class_id != class_id
        || current.group_id != d.group_id
        || current.subject_id != d.subject_id
        || current.day != d.day
        || current.start != d.start
        || current.duration != d.duration
        || current.weeks != d.weeks;
    if current.locked && changes_position {
        return Err(locked_refusal(&current));
    }
    // Séance alignée (V2.3) : seuls le jour et l'heure peuvent changer, pour toute la
    // séance à la fois ; la salle et le verrou restent propres à chaque cours.
    if current.align_id.is_some() {
        if current.group_id != d.group_id
            || current.subject_id != d.subject_id
            || current.duration != d.duration
            || current.weeks != d.weeks
            || (d.group_id.is_none() && current.class_id != d.class_id)
        {
            return Err(Refusal::new(
                codes::ALIGNEMENT_ROMPU,
                "Ce cours fait partie d'une séance alignée : son public, sa matière, sa durée et ses semaines sont fixés par l'alignement. Modifiez l'alignement, ou supprimez la séance alignée.",
            ));
        }
        let mut candidate = project.clone();
        if current.day != d.day || current.start != d.start {
            crate::group_ops::move_aligned(&mut candidate, id, d.day, d.start)?;
        }
        guarded(&mut candidate, |p| {
            let l = p.lessons.iter_mut().find(|l| l.id == id).expect("vérifié");
            l.locked = d.locked;
            l.room_id = d.room_id;
            l.room_fixed = d.room_fixed && d.room_id.is_some();
            Ok(())
        })?;
        *project = candidate;
        return Ok(());
    }
    guarded(project, |p| {
        let l = p.lessons.iter_mut().find(|l| l.id == id).expect("vérifié");
        l.class_id = class_id;
        l.group_id = d.group_id;
        l.subject_id = d.subject_id;
        l.day = d.day;
        l.start = d.start;
        l.duration = d.duration;
        l.weeks = d.weeks;
        l.locked = d.locked;
        l.room_id = d.room_id;
        l.room_fixed = d.room_fixed && d.room_id.is_some();
        Ok(())
    })
}

/// Affecte (ou retire) la salle d'un cours, et l'impose éventuellement. Autorisé même si la
/// position du cours est verrouillée. Refusé si une nouvelle violation obligatoire apparaît
/// (salle occupée, indisponible, incompatible, trop petite…).
pub fn set_lesson_room(project: &mut Project, id: u32, room_id: Option<u32>, fixed: bool) -> OpResult<()> {
    project.lesson(id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Cours introuvable."))?;
    if let Some(r) = room_id {
        let room = project.room(r).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Salle introuvable."))?;
        if !room.active {
            return Err(Refusal::new(codes::SALLE_INACTIVE, format!("La salle {} est désactivée.", room.name)));
        }
    }
    guarded(project, |p| {
        let l = p.lessons.iter_mut().find(|l| l.id == id).expect("vérifié");
        l.room_id = room_id;
        l.room_fixed = fixed && room_id.is_some();
        Ok(())
    })
}

// ---------------------------------------------------------------- salles

fn check_room(project: &Project, r: &Room) -> OpResult<()> {
    if r.name.trim().is_empty() || r.short_name.trim().is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Indiquez le nom et le libellé court de la salle."));
    }
    if project.rooms.iter().any(|x| x.id != r.id && x.name.trim() == r.name.trim()) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Une salle s'appelle déjà « {} ».", r.name.trim())));
    }
    if r.capacity == Some(0) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "La capacité doit être positive (laisser vide si inconnue)."));
    }
    Ok(())
}

/// Ajoute (id = 0) ou met à jour une salle. Une modification n'est jamais refusée pour
/// des cours existants : la validation signale ensuite les cours devenus incompatibles.
pub fn upsert_room(project: &mut Project, mut r: Room) -> OpResult<u32> {
    check_room(project, &r)?;
    r.name = r.name.trim().to_string();
    r.short_name = r.short_name.trim().to_string();
    for v in [&mut r.unavailable_even, &mut r.unavailable_odd] {
        v.sort_unstable();
        v.dedup();
    }
    if r.id == 0 || project.room(r.id).is_none() {
        r.id = project.alloc_id();
        let id = r.id;
        project.rooms.push(r);
        Ok(id)
    } else {
        let id = r.id;
        *project.rooms.iter_mut().find(|x| x.id == id).expect("vérifié") = r;
        Ok(id)
    }
}

/// Crée `count` salles sur le modèle de `template` (type, capacité, disponibilités) :
/// noms « préfixe + numéro » à partir de `first`. Renvoie les identifiants créés.
pub fn add_rooms(project: &mut Project, template: &Room, prefix: &str, first: u32, count: u32) -> OpResult<Vec<u32>> {
    if count == 0 || count > 100 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Nombre de salles entre 1 et 100."));
    }
    let mut candidate = project.clone();
    let mut ids = vec![];
    for n in first..first + count {
        let mut r = template.clone();
        r.id = 0;
        r.name = format!("{prefix}{n}");
        // Libellé court : initiales du préfixe + numéro (« Salle » → S1, « Labo SVT » → LS1).
        let initials: String = prefix.split_whitespace().filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect();
        r.short_name = format!("{initials}{n}");
        ids.push(upsert_room(&mut candidate, r)?);
    }
    *project = candidate;
    Ok(ids)
}

/// Supprime une salle. Si des cours l'utilisent, confirmation requise : leur affectation
/// de salle est alors retirée (les cours restent en place). Aucune référence invalide ne
/// subsiste (cours, salles autorisées des classes).
pub fn delete_room(project: &mut Project, id: u32, confirm: bool) -> OpResult<usize> {
    let room = project.room(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Salle introuvable."))?;
    let used: Vec<u32> = project.lessons.iter().filter(|l| l.room_id == Some(id)).map(|l| l.id).collect();
    if !used.is_empty() && !confirm {
        let mut details: Vec<String> = project
            .lessons
            .iter()
            .filter(|l| l.room_id == Some(id))
            .take(6)
            .map(|l| {
                format!(
                    "{} {} {} {}",
                    project.audience_name(l.audience()),
                    project.subject(l.subject_id).map(|s| s.short_name.as_str()).unwrap_or("?"),
                    crate::time::day_name(l.day),
                    fmt_time(l.start)
                )
            })
            .collect();
        if used.len() > 6 {
            details.push("…".into());
        }
        let mut r = Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!(
                "{} cours utilisent la salle {} ({}). Confirmer retire leur affectation de salle (les cours restent en place). Pour garder l'historique, désactivez plutôt la salle.",
                used.len(),
                room.name,
                details.join(", ")
            ),
        );
        r.issues = vec![Issue::new(codes::CONFIRMATION_REQUISE, Severity::Warning, "Cours concernés").lessons(used.iter().copied())];
        return Err(r);
    }
    for l in project.lessons.iter_mut().filter(|l| l.room_id == Some(id)) {
        l.room_id = None;
        l.room_fixed = false;
    }
    for c in &mut project.classes {
        for v in c.allowed_rooms.values_mut() {
            v.retain(|&r| r != id);
        }
        c.allowed_rooms.retain(|_, v| !v.is_empty());
    }
    for g in &mut project.groups {
        for t in g.teachings.values_mut() {
            t.allowed_rooms.retain(|&r| r != id);
        }
    }
    for t in &mut project.teachers {
        if t.home_room == Some(id) {
            t.home_room = None;
        }
    }
    project.rooms.retain(|r| r.id != id);
    Ok(used.len())
}

/// Effectif d'une classe (`None` = inconnu).
pub fn set_class_headcount(project: &mut Project, class_id: u32, headcount: Option<u32>) -> OpResult<()> {
    if headcount == Some(0) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "L'effectif doit être positif (laisser vide si inconnu)."));
    }
    let c = project.classes.iter_mut().find(|c| c.id == class_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    c.headcount = headcount;
    Ok(())
}

/// Types de salles compatibles avec une matière (vide = tout type).
pub fn set_subject_room_kinds(project: &mut Project, subject_id: u32, mut kinds: Vec<RoomKind>) -> OpResult<()> {
    kinds.sort_unstable();
    kinds.dedup();
    let s =
        project.subjects.iter_mut().find(|s| s.id == subject_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Matière introuvable."))?;
    s.room_kinds = kinds;
    Ok(())
}

/// Salles autorisées pour un enseignement d'une classe (vide = pas de restriction).
pub fn set_allowed_rooms(project: &mut Project, class_id: u32, subject_id: u32, mut rooms: Vec<u32>) -> OpResult<()> {
    if let Some(bad) = rooms.iter().find(|&&r| project.room(r).is_none()) {
        return Err(Refusal::new(codes::INTROUVABLE, format!("Salle #{bad} introuvable.")));
    }
    project.subject(subject_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Matière introuvable."))?;
    rooms.sort_unstable();
    rooms.dedup();
    let c = project.classes.iter_mut().find(|c| c.id == class_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    if rooms.is_empty() {
        c.allowed_rooms.remove(&subject_id);
    } else {
        c.allowed_rooms.insert(subject_id, rooms);
    }
    Ok(())
}

/// Déplace un cours (glisser-déposer ou formulaire).
pub fn move_lesson(project: &mut Project, id: u32, day: u8, start: Minutes, weeks: Option<WeekPattern>) -> OpResult<()> {
    let current = project.lesson(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Cours introuvable."))?;
    let draft = LessonDraft {
        class_id: current.class_id,
        subject_id: current.subject_id,
        day,
        start,
        duration: current.duration,
        weeks: weeks.unwrap_or(current.weeks),
        locked: current.locked,
        room_id: current.room_id,
        room_fixed: current.room_fixed,
        group_id: current.group_id,
    };
    update_lesson(project, id, &draft)
}

/// Supprime un cours ; pour une séance alignée, toute la séance (tous ses cours) est
/// supprimée, jamais un seul de ses cours.
pub fn delete_lesson(project: &mut Project, id: u32) -> OpResult<()> {
    let current = project.lesson(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Cours introuvable."))?;
    let ids: Vec<u32> = if current.align_id.is_some() { project.aligned_with(&current).iter().map(|l| l.id).collect() } else { vec![id] };
    if let Some(l) = project.lessons.iter().find(|l| ids.contains(&l.id) && l.locked) {
        return Err(locked_refusal(l));
    }
    project.lessons.retain(|l| !ids.contains(&l.id));
    Ok(())
}

/// Verrouille ou déverrouille un cours ; une séance alignée est (dé)verrouillée en entier.
pub fn set_locked(project: &mut Project, id: u32, locked: bool) -> OpResult<()> {
    let current = project.lesson(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Cours introuvable."))?;
    let ids: Vec<u32> = if current.align_id.is_some() { project.aligned_with(&current).iter().map(|l| l.id).collect() } else { vec![id] };
    for l in project.lessons.iter_mut().filter(|l| ids.contains(&l.id)) {
        l.locked = locked;
    }
    Ok(())
}

/// Le cours concerne-t-il la classe (classe entière, ou groupe comprenant des élèves de
/// la classe) ?
fn touches(project: &Project, l: &Lesson, class_id: u32) -> bool {
    l.class_id == class_id || project.lesson_classes(l).contains(&class_id)
}

/// Verrouille ou déverrouille tous les cours d'une classe, y compris ses cours de
/// groupes (ou de toutes si `None`).
pub fn set_locked_all(project: &mut Project, class_id: Option<u32>, locked: bool) -> usize {
    let ids: Vec<u32> = project.lessons.iter().filter(|l| class_id.is_none_or(|c| touches(project, l, c))).map(|l| l.id).collect();
    for l in project.lessons.iter_mut().filter(|l| ids.contains(&l.id)) {
        l.locked = locked;
    }
    ids.len()
}

/// Supprime tous les cours non verrouillés d'une classe (y compris ses cours de groupes).
pub fn clear_unlocked(project: &mut Project, class_id: Option<u32>) -> usize {
    let ids: Vec<u32> =
        project.lessons.iter().filter(|l| !l.locked && class_id.is_none_or(|c| touches(project, l, c))).map(|l| l.id).collect();
    project.lessons.retain(|l| !ids.contains(&l.id));
    ids.len()
}

// ---------------------------------------------------------------- classes

fn check_class_name(project: &Project, name: &str, except: Option<u32>) -> OpResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom de la classe ne peut pas être vide."));
    }
    if project.classes.iter().any(|c| c.name == name && Some(c.id) != except) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Une classe s'appelle déjà « {name} ».")));
    }
    Ok(name.to_string())
}

pub fn add_class(project: &mut Project, level: Level, name: Option<&str>) -> OpResult<u32> {
    let name = match name {
        Some(n) if !n.trim().is_empty() => check_class_name(project, n, None)?,
        _ => next_class_name(project, level),
    };
    let id = project.alloc_id();
    // Insère après la dernière classe du même niveau pour garder l'ordre 6e → 3e.
    let pos = project.classes.iter().rposition(|c| c.level <= level).map(|i| i + 1).unwrap_or(0);
    project.classes.insert(
        pos,
        Class {
            id,
            name,
            level,
            overrides: BTreeMap::new(),
            assignments: BTreeMap::new(),
            headcount: None,
            allowed_rooms: BTreeMap::new(),
            fixed_assignments: Default::default(),
        },
    );
    Ok(id)
}

pub fn rename_class(project: &mut Project, id: u32, name: &str) -> OpResult<()> {
    let name = check_class_name(project, name, Some(id))?;
    let c = project.classes.iter_mut().find(|c| c.id == id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    c.name = name;
    Ok(())
}

/// Supprime une classe. Si elle a des cours, `confirm` doit être vrai. Ses populations
/// sont retirées des groupes ; un groupe qui n'a plus d'élèves est supprimé avec ses
/// cours.
pub fn delete_class(project: &mut Project, id: u32, confirm: bool) -> OpResult<usize> {
    let class = project.class(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    let pops = project.class_pops(id);
    let emptied: Vec<u32> =
        project.groups.iter().filter(|g| project.expand_pops(&g.population_ids).iter().all(|k| pops.contains(k))).map(|g| g.id).collect();
    let n = project
        .lessons
        .iter()
        .filter(|l| (l.group_id.is_none() && l.class_id == id) || l.group_id.is_some_and(|g| emptied.contains(&g)))
        .count();
    if n > 0 && !confirm {
        return Err(Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!(
                "La suppression de la classe {} effacera {} cours{}. Confirmez la suppression.",
                class.name,
                n,
                if emptied.is_empty() {
                    String::new()
                } else {
                    format!(" (dont ceux de {} groupe(s) qui n'auraient plus d'élèves)", emptied.len())
                }
            ),
        ));
    }
    project.lessons.retain(|l| !((l.group_id.is_none() && l.class_id == id) || l.group_id.is_some_and(|g| emptied.contains(&g))));
    crate::group_ops::remove_alignment_members(project, |m| {
        m.audience == Audience::Class(id) || matches!(m.audience, Audience::Group(g) if emptied.contains(&g))
    });
    project.teaching_rules.retain(|r| {
        r.teaching.audience != Audience::Class(id) && !matches!(r.teaching.audience, Audience::Group(g) if emptied.contains(&g))
    });
    project.groups.retain(|g| !emptied.contains(&g.id));
    for g in project.groups.iter_mut() {
        g.population_ids.retain(|k| *k != id && !pops.contains(k));
    }
    project.populations.retain(|x| x.class_id != id);
    project.classes.retain(|c| c.id != id);
    project.normalize_group_lessons();
    Ok(n)
}

/// Définit (ou retire avec `None`) une surcharge de volume hebdomadaire pour une classe.
pub fn set_class_override(project: &mut Project, class_id: u32, subject_id: u32, minutes: Option<Minutes>) -> OpResult<()> {
    if project.subject(subject_id).is_none() {
        return Err(Refusal::new(codes::INTROUVABLE, "Matière introuvable."));
    }
    let step = project.settings.grid_step;
    if let Some(m) = minutes {
        check_volume(m, step)?;
    }
    let c = project.classes.iter_mut().find(|c| c.id == class_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    match minutes {
        Some(m) => c.overrides.insert(subject_id, m),
        None => c.overrides.remove(&subject_id),
    };
    Ok(())
}

// ---------------------------------------------------------------- matières

fn check_volume(m: Minutes, step: Minutes) -> OpResult<()> {
    // Le volume hebdomadaire moyen doit être un multiple de la demi-grille :
    // sur le cycle (×2), il est alors multiple du pas.
    if (2 * m) % step != 0 {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!(
                "Le volume {} n'est pas compatible avec la grille de {} (le volume sur deux semaines doit en être un multiple).",
                fmt_duration(m),
                fmt_duration(step)
            ),
        ));
    }
    if m > 40 * 60 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Volume hebdomadaire trop élevé."));
    }
    Ok(())
}

fn check_subject(project: &Project, s: &Subject) -> OpResult<()> {
    let step = project.settings.grid_step;
    if s.name.trim().is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom de la matière ne peut pas être vide."));
    }
    if s.short_name.trim().is_empty() || s.short_name.chars().count() > 8 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le libellé court doit comporter de 1 à 8 caractères."));
    }
    let valid_color = s.color.len() == 7 && s.color.starts_with('#') && s.color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valid_color {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "La couleur doit être au format #rrggbb."));
    }
    for v in s.volumes.values() {
        check_volume(*v, step)?;
    }
    let mut seen = HashSet::new();
    for r in &s.durations {
        if r.minutes == 0 || r.minutes % step != 0 {
            return Err(Refusal::new(
                codes::SAISIE_INVALIDE,
                format!("La durée {} n'est pas un multiple du pas de la grille.", fmt_duration(r.minutes)),
            ));
        }
        if !seen.insert(r.minutes) {
            return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("La durée {} est définie deux fois.", fmt_duration(r.minutes))));
        }
        if r.allowed_ends.iter().any(|e| e % step != 0) {
            return Err(Refusal::new(codes::SAISIE_INVALIDE, "Les heures de fin imposées doivent être alignées sur la grille."));
        }
    }
    Ok(())
}

/// Ajoute (id = 0) ou met à jour une matière.
pub fn upsert_subject(project: &mut Project, mut s: Subject) -> OpResult<u32> {
    check_subject(project, &s)?;
    s.name = s.name.trim().to_string();
    s.short_name = s.short_name.trim().to_string();
    s.durations.sort_by_key(|r| r.minutes);
    if s.id == 0 || project.subject(s.id).is_none() {
        s.id = project.alloc_id();
        let id = s.id;
        project.subjects.push(s);
        Ok(id)
    } else {
        let id = s.id;
        *project.subjects.iter_mut().find(|x| x.id == id).expect("vérifié") = s;
        Ok(id)
    }
}

/// Remplace plusieurs matières en une seule opération (ex. répartition du bloc de sciences).
pub fn update_subjects(project: &mut Project, subjects: Vec<Subject>) -> OpResult<()> {
    let mut candidate = project.clone();
    for s in subjects {
        upsert_subject(&mut candidate, s)?;
    }
    *project = candidate;
    Ok(())
}

pub fn delete_subject(project: &mut Project, id: u32, confirm: bool) -> OpResult<usize> {
    let s = project.subject(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Matière introuvable."))?;
    let n = project.lessons.iter().filter(|l| l.subject_id == id).count();
    if n > 0 && !confirm {
        return Err(Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!("La suppression de la matière {} effacera {} cours. Confirmez la suppression.", s.name, n),
        ));
    }
    if project.lessons.iter().any(|l| l.subject_id == id && l.locked) && !confirm {
        return Err(Refusal::new(codes::CONFIRMATION_REQUISE, "Cette matière a des cours verrouillés."));
    }
    project.lessons.retain(|l| l.subject_id != id);
    project.subjects.retain(|x| x.id != id);
    for c in &mut project.classes {
        c.overrides.remove(&id);
        c.assignments.remove(&id);
    }
    for t in &mut project.teachers {
        t.subject_ids.retain(|&s| s != id);
    }
    for g in &mut project.groups {
        g.teachings.remove(&id);
    }
    crate::group_ops::remove_alignment_members(project, |m| m.subject_id == id);
    project.teaching_rules.retain(|r| r.teaching.subject_id != id);
    Ok(n)
}

// ---------------------------------------------------------------- paramètres

/// Contrôle de cohérence élémentaire des paramètres avant enregistrement.
pub fn set_settings(project: &mut Project, settings: Settings) -> OpResult<()> {
    let step = settings.grid_step;
    if step == 0 || 60 % step != 0 {
        return Err(Refusal::new(codes::PARAM_GRILLE, "Le pas de la grille doit diviser une heure (15, 30 ou 60 minutes)."));
    }
    for d in &settings.days {
        if d.day > 6 {
            return Err(Refusal::new(codes::PARAM_JOURS, "Jour inconnu."));
        }
        if d.start % step != 0 || d.end % step != 0 || d.start >= d.end || d.end > 24 * 60 {
            return Err(Refusal::new(
                codes::PARAM_JOURS,
                format!(
                    "Horaires du {} invalides : l'ouverture doit précéder la fermeture et les deux doivent être alignées sur la grille.",
                    crate::time::day_name(d.day)
                ),
            ));
        }
        if d.closed_slots.iter().any(|t| t % step != 0) {
            return Err(Refusal::new(codes::PARAM_JOURS, "Les créneaux fermés doivent être alignés sur la grille."));
        }
    }
    let l = &settings.lunch;
    if l.window_start % step != 0 || l.window_end % step != 0 || l.min_duration % step != 0 {
        return Err(Refusal::new(
            codes::PARAM_DEJEUNER,
            "La fenêtre et la durée de la pause déjeuner doivent être alignées sur la grille.",
        ));
    }
    if l.window_start >= l.window_end {
        return Err(Refusal::new(codes::PARAM_DEJEUNER, "Le début de la fenêtre déjeuner doit précéder sa fin."));
    }
    if settings.teacher_lunch.min_duration == 0 || settings.teacher_lunch.min_duration % step != 0 {
        return Err(Refusal::new(codes::PARAM_DEJEUNER, "La pause des professeurs doit être un multiple du pas de la grille."));
    }
    if settings.generation.time_limit_seconds == 0 || settings.generation.time_limit_seconds > 3600 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "La limite de temps doit être comprise entre 1 et 3600 secondes."));
    }
    project.settings = settings;
    Ok(())
}

// ---------------------------------------------------------------- professeurs

fn check_teacher(project: &Project, t: &Teacher) -> OpResult<()> {
    let step = project.settings.grid_step;
    if t.name.trim().is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom du professeur ne peut pas être vide."));
    }
    let short = t.short_name.trim();
    if short.is_empty() || short.chars().count() > 8 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le libellé court du professeur doit comporter de 1 à 8 caractères."));
    }
    if project.teachers.iter().any(|x| x.id != t.id && x.short_name.trim().eq_ignore_ascii_case(short)) {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!("Le libellé court « {short} » est déjà utilisé par un autre professeur."),
        ));
    }
    if let Some(sid) = t.subject_ids.iter().find(|&&sid| project.subject(sid).is_none()) {
        return Err(Refusal::new(codes::INTROUVABLE, format!("Matière #{sid} introuvable.")));
    }
    if let Some(rid) = t.home_room {
        if project.room(rid).is_none() {
            return Err(Refusal::new(codes::INTROUVABLE, format!("Salle attitrée #{rid} introuvable.")));
        }
    }
    if let Some(m) = t.service_target {
        if m % step != 0 || m > 60 * 60 {
            return Err(Refusal::new(
                codes::SAISIE_INVALIDE,
                "L'objectif de service doit être un multiple du pas de la grille (et inférieur à 60h).",
            ));
        }
    }
    if t.unavailable_even.iter().chain(&t.unavailable_odd).any(|s| s.start % step != 0 || s.day > 6) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Les créneaux d'indisponibilité doivent être alignés sur la grille."));
    }
    Ok(())
}

/// Ajoute (id = 0) ou met à jour un professeur (nom, matières, service, disponibilités).
/// Une modification des disponibilités n'est jamais refusée : elle déclenche une nouvelle
/// validation qui signale les cours devenus incompatibles.
pub fn upsert_teacher(project: &mut Project, mut t: Teacher) -> OpResult<u32> {
    check_teacher(project, &t)?;
    t.name = t.name.trim().to_string();
    t.short_name = t.short_name.trim().to_string();
    t.subject_ids.sort_unstable();
    t.subject_ids.dedup();
    for v in [&mut t.unavailable_even, &mut t.unavailable_odd] {
        v.sort_unstable();
        v.dedup();
    }
    if t.id == 0 || project.teacher(t.id).is_none() {
        t.id = project.alloc_id();
        let id = t.id;
        project.teachers.push(t);
        Ok(id)
    } else {
        let id = t.id;
        *project.teachers.iter_mut().find(|x| x.id == id).expect("vérifié") = t;
        Ok(id)
    }
}

/// Supprime un professeur et ses affectations. Refusé si des cours verrouillés en
/// dépendent ; confirmation requise s'il a des affectations.
pub fn delete_teacher(project: &mut Project, id: u32, confirm: bool) -> OpResult<usize> {
    let t = project.teacher(id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Professeur introuvable."))?;
    let assigned: Vec<(u32, u32)> =
        project.classes.iter().flat_map(|c| c.assignments.iter().filter(|(_, &tid)| tid == id).map(move |(&sid, _)| (c.id, sid))).collect();
    let group_assigned: Vec<(u32, u32)> = project
        .groups
        .iter()
        .flat_map(|g| g.teachings.iter().filter(|(_, t)| t.teacher_id == Some(id)).map(move |(&sid, _)| (g.id, sid)))
        .collect();
    if project.lessons.iter().any(|l| l.locked && project.lesson_teacher(l) == Some(id)) {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            format!("Des cours verrouillés sont assurés par {} : déverrouillez-les avant de supprimer ce professeur.", t.name),
        ));
    }
    let total = assigned.len() + group_assigned.len();
    if total > 0 && !confirm {
        return Err(Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!(
                "{} a {} affectation(s) ; elles seront retirées (les cours restent en place, sans professeur). Confirmez la suppression.",
                t.name, total
            ),
        ));
    }
    for c in &mut project.classes {
        c.assignments.retain(|_, tid| *tid != id);
    }
    for g in &mut project.groups {
        for t in g.teachings.values_mut() {
            if t.teacher_id == Some(id) {
                t.teacher_id = None;
            }
        }
    }
    project.teachers.retain(|x| x.id != id);
    Ok(total)
}

// ---------------------------------------------------------------- affectations

/// Affecte (ou retire avec `None`) le professeur d'un enseignement (classe, matière).
///
/// Une affectation à un professeur qui n'enseigne pas la matière est acceptée mais signalée
/// par la validation (`AFFECTATION_INCOMPATIBLE`) afin de pouvoir être corrigée. Elle est
/// refusée si des cours verrouillés de cet enseignement existent : ils conservent leur
/// affectation.
pub fn set_assignment(project: &mut Project, class_id: u32, subject_id: u32, teacher_id: Option<u32>) -> OpResult<()> {
    let class = project.class(class_id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    let subject = project.subject(subject_id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Matière introuvable."))?;
    if let Some(t) = teacher_id {
        if project.teacher(t).is_none() {
            return Err(Refusal::new(codes::INTROUVABLE, "Professeur introuvable."));
        }
    }
    let current = class.assignments.get(&subject_id).copied();
    if current == teacher_id {
        return Ok(());
    }
    if project.lessons.iter().any(|l| l.locked && l.group_id.is_none() && l.class_id == class_id && l.subject_id == subject_id) {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            format!(
                "{} : des cours verrouillés de {} conservent leur affectation actuelle. Déverrouillez-les avant de changer de professeur.",
                class.name, subject.name
            ),
        ));
    }
    let c = project.classes.iter_mut().find(|c| c.id == class_id).expect("vérifié");
    match teacher_id {
        Some(t) => c.assignments.insert(subject_id, t),
        None => c.assignments.remove(&subject_id),
    };
    Ok(())
}

/// Affecte un professeur à une matière dans plusieurs classes (ex. français en 6A et 6B).
pub fn assign_many(project: &mut Project, teacher_id: u32, subject_id: u32, class_ids: &[u32]) -> OpResult<()> {
    let mut candidate = project.clone();
    for &c in class_ids {
        set_assignment(&mut candidate, c, subject_id, Some(teacher_id))?;
    }
    *project = candidate;
    Ok(())
}
