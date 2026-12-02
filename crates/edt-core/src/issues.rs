//! Problèmes détectés par la validation, les contrôles préalables et l'édition.

use serde::{Deserialize, Serialize};

use crate::model::Week;
use crate::time::Minutes;

/// Gravité d'un problème.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Contrainte obligatoire violée : le planning est invalide.
    Error,
    /// Planning incomplet (heures restantes à placer) : enregistrable, mais incomplet.
    Incomplete,
    /// Préférence non satisfaite : n'invalide jamais le planning.
    Warning,
}

/// Créneau concerné par un problème.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SlotRef {
    pub day: u8,
    pub start: Minutes,
    pub end: Minutes,
    /// Semaine concernée, ou `None` si les deux.
    pub week: Option<Week>,
}

/// Problème détecté, avec un code stable et une explication en français.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    /// Code stable (ex. « CHEVAUCHEMENT »), utilisable par l'interface et les tests.
    pub code: String,
    pub severity: Severity,
    pub message: String,
    #[serde(default)]
    pub class_ids: Vec<u32>,
    #[serde(default)]
    pub lesson_ids: Vec<u32>,
    #[serde(default)]
    pub subject_ids: Vec<u32>,
    #[serde(default)]
    pub teacher_ids: Vec<u32>,
    /// Salles concernées (V2.2).
    #[serde(default)]
    pub room_ids: Vec<u32>,
    #[serde(default)]
    pub slots: Vec<SlotRef>,
    /// Pénalité de préférence (0 pour les contraintes obligatoires).
    #[serde(default)]
    pub penalty: u32,
}

impl Issue {
    pub fn new(code: &str, severity: Severity, message: impl Into<String>) -> Issue {
        Issue {
            code: code.to_string(),
            severity,
            message: message.into(),
            class_ids: vec![],
            lesson_ids: vec![],
            subject_ids: vec![],
            teacher_ids: vec![],
            room_ids: vec![],
            slots: vec![],
            penalty: 0,
        }
    }

    pub fn error(code: &str, message: impl Into<String>) -> Issue {
        Issue::new(code, Severity::Error, message)
    }

    pub fn class(mut self, id: u32) -> Self {
        if !self.class_ids.contains(&id) {
            self.class_ids.push(id);
        }
        self
    }

    pub fn classes(mut self, ids: impl IntoIterator<Item = u32>) -> Self {
        for id in ids {
            self = self.class(id);
        }
        self
    }

    pub fn lessons(mut self, ids: impl IntoIterator<Item = u32>) -> Self {
        for id in ids {
            if !self.lesson_ids.contains(&id) {
                self.lesson_ids.push(id);
            }
        }
        self.lesson_ids.sort_unstable();
        self
    }

    pub fn subject(mut self, id: u32) -> Self {
        if !self.subject_ids.contains(&id) {
            self.subject_ids.push(id);
        }
        self
    }

    pub fn teacher(mut self, id: u32) -> Self {
        if !self.teacher_ids.contains(&id) {
            self.teacher_ids.push(id);
        }
        self
    }

    pub fn room(mut self, id: u32) -> Self {
        if !self.room_ids.contains(&id) {
            self.room_ids.push(id);
        }
        self
    }

    pub fn slot(mut self, day: u8, start: Minutes, end: Minutes, week: Option<Week>) -> Self {
        self.slots.push(SlotRef { day, start, end, week });
        self
    }

    pub fn with_penalty(mut self, p: u32) -> Self {
        self.penalty = p;
        self
    }

    /// Clé d'identité utilisée pour comparer deux validations (avant / après une modification).
    pub fn key(&self) -> String {
        let mut classes = self.class_ids.clone();
        classes.sort_unstable();
        format!("{}|{:?}|{:?}|{:?}|{:?}|{:?}", self.code, classes, self.teacher_ids, self.lesson_ids, self.subject_ids, self.slots)
    }
}

