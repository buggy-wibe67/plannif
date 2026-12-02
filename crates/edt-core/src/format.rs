//! Format d'échange JSON versionné des projets.
//!
//! ```json
//! { "format": "edt-college", "format_version": 1, "project": { … } }
//! ```
//!
//! Toute évolution du format incrémente `FORMAT_VERSION` et ajoute une étape de
//! migration dans [`migrate`]. Un import en erreur ne produit jamais de projet partiel.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::Project;

pub const FORMAT_NAME: &str = "edt-college";
/// Historique : 1 = V1 (classes seules) ; 2 = V2 (professeurs, affectations,
/// pause des professeurs, fenêtre déjeuner 11h00–13h30 par défaut) ; 3 = V2.1 (poids des
/// préférences dans `settings.preferences.weights`, valeurs par défaut si absents) ; 4 = V2.2
/// (salles, effectif des classes, salles des cours, besoins en salles, mode avec salles).
pub const FORMAT_VERSION: u32 = 8;

#[derive(Serialize, Deserialize)]
pub struct ProjectFile {
    pub format: String,
    pub format_version: u32,
    pub project: Project,
}

pub fn export_json(project: &Project) -> String {
    let file = ProjectFile { format: FORMAT_NAME.into(), format_version: FORMAT_VERSION, project: project.clone() };
    serde_json::to_string_pretty(&file).expect("sérialisation d'un projet")
}

/// Migre un document JSON d'une version antérieure vers la version courante.
fn migrate(mut doc: Value, from: u32) -> Result<Value, String> {
    let mut v = from;
    while v < FORMAT_VERSION {
        if v == 1 {
            // V1 -> V2 : aucun professeur, aucune affectation. Les paramètres enregistrés
            // (dont la fenêtre déjeuner) sont conservés tels quels.
            if let Some(p) = doc.get_mut("project").and_then(Value::as_object_mut) {
                p.entry("teachers").or_insert_with(|| Value::Array(vec![]));
            }
        }
        // V7 -> V8 : aucune règle particulière d'enseignement (`#[serde(default)]`).
        // V6 -> V7 : plage de service par défaut (18h–21h), aucune affectation fixée,
        // aucun souhait par niveau (`#[serde(default)]`) : rien n'est réorganisé.
        // V5 -> V6 : aucune population déclarée (chaque classe forme une population
        // entière), aucun groupe ni alignement, cours de classe entière
        // (`#[serde(default)]`) : les emplois du temps sont inchangés.
        // V4 -> V5 : aucune salle attitrée, poids par défaut (`#[serde(default)]`).
        // V3 -> V4 : aucune salle, mode « sans salles », effectifs inconnus (valeurs par
        // défaut `#[serde(default)]`). V2 -> V3 : les poids des préférences absents prennent leurs valeurs par défaut
        // (`#[serde(default)]`) ; aucune autre transformation.
        v += 1;
        doc["format_version"] = Value::from(v);
    }
    Ok(doc)
}

/// Vérifie la cohérence interne d'un projet importé.
pub fn check_integrity(p: &Project) -> Result<(), String> {
    let mut ids = HashSet::new();
    for id in p
        .subjects
        .iter()
        .map(|s| s.id)
        .chain(p.classes.iter().map(|c| c.id))
        .chain(p.lessons.iter().map(|l| l.id))
        .chain(p.teachers.iter().map(|t| t.id))
        .chain(p.rooms.iter().map(|r| r.id))
        .chain(p.populations.iter().map(|x| x.id))
        .chain(p.groups.iter().map(|g| g.id))
        .chain(p.alignments.iter().map(|a| a.id))
    {
        if !ids.insert(id) {
            return Err(format!("identifiant {id} utilisé plusieurs fois"));
        }
    }
    for l in &p.lessons {
        if p.class(l.class_id).is_none() {
            return Err(format!("le cours {} référence une classe inexistante ({})", l.id, l.class_id));
        }
        if p.subject(l.subject_id).is_none() {
            return Err(format!("le cours {} référence une matière inexistante ({})", l.id, l.subject_id));
        }
    }
    for x in &p.populations {
        if p.class(x.class_id).is_none() {
            return Err(format!("la population {} référence une classe inexistante", x.name));
        }
    }
    for g in &p.groups {
        for &k in &g.population_ids {
            if p.population(k).is_none() && p.class(k).is_none() {
                return Err(format!("le groupe {} référence une population inexistante ({k})", g.name));
            }
        }
        for (sid, t) in &g.teachings {
            if p.subject(*sid).is_none() || t.teacher_id.is_some_and(|tid| p.teacher(tid).is_none()) {
                return Err(format!("enseignement invalide dans le groupe {} (matière {sid})", g.name));
            }
        }
    }
    for l in &p.lessons {
        if l.group_id.is_some_and(|g| p.group(g).is_none()) {
            return Err(format!("le cours {} référence un groupe inexistant", l.id));
        }
        if l.align_id.is_some_and(|a| p.alignment(a).is_none()) {
            return Err(format!("le cours {} référence un alignement inexistant", l.id));
        }
    }
    for r in &p.teaching_rules {
        let ok = match r.teaching.audience {
            crate::model::Audience::Class(c) => p.class(c).is_some(),
            crate::model::Audience::Group(g) => p.group(g).is_some(),
        };
        if !ok || p.subject(r.teaching.subject_id).is_none() {
            return Err("une règle d'enseignement référence un enseignement inexistant".into());
        }
    }
    for a in &p.alignments {
        for m in &a.members {
            let ok = match m.audience {
                crate::model::Audience::Class(c) => p.class(c).is_some(),
                crate::model::Audience::Group(g) => p.group(g).is_some(),
            };
            if !ok || p.subject(m.subject_id).is_none() {
                return Err(format!("l'alignement {} référence un enseignement inexistant", a.name));
            }
        }
    }
    for c in &p.classes {
        for (sid, tid) in &c.assignments {
            if p.subject(*sid).is_none() || p.teacher(*tid).is_none() {
                return Err(format!("affectation invalide dans la classe {} (matière {sid}, professeur {tid})", c.name));
            }
        }
    }
    if p.settings.grid_step == 0 || 60 % p.settings.grid_step != 0 {
        return Err("pas de grille invalide".into());
    }
    if p.name.trim().is_empty() {
        return Err("nom d'établissement vide".into());
    }
    Ok(())
}

/// Lit un projet exporté. Retourne une explication en français en cas d'erreur.
pub fn import_json(text: &str) -> Result<Project, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("Fichier JSON illisible : {e}."))?;
    let format = doc.get("format").and_then(Value::as_str).unwrap_or_default();
    if format != FORMAT_NAME {
        return Err(format!("Ce fichier n'est pas un projet d'emploi du temps (format « {format} » au lieu de « {FORMAT_NAME} »)."));
    }
    let version = doc.get("format_version").and_then(Value::as_u64).ok_or("Version de format absente.")? as u32;
    if version > FORMAT_VERSION {
        return Err(format!(
            "Ce fichier utilise la version {version} du format, plus récente que celle prise en charge ({FORMAT_VERSION}). Mettez l'application à jour."
        ));
    }
    if version == 0 {
        return Err("Version de format invalide.".into());
    }
    let doc = migrate(doc, version)?;
    let file: ProjectFile = serde_json::from_value(doc).map_err(|e| format!("Contenu du projet invalide : {e}."))?;
    let mut project = file.project;
    check_integrity(&project).map_err(|e| format!("Projet incohérent : {e}."))?;
    project.normalize_next_id();
    Ok(project)
}
