//! Modèle métier d'un projet d'établissement.
//!
//! Conventions :
//! - toutes les heures et durées sont en minutes entières ;
//! - les volumes horaires des matières sont des **moyennes hebdomadaires** :
//!   le volume attendu sur le cycle de deux semaines vaut le double ;
//! - les identifiants (classes, matières, cours) sont des entiers propres au projet.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::time::Minutes;

/// Niveau de collège.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    #[serde(rename = "6e")]
    Sixieme,
    #[serde(rename = "5e")]
    Cinquieme,
    #[serde(rename = "4e")]
    Quatrieme,
    #[serde(rename = "3e")]
    Troisieme,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Sixieme, Level::Cinquieme, Level::Quatrieme, Level::Troisieme];

    pub fn label(self) -> &'static str {
        match self {
            Level::Sixieme => "6e",
            Level::Cinquieme => "5e",
            Level::Quatrieme => "4e",
            Level::Troisieme => "3e",
        }
    }

    /// Préfixe utilisé pour nommer les classes (6A, 5B…).
    pub fn prefix(self) -> &'static str {
        match self {
            Level::Sixieme => "6",
            Level::Cinquieme => "5",
            Level::Quatrieme => "4",
            Level::Troisieme => "3",
        }
    }

    pub fn from_label(s: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.label() == s)
    }
}

/// Semaine du cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Week {
    Even,
    Odd,
}

impl Week {
    pub const ALL: [Week; 2] = [Week::Even, Week::Odd];

    pub fn index(self) -> usize {
        match self {
            Week::Even => 0,
            Week::Odd => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Week::Even => "semaine paire",
            Week::Odd => "semaine impaire",
        }
    }
}

/// Occurrence d'un cours dans le cycle de deux semaines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeekPattern {
    /// Toutes les semaines (même jour, même horaire en semaine paire et impaire).
    Both,
    /// Uniquement en semaine paire.
    Even,
    /// Uniquement en semaine impaire.
    Odd,
}

impl WeekPattern {
    pub fn includes(self, w: Week) -> bool {
        matches!((self, w), (WeekPattern::Both, _) | (WeekPattern::Even, Week::Even) | (WeekPattern::Odd, Week::Odd))
    }

    pub fn weeks(self) -> &'static [Week] {
        match self {
            WeekPattern::Both => &[Week::Even, Week::Odd],
            WeekPattern::Even => &[Week::Even],
            WeekPattern::Odd => &[Week::Odd],
        }
    }

    /// Nombre de semaines du cycle concernées (2 pour « toutes les semaines »).
    pub fn multiplicity(self) -> u32 {
        self.weeks().len() as u32
    }

    pub fn intersects(self, other: WeekPattern) -> bool {
        Week::ALL.iter().any(|&w| self.includes(w) && other.includes(w))
    }

    pub fn label(self) -> &'static str {
        match self {
            WeekPattern::Both => "toutes les semaines",
            WeekPattern::Even => "semaine paire uniquement",
            WeekPattern::Odd => "semaine impaire uniquement",
        }
    }
}

/// Configuration d'un jour de la semaine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayConfig {
    /// 0 = lundi … 5 = samedi.
    pub day: u8,
    pub enabled: bool,
    /// Ouverture (minutes depuis minuit).
    pub start: Minutes,
    /// Fermeture (minutes depuis minuit). Un cours peut se terminer exactement à cette heure.
    pub end: Minutes,
    /// Début des créneaux (au pas de la grille) fermés ce jour-là.
    #[serde(default)]
    pub closed_slots: Vec<Minutes>,
}

impl DayConfig {
    /// Le créneau de grille commençant à `t` est-il ouvert ?
    pub fn slot_open(&self, t: Minutes, step: Minutes) -> bool {
        self.enabled && t >= self.start && t + step <= self.end && !self.closed_slots.contains(&t)
    }
}

/// Paramètres de la pause du midi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LunchSettings {
    /// Durée minimale continue de la pause.
    pub min_duration: Minutes,
    /// Début de la fenêtre dans laquelle la pause doit être entièrement comprise.
    pub window_start: Minutes,
    /// Fin de cette fenêtre.
    pub window_end: Minutes,
}

impl LunchSettings {
    /// Heure de séparation matin / après-midi : milieu de la fenêtre déjeuner.
    /// Un cours commençant avant cette heure est « du matin », un cours finissant
    /// après elle est « de l'après-midi ».
    pub fn midday(&self) -> Minutes {
        (self.window_start + self.window_end) / 2
    }
}

/// Paramètres de la génération automatique.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerationSettings {
    /// Limite de temps par défaut, en secondes.
    pub time_limit_seconds: u32,
}

