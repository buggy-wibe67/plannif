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
    /// Paramètres de répartition des services (parcours simplifié).
    #[serde(default)]
    pub staffing: StaffingSettings,
}

/// Plage de service visée par la répartition automatique (parcours simplifié) : ce sont
/// des **paramètres de planification** de ce produit (18h minimum, jusqu'à 21h avec les
/// heures supplémentaires), pas une règle statutaire. Une plage non atteinte est une
/// alerte de préparation, jamais un conflit d'emploi du temps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffingSettings {
    /// Service hebdomadaire minimal visé (moyenne sur le cycle).
    pub min_weekly: Minutes,
    /// Service hebdomadaire maximal (heures supplémentaires comprises).
    pub max_weekly: Minutes,
}

impl Default for StaffingSettings {
    fn default() -> Self {
        StaffingSettings { min_weekly: 18 * 60, max_weekly: 21 * 60 }
    }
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
    /// Matières dont l'affectation est fixée à la main : un recalcul de la répartition ne
    /// la modifie jamais.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed_assignments: Vec<u32>,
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
    /// Souhait de répartition : nombre de classes par niveau (ex. 2 sixièmes et
    /// 2 quatrièmes). Utilisé par le recalcul ; distinct des affectations fixées.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub level_wishes: BTreeMap<Level, u32>,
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

// ------------------------------------------------------------------ groupes (V2.3)

/// Population élémentaire d'une classe (V2.3) : partie **disjointe** des élèves d'une
/// classe, sans données nominatives. Les populations d'une classe forment une partition
/// de la classe : deux populations différentes n'ont aucun élève commun, et la classe
/// entière est la réunion de ses populations.
///
/// Une classe sans population déclarée est **non découpée** : elle forme à elle seule
/// une population, identifiée par l'identifiant de la classe (les identifiants étant
/// uniques dans le projet, il n'y a pas de confusion possible). C'est le cas de toutes
/// les classes des projets antérieurs à la V2.3.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Population {
    pub id: u32,
    pub class_id: u32,
    pub name: String,
    /// Effectif ; inconnu si absent (jamais assimilé à zéro).
    #[serde(default)]
    pub headcount: Option<u32>,
}

/// Enseignement d'un groupe : volume, professeur, salles autorisées.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupTeaching {
    /// Volume hebdomadaire moyen reçu par chaque élève du groupe.
    pub weekly: Minutes,
    #[serde(default)]
    pub teacher_id: Option<u32>,
    /// Salles autorisées (vide = pas de restriction propre).
    #[serde(default)]
    pub allowed_rooms: Vec<u32>,
}

/// Groupe d'élèves (V2.3) : réunion de populations élémentaires, d'une ou de plusieurs
/// classes. Deux groupes partagent des élèves si et seulement si leurs populations se
/// recoupent (jamais déduit des noms). La composition d'un groupe n'impose aucun
/// alignement horaire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub short_name: String,
    /// Clés de population : identifiant d'une population, ou identifiant d'une classe non
    /// découpée (toute la classe).
    pub population_ids: Vec<u32>,
    /// Enseignements du groupe : matière -> volume, professeur, salles.
    #[serde(default)]
    pub teachings: BTreeMap<u32, GroupTeaching>,
}

/// Public d'un cours ou d'un enseignement : une classe entière ou un groupe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Audience {
    Class(u32),
    Group(u32),
}

/// Enseignement : un public et une matière.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TeachingRef {
    pub audience: Audience,
    pub subject_id: u32,
}

/// Alignement (V2.3) : des séances de plusieurs enseignements qui doivent avoir le même
/// jour, la même heure de début, la même durée et les mêmes semaines (barrette,
/// dédoublement). Chacune des `sessions` séances alignées comprend exactement un cours de
/// chaque enseignement membre. Les publics des membres doivent être disjoints et leurs
/// professeurs distincts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alignment {
    pub id: u32,
    pub name: String,
    pub members: Vec<TeachingRef>,
    pub duration: Minutes,
    pub weeks: WeekPattern,
    /// Nombre de séances alignées sur le cycle (une séance « toutes les semaines » compte
    /// une fois mais occupe les deux semaines).
    pub sessions: u32,
}

