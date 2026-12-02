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
    /// Poids des préférences utilisés par l'optimisation et le score de qualité
    /// (voir [`crate::metrics`]). Absent des projets antérieurs : valeurs par défaut.
    #[serde(default)]
    pub weights: PreferenceWeights,
}

/// Poids des préférences (entiers ≥ 0). Un poids nul désactive la préférence dans le
/// score ; les contraintes obligatoires ne sont jamais concernées.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreferenceWeights {
    /// Par demi-heure de trou dans la journée d'une classe.
    pub class_gaps: u32,
    /// Par demi-heure de trou dans la journée d'un professeur.
    pub teacher_gaps: u32,
    /// Par demi-heure d'étalement d'une journée peu chargée (classes et professeurs).
    pub spread_days: u32,
    /// Par demi-heure d'écart à une répartition équilibrée des heures entre les jours.
    pub day_balance: u32,
    /// Par séance supplémentaire d'une même matière le même jour.
    pub subject_spread: u32,
    /// Par séance de plus que le minimum nécessaire (fractionnement, ex. EPS en 1h).
    pub splits: u32,
    /// Par demi-heure d'écart entre semaine paire et impaire au-delà de la tolérance.
    pub week_balance: u32,
    /// Par séance placée hors de la salle attitrée du professeur alors que celle-ci
    /// était compatible (mode avec salles uniquement).
    #[serde(default = "default_home_room_weight")]
    pub home_room: u32,
}

fn default_home_room_weight() -> u32 {
    2
}

impl Default for PreferenceWeights {
    fn default() -> Self {
        PreferenceWeights {
            class_gaps: 6,
            teacher_gaps: 3,
            spread_days: 2,
            day_balance: 1,
            subject_spread: 4,
            splits: 3,
            week_balance: 2,
            home_room: 2,
        }
    }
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
    /// Règle de pause des professeurs (distincte de celle des élèves, désactivée par défaut).
    #[serde(default)]
    pub teacher_lunch: TeacherLunchSettings,
    /// Gestion des salles (V2.2). Désactivée pour les projets existants.
    #[serde(default)]
    pub rooms: RoomSettings,
}

/// Mode « avec salles » : chaque cours doit avoir une salle valide pour que le planning
/// soit complet. Désactivé (« sans salles ») par défaut et pour les anciens projets ;
/// les salles déjà affectées sont toujours contrôlées.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSettings {
    pub enabled: bool,
}

/// Type de salle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomKind {
    Ordinary,
    Science,
    Technology,
    Computer,
    Arts,
    Music,
    Sports,
    Other,
}

impl RoomKind {
    pub const ALL: [RoomKind; 8] = [
        RoomKind::Ordinary,
        RoomKind::Science,
        RoomKind::Technology,
        RoomKind::Computer,
        RoomKind::Arts,
        RoomKind::Music,
        RoomKind::Sports,
        RoomKind::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RoomKind::Ordinary => "ordinaire",
            RoomKind::Science => "sciences",
            RoomKind::Technology => "technologie",
            RoomKind::Computer => "informatique",
            RoomKind::Arts => "arts",
            RoomKind::Music => "musique",
            RoomKind::Sports => "installation sportive",
            RoomKind::Other => "autre",
        }
    }
}

/// Salle (V2.2). Une salle désactivée reste référencée par l'historique mais ne doit plus
/// recevoir de cours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    pub id: u32,
    pub name: String,
    pub short_name: String,
    pub kind: RoomKind,
    /// Capacité (places) ; inconnue si absente.
    #[serde(default)]
    pub capacity: Option<u32>,
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub unavailable_even: Vec<SlotPos>,
    #[serde(default)]
    pub unavailable_odd: Vec<SlotPos>,
}

fn yes() -> bool {
    true
}

impl Room {
    pub fn unavailable(&self, week: Week) -> &[SlotPos] {
        match week {
            Week::Even => &self.unavailable_even,
            Week::Odd => &self.unavailable_odd,
        }
    }

    pub fn is_available(&self, week: Week, day: u8, start: Minutes) -> bool {
        !self.unavailable(week).contains(&SlotPos { day, start })
    }
}

/// Pause déjeuner des professeurs : règle distincte de celle des élèves, **désactivée par
/// défaut**. Lorsqu'elle est activée, chaque journée de cours d'un professeur doit laisser
/// une plage libre d'au moins `min_duration` dans la fenêtre déjeuner des élèves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeacherLunchSettings {
    pub enabled: bool,
    pub min_duration: Minutes,
}

impl Default for TeacherLunchSettings {
    fn default() -> Self {
        TeacherLunchSettings { enabled: false, min_duration: 60 }
    }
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
    /// Types de salles compatibles (alternatives). Vide = tout type convient.
    #[serde(default)]
    pub room_kinds: Vec<RoomKind>,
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
    /// Affectations : matière -> professeur (un seul professeur par enseignement en V2).
    #[serde(default)]
    pub assignments: BTreeMap<u32, u32>,
    /// Effectif (élèves) ; inconnu si absent (jamais assimilé à zéro).
    #[serde(default)]
    pub headcount: Option<u32>,
    /// Salles autorisées pour un enseignement (matière -> salles). Absent ou vide = pas de
    /// restriction propre à la classe.
    #[serde(default)]
    pub allowed_rooms: BTreeMap<u32, Vec<u32>>,
}