/// Seuils des préférences (contraintes souples).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceSettings {
    /// Écart de charge toléré entre semaine paire et impaire avant avertissement.
    pub week_balance_tolerance: Minutes,
}

/// Paramètres de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Pas de la grille (30 minutes en V1).
    pub grid_step: Minutes,
    pub days: Vec<DayConfig>,
    pub lunch: LunchSettings,
    pub generation: GenerationSettings,
    pub preferences: PreferenceSettings,
}

impl Settings {
    pub fn day(&self, day: u8) -> Option<&DayConfig> {
        self.days.iter().find(|d| d.day == day)
    }

    pub fn enabled_days(&self) -> impl Iterator<Item = &DayConfig> {
        self.days.iter().filter(|d| d.enabled)
    }
}

/// Règle de durée de séance pour une matière.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurationRule {
    pub minutes: Minutes,
    pub enabled: bool,
    /// Si non vide, la séance doit se terminer à l'une de ces heures.
    #[serde(default)]
    pub allowed_ends: Vec<Minutes>,
}

impl DurationRule {
    pub fn allows_end(&self, end: Minutes) -> bool {
        self.allowed_ends.is_empty() || self.allowed_ends.contains(&end)
    }
}

/// Matière ou accompagnement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub id: u32,
    pub name: String,
    pub short_name: String,
    /// Couleur d'affichage, format « #rrggbb ».
    pub color: String,
    /// Volume hebdomadaire moyen par niveau (absent = non enseignée à ce niveau).
    #[serde(default)]
    pub volumes: BTreeMap<Level, Minutes>,
    pub durations: Vec<DurationRule>,
}

impl Subject {
    pub fn rule(&self, minutes: Minutes) -> Option<&DurationRule> {
        self.durations.iter().find(|r| r.minutes == minutes && r.enabled)
    }

    pub fn enabled_rules(&self) -> impl Iterator<Item = &DurationRule> {
        self.durations.iter().filter(|r| r.enabled)
    }
}

/// Classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Class {
    pub id: u32,
    pub name: String,
    pub level: Level,
    /// Surcharges de volume hebdomadaire par matière pour cette classe (0 = non enseignée).
    #[serde(default)]
    pub overrides: BTreeMap<u32, Minutes>,
}

/// Cours placé dans l'emploi du temps d'une classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    pub id: u32,
    pub class_id: u32,
    pub subject_id: u32,
    /// 0 = lundi.
    pub day: u8,
    pub start: Minutes,
    pub duration: Minutes,
    pub weeks: WeekPattern,
    #[serde(default)]
    pub locked: bool,
}

impl Lesson {
    pub fn end(&self) -> Minutes {
        self.start + self.duration
    }

    /// Même classe, même jour, horaires qui se chevauchent et au moins une semaine commune.
    pub fn conflicts_with(&self, other: &Lesson) -> bool {
        self.class_id == other.class_id
            && self.day == other.day
            && self.weeks.intersects(other.weeks)
            && crate::time::overlaps(self.start, self.end(), other.start, other.end())
    }
}

/// Projet d'établissement complet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub school_year: String,
    pub settings: Settings,
    pub subjects: Vec<Subject>,
    pub classes: Vec<Class>,
    pub lessons: Vec<Lesson>,
    /// Prochain identifiant libre (classes, matières, cours).
    pub next_id: u32,
}

impl Project {
    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Recalcule `next_id` pour qu'il soit supérieur à tous les identifiants existants.
    pub fn normalize_next_id(&mut self) {
        let max = self
            .subjects
            .iter()
            .map(|s| s.id)
            .chain(self.classes.iter().map(|c| c.id))
            .chain(self.lessons.iter().map(|l| l.id))
            .max()
            .unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
    }

    pub fn class(&self, id: u32) -> Option<&Class> {
        self.classes.iter().find(|c| c.id == id)
    }

    pub fn subject(&self, id: u32) -> Option<&Subject> {
        self.subjects.iter().find(|s| s.id == id)
    }

    pub fn lesson(&self, id: u32) -> Option<&Lesson> {
        self.lessons.iter().find(|l| l.id == id)
    }

    pub fn lessons_of_class(&self, class_id: u32) -> impl Iterator<Item = &Lesson> {
        self.lessons.iter().filter(move |l| l.class_id == class_id)
    }

    /// Volume hebdomadaire moyen attendu pour une classe et une matière.
    pub fn weekly_expected(&self, class: &Class, subject: &Subject) -> Minutes {
        if let Some(&m) = class.overrides.get(&subject.id) {
            return m;
        }
        subject.volumes.get(&class.level).copied().unwrap_or(0)
    }

    /// Volume attendu sur le cycle de deux semaines.
    pub fn cycle_expected(&self, class: &Class, subject: &Subject) -> Minutes {
        2 * self.weekly_expected(class, subject)
    }
}