impl Alignment {
    /// Volume de chaque membre consommé par l'alignement sur le cycle.
    pub fn cycle_minutes(&self) -> Minutes {
        self.sessions * self.duration * self.weeks.multiplicity()
    }
}

/// Plage horaire d'un jour (début inclus, fin exclue).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TimeRange {
    pub day: u8,
    pub start: Minutes,
    pub end: Minutes,
}

/// Règles particulières d'un enseignement (classe ou groupe, matière) : elles ne
/// concernent que lui, jamais toute la matière ni la disponibilité du professeur, et
/// s'ajoutent à toutes les autres contraintes (élèves, professeurs, salles, fermetures).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeachingRule {
    pub teaching: TeachingRef,
    /// Semaines du cours : toutes, paires ou impaires (absent = libre).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weeks: Option<WeekPattern>,
    /// Organisation des séances : durées des séances d'une semaine où le cours a lieu
    /// (ex. [120] = un seul bloc de 2h ; [60, 60] = deux séances d'1h). Vide = libre
    /// selon les durées autorisées de la matière. Une durée indiquée ici vaut pour cet
    /// enseignement seulement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<Minutes>,
    /// Créneaux autorisés : chaque séance doit tenir entièrement dans l'une de ces plages
    /// (vide = pas de restriction propre).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<TimeRange>,
    /// Horaire fixé (jour et début) pour l'unique séance : respecté à chaque génération.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<SlotPos>,
}

impl TeachingRule {
    /// Occurrence des séances (« toutes les semaines » si une organisation est imposée
    /// sans semaines précisées).
    pub fn pattern(&self) -> Option<WeekPattern> {
        self.weeks.or(if self.sessions.is_empty() && self.fixed.is_none() { None } else { Some(WeekPattern::Both) })
    }

    /// La position est-elle compatible avec les créneaux autorisés et l'horaire fixé ?
    pub fn position_ok(&self, day: u8, start: Minutes, duration: Minutes) -> bool {
        if let Some(f) = self.fixed {
            if f.day != day || f.start != start {
                return false;
            }
        }
        self.allowed.is_empty() || self.allowed.iter().any(|r| r.day == day && start >= r.start && start + duration <= r.end)
    }

    pub fn is_empty(&self) -> bool {
        self.weeks.is_none() && self.sessions.is_empty() && self.allowed.is_empty() && self.fixed.is_none()
    }
}

