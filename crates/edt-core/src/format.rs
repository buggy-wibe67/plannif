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
pub const FORMAT_VERSION: u32 = 1;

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
        // Exemple pour une future version 2 :
        // if v == 1 { doc["project"]["nouveau_champ"] = json!(valeur_par_defaut); }
        v += 1;
        doc["format_version"] = Value::from(v);
    }
    Ok(doc)
}

/// Vérifie la cohérence interne d'un projet importé.
pub fn check_integrity(p: &Project) -> Result<(), String> {
    let mut ids = HashSet::new();
    for id in p.subjects.iter().map(|s| s.id).chain(p.classes.iter().map(|c| c.id)).chain(p.lessons.iter().map(|l| l.id)) {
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