/// Créneau de grille (début) d'un jour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SlotPos {
    pub day: u8,
    pub start: Minutes,
}

/// Professeur.
///
/// Les disponibilités sont décrites par les créneaux **indisponibles** de chaque semaine.
/// Un créneau indisponible les deux semaines correspond à « toutes les semaines » ; un
/// créneau indisponible dans une seule semaine est une exception paire ou impaire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Teacher {
    pub id: u32,
    pub name: String,
    pub short_name: String,
    /// Matières que le professeur peut enseigner.
    #[serde(default)]
    pub subject_ids: Vec<u32>,
    /// Objectif de service hebdomadaire (informatif).
    #[serde(default)]
    pub service_target: Option<Minutes>,
    #[serde(default)]
    pub unavailable_even: Vec<SlotPos>,
    #[serde(default)]
    pub unavailable_odd: Vec<SlotPos>,
    /// Salle attitrée (habituelle) : simple préférence, jamais une contrainte.
    /// Plusieurs professeurs peuvent partager la même salle attitrée.
    #[serde(default)]
    pub home_room: Option<u32>,
}

impl Teacher {
    pub fn unavailable(&self, week: Week) -> &[SlotPos] {
        match week {
            Week::Even => &self.unavailable_even,
            Week::Odd => &self.unavailable_odd,
        }
    }

    /// Le créneau de grille commençant à `start` est-il disponible cette semaine-là ?
    pub fn is_available(&self, week: Week, day: u8, start: Minutes) -> bool {
        !self.unavailable(week).contains(&SlotPos { day, start })
    }

    pub fn teaches(&self, subject_id: u32) -> bool {
        self.subject_ids.contains(&subject_id)
    }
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
    /// Position verrouillée (jour, horaire, occurrence).
    #[serde(default)]
    pub locked: bool,
    /// Salle du cours (au plus une).
    #[serde(default)]
    pub room_id: Option<u32>,
    /// Salle imposée : conservée par la génération. Distincte du verrouillage de position.
    #[serde(default)]
    pub room_fixed: bool,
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
    /// Professeurs (absents des projets V1 : liste vide).
    #[serde(default)]
    pub teachers: Vec<Teacher>,
    /// Salles (absentes des projets antérieurs à la V2.2 : liste vide).
    #[serde(default)]
    pub rooms: Vec<Room>,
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
            .chain(self.teachers.iter().map(|t| t.id))
            .chain(self.rooms.iter().map(|r| r.id))
            .max()
            .unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
    }

    pub fn class(&self, id: u32) -> Option<&Class> {
        self.classes.iter().find(|c| c.id == id)
    }

    pub fn room(&self, id: u32) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }

    /// Salles autorisées pour l'enseignement (classe, matière) : actives, de type compatible
    /// et dans la liste propre à la classe si elle existe.
    pub fn compatible_rooms(&self, class_id: u32, subject_id: u32) -> Vec<&Room> {
        let kinds = self.subject(subject_id).map(|s| s.room_kinds.clone()).unwrap_or_default();
        let only = self.class(class_id).and_then(|c| c.allowed_rooms.get(&subject_id)).filter(|v| !v.is_empty());
        self.rooms
            .iter()
            .filter(|r| r.active && (kinds.is_empty() || kinds.contains(&r.kind)) && only.is_none_or(|v| v.contains(&r.id)))
            .collect()
    }

    /// Salle attitrée du professeur de cet enseignement, si elle convient (active, du
    /// type requis, autorisée pour la classe, de capacité suffisante). Une salle
    /// attitrée incompatible n'est jamais visée : les contraintes priment.
    pub fn home_room_for(&self, class_id: u32, subject_id: u32) -> Option<u32> {
        let home = self.assigned_teacher(class_id, subject_id).and_then(|t| self.teacher(t)).and_then(|t| t.home_room)?;
        let headcount = self.class(class_id).and_then(|c| c.headcount);
        self.compatible_rooms(class_id, subject_id)
            .into_iter()
            .find(|r| r.id == home && !matches!((r.capacity, headcount), (Some(cap), Some(n)) if n > cap))
            .map(|r| r.id)
    }

    pub fn teacher(&self, id: u32) -> Option<&Teacher> {
        self.teachers.iter().find(|t| t.id == id)
    }

    /// Professeur affecté à l'enseignement d'une matière dans une classe.
    pub fn assigned_teacher(&self, class_id: u32, subject_id: u32) -> Option<u32> {
        self.class(class_id).and_then(|c| c.assignments.get(&subject_id).copied())
    }

    /// Professeur d'un cours (déduit de l'affectation de sa classe et de sa matière).
    pub fn lesson_teacher(&self, lesson: &Lesson) -> Option<u32> {
        self.assigned_teacher(lesson.class_id, lesson.subject_id)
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

/// Mode de génération.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationMode {
    /// Répartition des classes seules, comme en V1 : les professeurs sont ignorés.
    #[default]
    ClassesOnly,
    /// Génération coordonnée avec les contraintes des professeurs entre toutes les classes.
    WithTeachers,
}