/// Cours placé dans l'emploi du temps d'une classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    pub id: u32,
    /// Classe du cours. Pour un cours de groupe : première classe du groupe (classe de
    /// rattachement, pour l'affichage) ; le public réel est donné par `group_id`.
    pub class_id: u32,
    /// Groupe (V2.3) : absent = classe entière.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<u32>,
    /// Alignement auquel appartient la séance (V2.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_id: Option<u32>,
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

    /// Même jour, horaires qui se chevauchent et au moins une semaine commune (sans
    /// considération de public ni de ressource).
    pub fn overlaps_in_time(&self, other: &Lesson) -> bool {
        self.day == other.day
            && self.weeks.intersects(other.weeks)
            && crate::time::overlaps(self.start, self.end(), other.start, other.end())
    }

    pub fn audience(&self) -> Audience {
        match self.group_id {
            Some(g) => Audience::Group(g),
            None => Audience::Class(self.class_id),
        }
    }

    pub fn teaching(&self) -> TeachingRef {
        TeachingRef { audience: self.audience(), subject_id: self.subject_id }
    }

    /// Position d'une séance alignée : les cours d'une même séance alignée partagent
    /// l'alignement, le jour, le début, la durée et l'occurrence.
    pub fn align_slot(&self) -> Option<(u32, u8, Minutes, Minutes, WeekPattern)> {
        self.align_id.map(|a| (a, self.day, self.start, self.duration, self.weeks))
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
    /// Populations élémentaires des classes découpées (V2.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub populations: Vec<Population>,
    /// Groupes d'élèves (V2.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// Alignements de séances (V2.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alignments: Vec<Alignment>,
    /// Règles particulières d'enseignements (durées, semaines, horaires).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teaching_rules: Vec<TeachingRule>,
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
            .chain(self.populations.iter().map(|p| p.id))
            .chain(self.groups.iter().map(|g| g.id))
            .chain(self.alignments.iter().map(|a| a.id))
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
        self.compatible_rooms_for(Audience::Class(class_id), subject_id)
    }

    /// Salles autorisées pour un enseignement (public, matière).
    pub fn compatible_rooms_for(&self, audience: Audience, subject_id: u32) -> Vec<&Room> {
        let kinds = self.subject(subject_id).map(|s| s.room_kinds.clone()).unwrap_or_default();
        let only: Option<Vec<u32>> = match audience {
            Audience::Class(c) => self.class(c).and_then(|c| c.allowed_rooms.get(&subject_id)).cloned(),
            Audience::Group(g) => self.group(g).and_then(|g| g.teachings.get(&subject_id)).map(|t| t.allowed_rooms.clone()),
        }
        .filter(|v| !v.is_empty());
        self.rooms
            .iter()
            .filter(|r| r.active && (kinds.is_empty() || kinds.contains(&r.kind)) && only.as_ref().is_none_or(|v| v.contains(&r.id)))
            .collect()
    }

    /// Salles compatibles et assez grandes (capacité bloquante seulement si effectif et
    /// capacité sont connus).
    pub fn fitting_rooms(&self, audience: Audience, subject_id: u32) -> Vec<&Room> {
        let n = self.audience_headcount(audience);
        self.compatible_rooms_for(audience, subject_id)
            .into_iter()
            .filter(|r| !matches!((r.capacity, n), (Some(cap), Some(n)) if n > cap))
            .collect()
    }

    /// Salle attitrée du professeur de cet enseignement, si elle convient (active, du
    /// type requis, autorisée pour la classe, de capacité suffisante). Une salle
    /// attitrée incompatible n'est jamais visée : les contraintes priment.
    pub fn home_room_for(&self, class_id: u32, subject_id: u32) -> Option<u32> {
        self.home_room_for_audience(Audience::Class(class_id), subject_id)
    }

    pub fn home_room_for_audience(&self, audience: Audience, subject_id: u32) -> Option<u32> {
        let home = self.teaching_teacher(audience, subject_id).and_then(|t| self.teacher(t)).and_then(|t| t.home_room)?;
        self.fitting_rooms(audience, subject_id).into_iter().find(|r| r.id == home).map(|r| r.id)
    }

    pub fn teacher(&self, id: u32) -> Option<&Teacher> {
        self.teachers.iter().find(|t| t.id == id)
    }

    /// Professeur affecté à l'enseignement d'une matière dans une classe.
    pub fn assigned_teacher(&self, class_id: u32, subject_id: u32) -> Option<u32> {
        self.class(class_id).and_then(|c| c.assignments.get(&subject_id).copied())
    }

    /// Professeur d'un enseignement (classe entière : affectation de la classe ; groupe :
    /// professeur de l'enseignement du groupe).
    pub fn teaching_teacher(&self, audience: Audience, subject_id: u32) -> Option<u32> {
        match audience {
            Audience::Class(c) => self.assigned_teacher(c, subject_id),
            Audience::Group(g) => self.group(g).and_then(|g| g.teachings.get(&subject_id)).and_then(|t| t.teacher_id),
        }
    }

    /// Professeur d'un cours (déduit de l'affectation de son enseignement).
    pub fn lesson_teacher(&self, lesson: &Lesson) -> Option<u32> {
        self.teaching_teacher(lesson.audience(), lesson.subject_id)
    }

    // -------------------------------------------------------------- populations, groupes

    /// Règle particulière d'un enseignement.
    pub fn teaching_rule(&self, t: TeachingRef) -> Option<&TeachingRule> {
        self.teaching_rules.iter().find(|r| r.teaching == t)
    }

    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn alignment(&self, id: u32) -> Option<&Alignment> {
        self.alignments.iter().find(|a| a.id == id)
    }

    pub fn population(&self, id: u32) -> Option<&Population> {
        self.populations.iter().find(|p| p.id == id)
    }

    /// Populations élémentaires d'une classe (clés) : ses populations déclarées, ou la
    /// classe elle-même si elle n'est pas découpée.
    pub fn class_pops(&self, class_id: u32) -> Vec<u32> {
        let v: Vec<u32> = self.populations.iter().filter(|p| p.class_id == class_id).map(|p| p.id).collect();
        if v.is_empty() {
            vec![class_id]
        } else {
            v
        }
    }

    pub fn is_divided(&self, class_id: u32) -> bool {
        self.populations.iter().any(|p| p.class_id == class_id)
    }

    /// Toutes les populations élémentaires, dans l'ordre des classes.
    pub fn all_pops(&self) -> Vec<u32> {
        self.classes.iter().flat_map(|c| self.class_pops(c.id)).collect()
    }

    /// Classe d'une population (clé).
    pub fn pop_class(&self, key: u32) -> Option<u32> {
        match self.population(key) {
            Some(p) => Some(p.class_id),
            None => self.class(key).filter(|c| !self.is_divided(c.id)).map(|c| c.id),
        }
    }

    pub fn pop_name(&self, key: u32) -> String {
        match self.population(key) {
            Some(p) => p.name.clone(),
            None => self.class(key).map(|c| c.name.clone()).unwrap_or_else(|| format!("#{key}")),
        }
    }

    pub fn pop_headcount(&self, key: u32) -> Option<u32> {
        match self.population(key) {
            Some(p) => p.headcount,
            None => self.class(key).and_then(|c| c.headcount),
        }
    }

    /// Développe des clés de population : une classe découpée désigne toutes ses
    /// populations. Résultat trié, sans doublon ; les clés inconnues sont ignorées.
    pub fn expand_pops(&self, keys: &[u32]) -> Vec<u32> {
        let mut out = vec![];
        for &k in keys {
            if self.population(k).is_some() {
                out.push(k);
            } else if self.class(k).is_some() {
                out.extend(self.class_pops(k));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Populations d'un public.
    pub fn audience_pops(&self, a: Audience) -> Vec<u32> {
        match a {
            Audience::Class(c) => {
                let mut v = self.class_pops(c);
                v.sort_unstable();
                v
            }
            Audience::Group(g) => self.group(g).map(|g| self.expand_pops(&g.population_ids)).unwrap_or_default(),
        }
    }

    pub fn lesson_pops(&self, l: &Lesson) -> Vec<u32> {
        self.audience_pops(l.audience())
    }

    /// Classes d'origine d'un public, dans l'ordre des classes du projet.
    pub fn audience_classes(&self, a: Audience) -> Vec<u32> {
        match a {
            Audience::Class(c) => vec![c],
            Audience::Group(_) => {
                let pops = self.audience_pops(a);
                self.classes.iter().map(|c| c.id).filter(|&c| pops.iter().any(|&p| self.pop_class(p) == Some(c))).collect()
            }
        }
    }

    /// Classes concernées par un cours (une seule pour une classe entière).
    pub fn lesson_classes(&self, l: &Lesson) -> Vec<u32> {
        self.audience_classes(l.audience())
    }

    /// Effectif d'un public : connu seulement si toutes ses populations le sont (une
    /// classe entière peut aussi avoir un effectif saisi directement). Jamais 0 par défaut,
    /// et chaque population n'est comptée qu'une fois.
    pub fn audience_headcount(&self, a: Audience) -> Option<u32> {
        if let Audience::Class(c) = a {
            if let Some(n) = self.class(c).and_then(|c| c.headcount) {
                return Some(n);
            }
        }
        let pops = self.audience_pops(a);
        if pops.is_empty() {
            return None;
        }
        pops.iter().map(|&p| self.pop_headcount(p)).sum()
    }

    pub fn audience_name(&self, a: Audience) -> String {
        match a {
            Audience::Class(c) => self.class(c).map(|c| c.name.clone()).unwrap_or_else(|| format!("#{c}")),
            Audience::Group(g) => self.group(g).map(|g| g.name.clone()).unwrap_or_else(|| format!("groupe #{g}")),
        }
    }

    /// Classe de rattachement d'un public (première classe d'origine).
    pub fn audience_main_class(&self, a: Audience) -> Option<u32> {
        self.audience_classes(a).first().copied()
    }

    /// Volume hebdomadaire moyen d'un enseignement.
    pub fn teaching_weekly(&self, a: Audience, subject_id: u32) -> Minutes {
        match a {
            Audience::Class(c) => match (self.class(c), self.subject(subject_id)) {
                (Some(c), Some(s)) => self.weekly_expected(c, s),
                _ => 0,
            },
            Audience::Group(g) => self.group(g).and_then(|g| g.teachings.get(&subject_id)).map(|t| t.weekly).unwrap_or(0),
        }
    }

    /// Enseignements du projet ayant un volume : classes entières puis groupes.
    pub fn teachings(&self) -> Vec<TeachingRef> {
        let mut out = vec![];
        for c in &self.classes {
            for s in &self.subjects {
                if self.weekly_expected(c, s) > 0 {
                    out.push(TeachingRef { audience: Audience::Class(c.id), subject_id: s.id });
                }
            }
        }
        for g in &self.groups {
            for (&sid, t) in &g.teachings {
                if t.weekly > 0 && self.subject(sid).is_some() {
                    out.push(TeachingRef { audience: Audience::Group(g.id), subject_id: sid });
                }
            }
        }
        out
    }

    /// Enseignements d'un ensemble de classes (publics dont au moins une classe d'origine
    /// est dans l'ensemble).
    pub fn teachings_of_classes(&self, classes: &[u32]) -> Vec<TeachingRef> {
        self.teachings().into_iter().filter(|t| self.audience_classes(t.audience).iter().any(|c| classes.contains(c))).collect()
    }

    /// Volume consommé par les alignements dans un enseignement (cycle).
    pub fn aligned_minutes(&self, t: TeachingRef) -> Minutes {
        self.alignments.iter().filter(|a| a.members.contains(&t)).map(|a| a.cycle_minutes()).sum()
    }

    /// Met à jour la classe de rattachement des cours de groupe (après une modification
    /// de la composition d'un groupe).
    pub fn normalize_group_lessons(&mut self) {
        let mains: BTreeMap<u32, u32> =
            self.groups.iter().filter_map(|g| self.audience_main_class(Audience::Group(g.id)).map(|c| (g.id, c))).collect();
        for l in self.lessons.iter_mut() {
            if let Some(c) = l.group_id.and_then(|g| mains.get(&g)) {
                l.class_id = *c;
            }
        }
    }

    /// Séances alignées d'un alignement : cours regroupés par position (jour, début,
    /// durée, occurrence), dans l'ordre chronologique.
    pub fn alignment_instances(&self, align_id: u32) -> Vec<Vec<&Lesson>> {
        let mut map: BTreeMap<(u8, Minutes, Minutes, WeekPattern), Vec<&Lesson>> = BTreeMap::new();
        for l in self.lessons.iter().filter(|l| l.align_id == Some(align_id)) {
            map.entry((l.day, l.start, l.duration, l.weeks)).or_default().push(l);
        }
        map.into_values().collect()
    }

    /// Cours de la même séance alignée (le cours lui-même compris).
    pub fn aligned_with(&self, l: &Lesson) -> Vec<&Lesson> {
        match l.align_slot() {
            None => vec![],
            Some(slot) => self.lessons.iter().filter(|x| x.align_slot() == Some(slot)).collect(),
        }
    }

    pub fn subject(&self, id: u32) -> Option<&Subject> {
        self.subjects.iter().find(|s| s.id == id)
    }

    pub fn lesson(&self, id: u32) -> Option<&Lesson> {
        self.lessons.iter().find(|l| l.id == id)
    }

    /// Cours de la classe entière (sans les cours de groupe).
    pub fn lessons_of_class(&self, class_id: u32) -> impl Iterator<Item = &Lesson> {
        self.lessons.iter().filter(move |l| l.class_id == class_id && l.group_id.is_none())
    }

    /// Cours suivis par au moins une population de la classe (classe entière et groupes).
    pub fn lessons_touching_class(&self, class_id: u32) -> Vec<&Lesson> {
        let pops = self.class_pops(class_id);
        self.lessons.iter().filter(|l| self.lesson_pops(l).iter().any(|p| pops.contains(p))).collect()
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
