//! Architecture extensible des contraintes.
//!
//! Chaque contrainte implémente [`Constraint`] et s'enregistre dans [`registry`].
//! Ajouter une contrainte = créer un type, l'ajouter au registre ; le reste de
//! l'application (édition manuelle, vérification des résultats générés, écran de
//! validation) l'utilise automatiquement.

mod groups;
mod hard;
mod rooms;
mod soft;
mod teachers;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::issues::Issue;
use crate::model::*;
use crate::time::Minutes;

pub use hard::{lunch_for_day, LunchState};

/// Nature d'une contrainte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConstraintKind {
    /// Contrainte obligatoire : une violation rend le planning invalide.
    Hard,
    /// Préférence : produit des avertissements et une pénalité, jamais une invalidité.
    Soft,
}

/// Contexte de validation pré-indexé.
pub struct Context<'a> {
    pub project: &'a Project,
    pub subjects: HashMap<u32, &'a Subject>,
    pub classes: HashMap<u32, &'a Class>,
    pub teachers: HashMap<u32, &'a Teacher>,
    /// Cours de la classe entière, par classe, triés par (jour, début).
    pub by_class: BTreeMap<u32, Vec<&'a Lesson>>,
    /// Cours suivis par chaque population élémentaire (V2.3 : classe entière et groupes
    /// qui la contiennent), triés par (jour, début). Une classe non découpée est une
    /// population (même clé que la classe).
    pub by_pop: BTreeMap<u32, Vec<&'a Lesson>>,
    /// Populations de chaque cours.
    pub pops_of: HashMap<u32, Vec<u32>>,
    /// Classe de chaque population.
    pub pop_class: HashMap<u32, u32>,
}

impl<'a> Context<'a> {
    pub fn new(project: &'a Project) -> Context<'a> {
        let subjects = project.subjects.iter().map(|s| (s.id, s)).collect();
        let classes = project.classes.iter().map(|c| (c.id, c)).collect();
        let teachers = project.teachers.iter().map(|t| (t.id, t)).collect();
        let mut by_class: BTreeMap<u32, Vec<&Lesson>> = BTreeMap::new();
        let mut by_pop: BTreeMap<u32, Vec<&Lesson>> = BTreeMap::new();
        let mut pop_class = HashMap::new();
        for c in &project.classes {
            by_class.insert(c.id, vec![]);
            for p in project.class_pops(c.id) {
                by_pop.insert(p, vec![]);
                pop_class.insert(p, c.id);
            }
        }
        let mut pops_of = HashMap::new();
        for l in &project.lessons {
            if l.group_id.is_none() {
                by_class.entry(l.class_id).or_default().push(l);
            }
            let pops = project.lesson_pops(l);
            for &p in &pops {
                by_pop.entry(p).or_default().push(l);
            }
            pops_of.insert(l.id, pops);
        }
        for v in by_class.values_mut().chain(by_pop.values_mut()) {
            v.sort_by_key(|l| (l.day, l.start, l.id));
        }
        Context { project, subjects, classes, teachers, by_class, by_pop, pops_of, pop_class }
    }

    pub fn class_name(&self, id: u32) -> String {
        self.classes.get(&id).map(|c| c.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    pub fn teacher_name(&self, id: u32) -> String {
        self.teachers.get(&id).map(|t| t.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    pub fn subject_name(&self, id: u32) -> String {
        self.subjects.get(&id).map(|s| s.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    /// Nom du public d'un cours (classe ou groupe).
    pub fn audience_name(&self, l: &Lesson) -> String {
        self.project.audience_name(l.audience())
    }

    /// Classes concernées par un cours.
    pub fn lesson_classes(&self, l: &Lesson) -> Vec<u32> {
        let mut v: Vec<u32> = self.pops(l).iter().filter_map(|p| self.pop_class.get(p).copied()).collect();
        if v.is_empty() {
            v.push(l.class_id);
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn pops(&self, l: &Lesson) -> &[u32] {
        self.pops_of.get(&l.id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Deux cours ont-ils au moins une population commune ?
    pub fn share_pops(&self, a: &Lesson, b: &Lesson) -> bool {
        let pb = self.pops(b);
        self.pops(a).iter().any(|p| pb.contains(p))
    }

    /// Libellé d'un ensemble de populations : nom de la classe quand toutes ses
    /// populations sont présentes, sinon noms des populations.
    pub fn pops_label(&self, keys: &[u32]) -> String {
        let mut parts = vec![];
        for c in &self.project.classes {
            let all = self.project.class_pops(c.id);
            let mine: Vec<u32> = all.iter().copied().filter(|p| keys.contains(p)).collect();
            if mine.is_empty() {
                continue;
            }
            if mine.len() == all.len() {
                parts.push(c.name.clone());
            } else {
                parts.extend(mine.iter().map(|&p| self.project.pop_name(p)));
            }
        }
        parts.join(", ")
    }

    /// Nom d'une population (le nom de la classe si elle n'est pas découpée).
    pub fn pop_name(&self, key: u32) -> String {
        self.project.pop_name(key)
    }

    /// Cours d'une classe entière actifs un jour donné d'une semaine donnée.
    pub fn day_lessons(&self, class_id: u32, day: u8, week: Week) -> Vec<&'a Lesson> {
        self.by_class
            .get(&class_id)
            .map(|v| v.iter().copied().filter(|l| l.day == day && l.weeks.includes(week)).collect())
            .unwrap_or_default()
    }

    /// Cours suivis par une population un jour donné d'une semaine donnée.
    pub fn pop_day_lessons(&self, pop: u32, day: u8, week: Week) -> Vec<&'a Lesson> {
        self.by_pop.get(&pop).map(|v| v.iter().copied().filter(|l| l.day == day && l.weeks.includes(week)).collect()).unwrap_or_default()
    }

    pub fn step(&self) -> Minutes {
        self.project.settings.grid_step.max(1)
    }
}

/// Contrainte (obligatoire ou préférence).
pub trait Constraint: Send + Sync {
    /// Identifiant stable de la contrainte.
    fn id(&self) -> &'static str;
    /// Libellé français.
    fn label(&self) -> &'static str;
    fn kind(&self) -> ConstraintKind;
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>);
}

/// Description d'une contrainte pour l'interface.
#[derive(Clone, Debug, Serialize)]
pub struct ConstraintInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: ConstraintKind,
}

/// Registre de toutes les contraintes actives.
pub fn registry() -> Vec<Box<dyn Constraint>> {
    vec![
        Box::new(hard::References),
        Box::new(hard::OpenSlots),
        Box::new(hard::Durations),
        Box::new(hard::NoOverlap),
        Box::new(hard::Lunch),
        Box::new(hard::Volumes),
        Box::new(groups::GroupIntegrity),
        Box::new(groups::Alignments),
        Box::new(groups::TeachingRules),
        Box::new(teachers::Assignments),
        Box::new(teachers::TeacherOverlap),
        Box::new(teachers::TeacherAvailability),
        Box::new(teachers::TeacherLunch),
        Box::new(rooms::RoomAssignment),
        Box::new(rooms::RoomOverlap),
        Box::new(soft::Gaps),
        Box::new(soft::WeekBalance),
        Box::new(soft::SubjectSpread),
        Box::new(soft::SpreadDays),
        Box::new(groups::PopulationVolumes),
    ]
}

pub fn describe() -> Vec<ConstraintInfo> {
    registry().iter().map(|c| ConstraintInfo { id: c.id(), label: c.label(), kind: c.kind() }).collect()
}
