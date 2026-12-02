//! # edt-core
//!
//! Moteur métier des emplois du temps de collège : modèle, règles, validation,
//! contrôles préalables et génération. Cette bibliothèque ne dépend ni de Tauri,
//! ni de l'interface, ni de SQLite : elle est réutilisable pour une future version
//! web (compilation WebAssembly) ou mobile.

pub mod benchsets;
pub mod constraints;
pub mod defaults;
pub mod export;
pub mod format;
pub mod generator;
pub mod group_ops;
pub mod issues;
pub mod metrics;
pub mod model;
pub mod ops;
pub mod optimize;
pub mod precheck;
pub mod rooms;
pub mod staffing;
pub mod teaching_rules;
pub mod time;
pub mod validate;

pub use issues::{Issue, Severity};
pub use model::*;
pub use validate::{validate, PlanningStatus, Report};