/// Codes stables des problèmes.
pub mod codes {
    // Contraintes obligatoires
    pub const REFERENCE_INVALIDE: &str = "REFERENCE_INVALIDE";
    pub const HORS_GRILLE: &str = "HORS_GRILLE";
    pub const JOUR_FERME: &str = "JOUR_FERME";
    pub const HORS_HORAIRES: &str = "HORS_HORAIRES";
    pub const CRENEAU_FERME: &str = "CRENEAU_FERME";
    pub const DUREE_NON_AUTORISEE: &str = "DUREE_NON_AUTORISEE";
    pub const FIN_DE_SEANCE_NON_AUTORISEE: &str = "FIN_DE_SEANCE_NON_AUTORISEE";
    pub const CHEVAUCHEMENT: &str = "CHEVAUCHEMENT";
    pub const PAUSE_DEJEUNER: &str = "PAUSE_DEJEUNER";
    pub const VOLUME_DEPASSE: &str = "VOLUME_DEPASSE";
    pub const VERROU_NON_RESPECTE: &str = "VERROU_NON_RESPECTE";
    // Professeurs (V2)
    pub const AFFECTATION_INCOMPATIBLE: &str = "AFFECTATION_INCOMPATIBLE";
    pub const PROF_CHEVAUCHEMENT: &str = "PROF_CHEVAUCHEMENT";
    pub const PROF_INDISPONIBLE: &str = "PROF_INDISPONIBLE";
    pub const PROF_PAUSE_DEJEUNER: &str = "PROF_PAUSE_DEJEUNER";
    pub const AFFECTATION_MANQUANTE: &str = "AFFECTATION_MANQUANTE";
    pub const CAPACITE_PROFESSEUR: &str = "CAPACITE_PROFESSEUR";
    pub const PROF_AUCUN_CRENEAU: &str = "PROF_AUCUN_CRENEAU";
    pub const SERVICE_ECART: &str = "SERVICE_ECART";
    // Salles (V2.2)
    pub const SALLE_INCONNUE: &str = "SALLE_INCONNUE";
    pub const SALLE_INACTIVE: &str = "SALLE_INACTIVE";
    pub const SALLE_CHEVAUCHEMENT: &str = "SALLE_CHEVAUCHEMENT";
    pub const SALLE_INDISPONIBLE: &str = "SALLE_INDISPONIBLE";
    pub const SALLE_TYPE_INCOMPATIBLE: &str = "SALLE_TYPE_INCOMPATIBLE";
    pub const SALLE_NON_AUTORISEE: &str = "SALLE_NON_AUTORISEE";
    pub const SALLE_CAPACITE: &str = "SALLE_CAPACITE";
    pub const SALLE_MANQUANTE: &str = "SALLE_MANQUANTE";
    pub const SALLE_AUCUNE_COMPATIBLE: &str = "SALLE_AUCUNE_COMPATIBLE";
    /// Contrôle préalable (V2.3.1) : demande supérieure aux créneaux libres d'un ensemble
    /// de salles (insuffisance démontrée).
    pub const SALLE_CAPACITE_INSUFFISANTE: &str = "SALLE_CAPACITE_INSUFFISANTE";
    /// Contrôle préalable (V2.3.1) : salles presque saturées (risque, non bloquant).
    pub const SALLE_CAPACITE_TENDUE: &str = "SALLE_CAPACITE_TENDUE";
    // Groupes et alignements (V2.3)
    pub const GROUPE_INVALIDE: &str = "GROUPE_INVALIDE";
    pub const EFFECTIF_INCOHERENT: &str = "EFFECTIF_INCOHERENT";
    pub const ALIGNEMENT_ROMPU: &str = "ALIGNEMENT_ROMPU";
    pub const ALIGNEMENT_DEPASSE: &str = "ALIGNEMENT_DEPASSE";
    pub const ALIGNEMENT_INCOMPLET: &str = "ALIGNEMENT_INCOMPLET";
    pub const ALIGNEMENT_CONTRADICTOIRE: &str = "ALIGNEMENT_CONTRADICTOIRE";
    pub const POPULATION_VOLUME_ECART: &str = "POPULATION_VOLUME_ECART";
    // Enseignements particuliers
    /// Cours contraire à la règle de son enseignement (semaines, durée, horaire).
    pub const ENSEIGNEMENT_REGLE: &str = "ENSEIGNEMENT_REGLE";
    /// Règle d'enseignement incohérente (volume, horaire fixé, créneaux…).
    pub const ENSEIGNEMENT_INCOHERENT: &str = "ENSEIGNEMENT_INCOHERENT";
    // Incomplétude
    pub const VOLUME_INCOMPLET: &str = "VOLUME_INCOMPLET";
    // Préférences
    pub const PREF_TROUS: &str = "PREF_TROUS";
    pub const PREF_EQUILIBRE_SEMAINES: &str = "PREF_EQUILIBRE_SEMAINES";
    pub const PREF_MATIERE_MEME_JOUR: &str = "PREF_MATIERE_MEME_JOUR";
    pub const PREF_JOURNEE_ETALEE: &str = "PREF_JOURNEE_ETALEE";
    // Édition
    pub const COURS_VERROUILLE: &str = "COURS_VERROUILLE";
    pub const INTROUVABLE: &str = "INTROUVABLE";
    pub const CONFIRMATION_REQUISE: &str = "CONFIRMATION_REQUISE";
    pub const SAISIE_INVALIDE: &str = "SAISIE_INVALIDE";
    // Contrôles préalables (paramètres et capacités)
    pub const PARAM_GRILLE: &str = "PARAM_GRILLE";
    pub const PARAM_JOURS: &str = "PARAM_JOURS";
    pub const PARAM_DEJEUNER: &str = "PARAM_DEJEUNER";
    pub const PARAM_DEJEUNER_HORS_OUVERTURE: &str = "PARAM_DEJEUNER_HORS_OUVERTURE";
    pub const MATIERE_SANS_DUREE: &str = "MATIERE_SANS_DUREE";
    pub const VOLUME_NON_ALIGNE: &str = "VOLUME_NON_ALIGNE";
    pub const VOLUME_INCOMPATIBLE_DUREES: &str = "VOLUME_INCOMPATIBLE_DUREES";
    pub const CAPACITE_MATIERE: &str = "CAPACITE_MATIERE";
    pub const CAPACITE_INSUFFISANTE: &str = "CAPACITE_INSUFFISANTE";
    pub const VERROU_INVALIDE: &str = "VERROU_INVALIDE";
    pub const VERROU_DEPASSE: &str = "VERROU_DEPASSE";
    pub const ERREUR_INTERNE: &str = "ERREUR_INTERNE";
}
