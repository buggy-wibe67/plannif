//! Architecture extensible des contraintes.
//!
//! Chaque contrainte implémente [`Constraint`] et s'enregistre dans [`registry`].
//! Ajouter une contrainte = créer un type, l'ajouter au registre ; le reste de
//! l'application (édition manuelle, vérification des résultats générés, écran de
//! validation) l'utilise automatiquement.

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
    /// Cours par classe, triés par (jour, début).
    pub by_class: BTreeMap<u32, Vec<&'a Lesson>>,
}

impl<'a> Context<'a> {
    pub fn new(project: &'a Project) -> Context<'a> {
        let subjects = project.subjects.iter().map(|s| (s.id, s)).collect();
        let classes = project.classes.iter().map(|c| (c.id, c)).collect();
        let teachers = project.teachers.iter().map(|t| (t.id, t)).collect();
        let mut by_class: BTreeMap<u32, Vec<&Lesson>> = BTreeMap::new();
        for c in &project.classes {
            by_class.insert(c.id, vec![]);
        }
        for l in &project.lessons {
            by_class.entry(l.class_id).or_default().push(l);
        }
        for v in by_class.values_mut() {
            v.sort_by_key(|l| (l.day, l.start, l.id));
        }
        Context { project, subjects, classes, teachers, by_class }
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

    /// Cours d'une classe actifs un jour donné d'une semaine donnée.
    pub fn day_lessons(&self, class_id: u32, day: u8, week: Week) -> Vec<&'a Lesson> {
        self.by_class
            .get(&class_id)
            .map(|v| v.iter().copied().filter(|l| l.day == day && l.weeks.includes(week)).collect())
            .unwrap_or_default()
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
    ]
}

pub fn describe() -> Vec<ConstraintInfo> {
    registry().iter().map(|c| ConstraintInfo { id: c.id(), label: c.label(), kind: c.kind() }).collect()
}
