//! # edt-app
//!
//! Service applicatif commun à toutes les coquilles (Tauri aujourd'hui, serveur web
//! demain). Il détient le projet ouvert, l'accès à la base SQLite et les tâches de
//! génération. Toutes les commandes passent par [`AppService::dispatch`] : un nom de
//! méthode et des paramètres JSON, une réponse JSON ou une [`ApiError`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use edt_core::defaults::{demo_project, new_project, NewProjectInput};
use edt_core::format::{export_json, import_json};
use edt_core::generator::{generate, GenerationControl, GenerationMode, GenerationRequest, GenerationResult, Outcome};
use edt_core::group_ops::{self, GroupDraft};
use edt_core::issues::{codes, Issue};
use edt_core::model::*;
use edt_core::ops::{self, LessonDraft, Refusal};
use edt_core::precheck::precheck_mode;
use edt_core::validate::{validate, PlanningStatus, Report};
use edt_store::{ProjectSummary, Store};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Erreur renvoyée à l'interface : code stable, message en français, détails éventuels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub issues: Vec<Issue>,
}

impl ApiError {
    pub fn new(code: &str, message: impl Into<String>) -> ApiError {
        ApiError { code: code.into(), message: message.into(), issues: vec![] }
    }
}

impl From<Refusal> for ApiError {
    fn from(r: Refusal) -> Self {
        ApiError { code: r.code, message: r.message, issues: r.issues }
    }
}

impl From<edt_store::StoreError> for ApiError {
    fn from(e: edt_store::StoreError) -> Self {
        ApiError::new("STOCKAGE", e.0)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} : {}", self.code, self.message)
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// État du projet ouvert renvoyé après chaque commande.
#[derive(Debug, Clone, Serialize)]
pub struct StateView {
    pub project: Project,
    pub report: Report,
    /// Modifications non enregistrées.
    pub dirty: bool,
    /// Compteur de modifications (détecte un projet modifié pendant une génération).
    pub revision: u64,
    /// Historique annuler / rétablir.
    pub history: HistoryView,
}

/// État de l'historique visible par l'interface.
#[derive(Debug, Clone, Default, Serialize)]
pub struct HistoryView {
    pub can_undo: bool,
    pub can_redo: bool,
    /// Libellé de l'action qui serait annulée / rétablie.
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub undo_depth: usize,
}

/// Nombre maximal d'actions annulables.
pub const HISTORY_LIMIT: usize = 100;

/// Une entrée d'historique : l'état complet du projet **avant** l'action.
struct HistoryEntry {
    label: String,
    project: Project,
}

/// Projet ouvert.
///
/// **Historique** : chaque commande qui modifie le projet ouvert (cours, verrous,
/// affectations, classes, matières, professeurs, paramètres, acceptation d'une
/// génération) est une action annulable ; l'acceptation d'une génération est **une seule**
/// action. L'historique est propre au projet ouvert : il est vidé à l'ouverture, à la
/// création ou à la fermeture d'un projet, et conservé par l'enregistrement. Annuler ou
/// rétablir restaure l'état complet du projet ; le rapport de validation est recalculé.
struct OpenProject {
    project: Project,
    /// État enregistré (ou ouvert) : le projet est « non enregistré » s'il en diffère.
    saved: Project,
    revision: u64,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
}

struct Job {
    ctrl: GenerationControl,
    result: Arc<Mutex<Option<GenerationResult>>>,
    started: Instant,
    base_revision: u64,
    project_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobStatus {
    pub job_id: u64,
    pub running: bool,
    pub elapsed_ms: u64,
    pub nodes: u64,
    pub classes_done: u32,
    pub classes_total: u32,
    /// « search » : recherche d'une solution complète ; « optimize » : amélioration.
    pub phase: &'static str,
    pub result: Option<GenerationResult>,
}

pub struct AppService {
    store: Mutex<Store>,
    open: Mutex<Option<OpenProject>>,
    jobs: Mutex<HashMap<u64, Job>>,
    next_job: AtomicU64,
    id_counter: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn param<T: DeserializeOwned>(v: Value) -> ApiResult<T> {
    serde_json::from_value(v).map_err(|e| ApiError::new(codes::SAISIE_INVALIDE, format!("Paramètres invalides : {e}")))
}

/// État enregistré d'un projet : un planning complet dont les enseignements ne sont pas
/// tous affectés n'est jamais enregistré comme « complet » s'il a des professeurs.
fn project_status(p: &Project) -> &'static str {
    let r = validate(p);
    if r.status == PlanningStatus::Complete && !p.teachers.is_empty() && !r.teachers_ready {
        return "complete_classes";
    }
    status_str(r.status)
}

fn status_str(s: PlanningStatus) -> &'static str {
    match s {
        PlanningStatus::Complete => "complete",
        PlanningStatus::Incomplete => "incomplete",
        PlanningStatus::Invalid => "invalid",
    }
}

fn no_project() -> ApiError {
    ApiError::new("AUCUN_PROJET", "Aucun projet n'est ouvert.")
}

fn job_not_found() -> ApiError {
    ApiError::new(codes::INTROUVABLE, "Génération introuvable (terminée, remplacée ou abandonnée).")
}

#[derive(Deserialize)]
struct IdParam {
    id: String,
}

#[derive(Deserialize)]
struct NumIdParam {
    id: u32,
}

impl AppService {
    /// Ouvre le service sur une base SQLite (créée si nécessaire).
    pub fn open(db_path: &Path) -> ApiResult<AppService> {
        Ok(AppService::with_store(Store::open(db_path)?))
    }

    pub fn in_memory() -> ApiResult<AppService> {
        Ok(AppService::with_store(Store::open_in_memory()?))
    }

    fn with_store(store: Store) -> AppService {
        AppService {
            store: Mutex::new(store),
            open: Mutex::new(None),
            jobs: Mutex::new(HashMap::new()),
            next_job: AtomicU64::new(1),
            id_counter: AtomicU64::new(0),
        }
    }

    fn new_project_id(&self) -> String {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        format!("p{:x}{:04x}", nanos, self.id_counter.fetch_add(1, Ordering::Relaxed) & 0xffff)
    }

    fn view(o: &OpenProject) -> StateView {
        StateView {
            report: validate(&o.project),
            project: o.project.clone(),
            dirty: o.project != o.saved,
            revision: o.revision,
            history: HistoryView {
                can_undo: !o.undo.is_empty(),
                can_redo: !o.redo.is_empty(),
                undo_label: o.undo.last().map(|e| e.label.clone()),
                redo_label: o.redo.last().map(|e| e.label.clone()),
                undo_depth: o.undo.len(),
            },
        }
    }

    fn record(o: &mut OpenProject, label: &str, before: Project) {
        o.undo.push(HistoryEntry { label: label.to_string(), project: before });
        if o.undo.len() > HISTORY_LIMIT {
            o.undo.remove(0);
        }
        o.redo.clear();
    }

    /// Annule la dernière action du projet ouvert.
    pub fn undo(&self) -> ApiResult<StateView> {
        let mut guard = lock(&self.open);
        let o = guard.as_mut().ok_or_else(no_project)?;
        let entry = o.undo.pop().ok_or_else(|| ApiError::new("HISTORIQUE_VIDE", "Aucune action à annuler."))?;
        let current = std::mem::replace(&mut o.project, entry.project);
        o.redo.push(HistoryEntry { label: entry.label, project: current });
        o.revision += 1;
        Ok(AppService::view(o))
    }

    /// Rétablit la dernière action annulée.
    pub fn redo(&self) -> ApiResult<StateView> {
        let mut guard = lock(&self.open);
        let o = guard.as_mut().ok_or_else(no_project)?;
        let entry = o.redo.pop().ok_or_else(|| ApiError::new("HISTORIQUE_VIDE", "Aucune action à rétablir."))?;
        let current = std::mem::replace(&mut o.project, entry.project);
        o.undo.push(HistoryEntry { label: entry.label, project: current });
        o.revision += 1;
        Ok(AppService::view(o))
    }

    pub fn state(&self) -> Option<StateView> {
        lock(&self.open).as_ref().map(AppService::view)
    }

    /// Applique une modification au projet ouvert ; le projet n'est modifié que si `f`
    /// réussit. Une modification effective est enregistrée dans l'historique.
    fn mutate<T>(&self, label: &str, f: impl FnOnce(&mut Project) -> Result<T, Refusal>) -> ApiResult<(T, StateView)> {
        let mut guard = lock(&self.open);
        let o = guard.as_mut().ok_or_else(no_project)?;
        let mut candidate = o.project.clone();
        let value = f(&mut candidate)?;
        if candidate != o.project {
            let before = std::mem::replace(&mut o.project, candidate);
            AppService::record(o, label, before);
            o.revision += 1;
        }
        Ok((value, AppService::view(o)))
    }

    fn state_json(&self, label: &str, f: impl FnOnce(&mut Project) -> Result<(), Refusal>) -> ApiResult<Value> {
        let ((), view) = self.mutate(label, f)?;
        Ok(json!(view))
    }

    /// Ouvre un projet (historique vide). Les générations en cours ou terminées de l'ancien
    /// projet sont annulées et libérées.
    fn set_open(&self, project: Project) -> StateView {
        self.clear_jobs();
        let mut guard = lock(&self.open);
        let revision = guard.as_ref().map(|o| o.revision + 1).unwrap_or(1);
        let o = OpenProject { saved: project.clone(), project, revision, undo: vec![], redo: vec![] };
        let view = AppService::view(&o);
        *guard = Some(o);
        view
    }

    /// Ferme le projet ouvert : générations annulées et libérées, historique vidé.
    pub fn close_project(&self) {
        self.clear_jobs();
        *lock(&self.open) = None;
    }

    /// Annule et libère toutes les générations (en cours ou terminées non acceptées).
    /// Le projet ouvert et les projets enregistrés ne sont pas modifiés.
    fn clear_jobs(&self) {
        let mut jobs = lock(&self.jobs);
        for job in jobs.values() {
            job.ctrl.cancel();
        }
        jobs.clear();
    }

    /// Nombre de générations conservées (en cours ou en attente d'acceptation).
    pub fn job_count(&self) -> usize {
        lock(&self.jobs).len()
    }

    fn save_project(&self, p: &Project) -> ApiResult<()> {
        let status = project_status(p);
        lock(&self.store).save(p, status)?;
        Ok(())
    }

    // ------------------------------------------------------------ projets

    pub fn list_projects(&self) -> ApiResult<Vec<ProjectSummary>> {
        Ok(lock(&self.store).list()?)
    }

    pub fn create_project(&self, input: &NewProjectInput) -> ApiResult<StateView> {
        if input.name.trim().is_empty() {
            return Err(ApiError::new(codes::SAISIE_INVALIDE, "Indiquez le nom de l'établissement."));
        }
        if input.school_year.trim().is_empty() {
            return Err(ApiError::new(codes::SAISIE_INVALIDE, "Indiquez l'année scolaire."));
        }
        if input.class_counts.iter().any(|&n| n > 30) {
            return Err(ApiError::new(codes::SAISIE_INVALIDE, "30 classes au plus par niveau."));
        }
        let p = new_project(self.new_project_id(), input);
        self.save_project(&p)?;
        Ok(self.set_open(p))
    }

    /// Année scolaire par défaut d'après la date du jour (septembre → année suivante).
    fn default_school_year() -> String {
        let days = (edt_store::now_secs() / 86_400) as i64;
        // Conversion jours → date civile (algorithme de Howard Hinnant).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        let start = if month >= 8 { year } else { year - 1 };
        format!("{start}-{}", start + 1)
    }

    /// Parcours simplifié : crée en une seule opération le projet, ses classes, ses
    /// professeurs (avec leur salle personnelle) et une première répartition.
    pub fn create_simple_project(&self, name: &str, counts: [u32; 4]) -> ApiResult<StateView> {
        let (p, _) = edt_core::staffing::simple_project(self.new_project_id(), name, &Self::default_school_year(), counts)?;
        self.save_project(&p)?;
        Ok(self.set_open(p))
    }

    /// Crée le projet de démonstration (une classe par niveau, professeurs partagés) avec un
    /// emploi du temps généré en mode « avec professeurs ».
    pub fn create_demo_project(&self) -> ApiResult<StateView> {
        let mut p = demo_project(self.new_project_id());
        let r = generate(
            &p,
            &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
            &GenerationControl::default(),
        );
        if let (Outcome::Complete, Some(prop)) = (r.outcome, r.proposal) {
            p.lessons = prop.lessons;
            p.next_id = prop.next_id;
        }
        self.save_project(&p)?;
        Ok(self.set_open(p))
    }

    /// Démonstration avec salles partagées (V2.2), générée en mode « avec professeurs »
    /// puis salles affectées ; la proposition est appliquée même si des salles manquent.
    /// Démonstration V2.3 (groupes, dédoublements, barrette de langues), générée.
    pub fn create_demo_groups_project(&self) -> ApiResult<StateView> {
        let p = edt_core::defaults::demo_groups_project(self.new_project_id());
        self.generate_demo(p)
    }

    fn generate_demo(&self, mut p: Project) -> ApiResult<StateView> {
        let r = generate(
            &p,
            &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
            &GenerationControl::default(),
        );
        if let Some(prop) = r.proposal {
            p.lessons = prop.lessons;
            p.next_id = prop.next_id;
        }
        self.save_project(&p)?;
        Ok(self.set_open(p))
    }

    pub fn create_demo_rooms_project(&self) -> ApiResult<StateView> {
        let mut p = edt_core::defaults::demo_rooms_project(self.new_project_id());
        let r = generate(
            &p,
            &GenerationRequest { class_ids: None, time_limit_ms: 20_000, mode: GenerationMode::WithTeachers, ..Default::default() },
            &GenerationControl::default(),
        );
        if let Some(prop) = r.proposal {
            p.lessons = prop.lessons;
            p.next_id = prop.next_id;
        }
        self.save_project(&p)?;
        Ok(self.set_open(p))
    }

    pub fn open_project(&self, id: &str) -> ApiResult<StateView> {
        let p = lock(&self.store).load(id)?;
        Ok(self.set_open(p))
    }

    pub fn save(&self) -> ApiResult<StateView> {
        let mut guard = lock(&self.open);
        let o = guard.as_mut().ok_or_else(no_project)?;
        let status = project_status(&o.project);
        lock(&self.store).save(&o.project, status)?;
        o.saved = o.project.clone();
        Ok(AppService::view(o))
    }

    pub fn duplicate_project(&self, id: &str, name: Option<String>) -> ApiResult<ProjectSummary> {
        let source = {
            let guard = lock(&self.open);
            match guard.as_ref() {
                Some(o) if o.project.id == id => o.project.clone(),
                _ => lock(&self.store).load(id)?,
            }
        };
        let mut copy = source;
        copy.id = self.new_project_id();
        copy.name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("{} (copie)", copy.name));
        self.save_project(&copy)?;
        self.summary(&copy.id)
    }

    fn summary(&self, id: &str) -> ApiResult<ProjectSummary> {
        lock(&self.store).list()?.into_iter().find(|s| s.id == id).ok_or_else(|| ApiError::new(codes::INTROUVABLE, "Projet introuvable."))
    }

    pub fn delete_project(&self, id: &str) -> ApiResult<()> {
        lock(&self.store).delete(id)?;
        let is_open = lock(&self.open).as_ref().is_some_and(|o| o.project.id == id);
        if is_open {
            self.close_project();
        }
        Ok(())
    }

    pub fn export_json(&self) -> ApiResult<(String, String)> {
        let guard = lock(&self.open);
        let o = guard.as_ref().ok_or_else(no_project)?;
        let safe: String = o.project.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        Ok((format!("{safe}.edt.json"), export_json(&o.project)))
    }

    /// Importe un projet JSON comme **nouveau** projet enregistré. Le projet ouvert n'est
    /// jamais modifié, même en cas d'erreur.
    pub fn import_json(&self, content: &str) -> ApiResult<ProjectSummary> {
        let mut p = import_json(content).map_err(|m| ApiError::new("IMPORT_INVALIDE", m))?;
        let store = lock(&self.store);
        if p.id.trim().is_empty() || store.exists(&p.id)? {
            p.id = self.new_project_id();
        }
        let status = project_status(&p);
        let mut store = store;
        store.save(&p, status)?;
        drop(store);
        self.summary(&p.id)
    }

    // ------------------------------------------------------------ génération

    pub fn start_generation(&self, class_ids: Option<Vec<u32>>, time_limit_seconds: Option<u32>, mode: GenerationMode) -> ApiResult<u64> {
        self.start_generation_with(class_ids, time_limit_seconds, mode, false)
    }

    /// Lance une génération en arrière-plan. `allow_partial` : génération partielle
    /// explicite (composantes indépendantes générées, classes exclues conservées).
    pub fn start_generation_with(
        &self,
        class_ids: Option<Vec<u32>>,
        time_limit_seconds: Option<u32>,
        mode: GenerationMode,
        allow_partial: bool,
    ) -> ApiResult<u64> {
        let (project, revision) = {
            let guard = lock(&self.open);
            let o = guard.as_ref().ok_or_else(no_project)?;
            (o.project.clone(), o.revision)
        };
        // Une seule génération à la fois : les précédentes sont annulées et libérées
        // (leur proposition éventuelle n'est plus utilisable).
        self.clear_jobs();
        let seconds = time_limit_seconds.unwrap_or(project.settings.generation.time_limit_seconds).clamp(1, 3600);
        let req = GenerationRequest { class_ids, time_limit_ms: seconds as u64 * 1000, mode, allow_partial, ..Default::default() };
        let ctrl = GenerationControl::default();
        let result = Arc::new(Mutex::new(None));
        let id = self.next_job.fetch_add(1, Ordering::Relaxed);
        {
            let ctrl = ctrl.clone();
            let result = result.clone();
            let project = project.clone();
            std::thread::Builder::new()
                .name(format!("generation-{id}"))
                .spawn(move || {
                    let r = generate(&project, &req, &ctrl);
                    *lock(&result) = Some(r);
                })
                .map_err(|e| ApiError::new(codes::ERREUR_INTERNE, format!("Impossible de lancer la génération : {e}")))?;
        }
        lock(&self.jobs).insert(id, Job { ctrl, result, started: Instant::now(), base_revision: revision, project_id: project.id });
        Ok(id)
    }

    /// Vérifie que la génération appartient au projet ouvert ; sinon elle est annulée et
    /// libérée, et son résultat n'est jamais renvoyé.
    fn check_job_project(&self, job_id: u64) -> ApiResult<()> {
        let open_id = lock(&self.open).as_ref().map(|o| o.project.id.clone());
        let mut jobs = lock(&self.jobs);
        let job = jobs.get(&job_id).ok_or_else(job_not_found)?;
        if Some(&job.project_id) != open_id.as_ref() {
            job.ctrl.cancel();
            jobs.remove(&job_id);
            return Err(ApiError::new(
                "GENERATION_AUTRE_PROJET",
                "Cette génération concernait un autre projet : elle a été annulée et son résultat ignoré.",
            ));
        }
        Ok(())
    }

    pub fn generation_status(&self, job_id: u64) -> ApiResult<JobStatus> {
        self.check_job_project(job_id)?;
        let jobs = lock(&self.jobs);
        let job = jobs.get(&job_id).ok_or_else(job_not_found)?;
        let result = lock(&job.result).clone();
        let p = &job.ctrl.progress;
        Ok(JobStatus {
            job_id,
            running: result.is_none(),
            elapsed_ms: result.as_ref().map(|r| r.elapsed_ms).unwrap_or_else(|| job.started.elapsed().as_millis() as u64),
            nodes: result.as_ref().map(|r| r.nodes).unwrap_or_else(|| p.nodes.load(Ordering::Relaxed)),
            classes_done: p.classes_done.load(Ordering::Relaxed),
            classes_total: p.classes_total.load(Ordering::Relaxed),
            phase: if p.phase.load(Ordering::Relaxed) == 0 { "search" } else { "optimize" },
            result,
        })
    }

    pub fn cancel_generation(&self, job_id: u64) -> ApiResult<()> {
        let jobs = lock(&self.jobs);
        let job = jobs.get(&job_id).ok_or_else(|| ApiError::new(codes::INTROUVABLE, "Génération introuvable."))?;
        job.ctrl.cancel();
        Ok(())
    }

    /// Remplace le planning par la proposition (après revalidation). Une seule action
    /// annulable.
    pub fn accept_proposal(&self, job_id: u64) -> ApiResult<StateView> {
        self.check_job_project(job_id)?;
        let (proposal, base_revision, project_id) = {
            let jobs = lock(&self.jobs);
            let job = jobs.get(&job_id).ok_or_else(|| ApiError::new(codes::INTROUVABLE, "Génération introuvable."))?;
            let result =
                lock(&job.result).clone().ok_or_else(|| ApiError::new("GENERATION_EN_COURS", "La génération n'est pas terminée."))?;
            let proposal =
                result.proposal.ok_or_else(|| ApiError::new("AUCUNE_PROPOSITION", "Cette génération n'a produit aucune proposition."))?;
            (proposal, job.base_revision, job.project_id.clone())
        };
        let mut guard = lock(&self.open);
        let o = guard.as_mut().ok_or_else(no_project)?;
        if o.project.id != project_id || o.revision != base_revision {
            return Err(ApiError::new(
                "PROJET_MODIFIE",
                "Le projet a été modifié depuis le lancement de la génération : la proposition ne peut plus être appliquée. Relancez la génération.",
            ));
        }
        let mut candidate = o.project.clone();
        candidate.lessons = proposal.lessons;
        candidate.next_id = proposal.next_id.max(candidate.next_id);
        let locked = edt_core::validate::check_locked_preserved(&o.project, &candidate);
        if !locked.is_empty() {
            return Err(ApiError {
                code: codes::VERROU_NON_RESPECTE.into(),
                message: "La proposition ne conserve pas les cours verrouillés.".into(),
                issues: locked,
            });
        }
        let before = std::mem::replace(&mut o.project, candidate);
        AppService::record(o, "Acceptation d'une génération", before);
        o.revision += 1;
        let view = AppService::view(o);
        drop(guard);
        lock(&self.jobs).remove(&job_id);
        Ok(view)
    }

    pub fn discard_proposal(&self, job_id: u64) -> ApiResult<()> {
        if let Some(job) = lock(&self.jobs).remove(&job_id) {
            job.ctrl.cancel();
        }
        Ok(())
    }

    // ------------------------------------------------------------ répartiteur

    /// Point d'entrée unique des commandes de l'interface.
    pub fn dispatch(&self, method: &str, params: Value) -> ApiResult<Value> {
        let params = if params.is_null() { json!({}) } else { params };
        match method {
            "app_info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "format_version": edt_core::format::FORMAT_VERSION,
                "schema_version": lock(&self.store).schema_version()?,
                "constraints": edt_core::constraints::describe(),
            })),
            "list_projects" => Ok(json!(self.list_projects()?)),
            "create_project" => {
                #[derive(Deserialize)]
                struct P {
                    input: NewProjectInput,
                }
                let p: P = param(params)?;
                Ok(json!(self.create_project(&p.input)?))
            }
            // Parcours simplifié
            "simple_setup_preview" => {
                #[derive(Deserialize)]
                struct P {
                    name: String,
                    counts: [u32; 4],
                }
                let p: P = param(params)?;
                Ok(json!(edt_core::staffing::simple_preview(&p.name, &Self::default_school_year(), p.counts)?))
            }
            "create_simple_project" => {
                #[derive(Deserialize)]
                struct P {
                    name: String,
                    counts: [u32; 4],
                }
                let p: P = param(params)?;
                Ok(json!(self.create_simple_project(&p.name, p.counts)?))
            }
            "staffing_report" => {
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(edt_core::staffing::staffing_report(&o.project)))
            }
            "plan_staffing" => {
                #[derive(Deserialize)]
                struct P {
                    #[serde(default)]
                    options: edt_core::staffing::PlanOptions,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(edt_core::staffing::plan_staffing(&o.project, &p.options)))
            }
            "recompute_staffing" => {
                #[derive(Deserialize)]
                struct P {
                    #[serde(default)]
                    options: edt_core::staffing::PlanOptions,
                }
                let p: P = param(params)?;
                self.state_json("Recalcul de la répartition", |pr| edt_core::staffing::recompute(pr, &p.options).map(|_| ()))
            }
            "set_assignment_fixed" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    subject_id: u32,
                    fixed: bool,
                }
                let p: P = param(params)?;
                let label = if p.fixed { "Affectation fixée" } else { "Affectation libérée" };
                self.state_json(label, |pr| edt_core::staffing::set_assignment_fixed(pr, p.class_id, p.subject_id, p.fixed))
            }
            "assign_teaching" => {
                // Attribue (ou retire) un enseignement de classe et le fixe : un recalcul
                // ne le modifiera pas.
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    subject_id: u32,
                    teacher_id: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Attribution d'une classe", |pr| {
                    ops::set_assignment(pr, p.class_id, p.subject_id, p.teacher_id)?;
                    edt_core::staffing::set_assignment_fixed(pr, p.class_id, p.subject_id, p.teacher_id.is_some())
                })
            }
            "set_level_wishes" => {
                #[derive(Deserialize)]
                struct P {
                    teacher_id: u32,
                    wishes: std::collections::BTreeMap<Level, u32>,
                }
                let p: P = param(params)?;
                self.state_json("Souhait de répartition", |pr| edt_core::staffing::set_level_wishes(pr, p.teacher_id, p.wishes))
            }
            "add_subject_teacher" => {
                #[derive(Deserialize)]
                struct P {
                    subject_id: u32,
                }
                let p: P = param(params)?;
                self.state_json("Ajout d'un professeur", |pr| edt_core::staffing::add_subject_teacher(pr, p.subject_id).map(|_| ()))
            }
            "rename_teacher_room" => {
                #[derive(Deserialize)]
                struct P {
                    teacher_id: u32,
                    name: String,
                    room_name: Option<String>,
                }
                let p: P = param(params)?;
                self.state_json("Renommage d'un professeur", |pr| {
                    edt_core::staffing::rename_teacher_and_room(pr, p.teacher_id, &p.name, p.room_name.as_deref())
                })
            }
            "delete_teacher_reassign" => {
                #[derive(Deserialize)]
                struct P {
                    teacher_id: u32,
                    to: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'un professeur (réattribution)", |pr| {
                    edt_core::staffing::delete_teacher_reassign(pr, p.teacher_id, p.to).map(|_| ())
                })
            }
            "class_count_preview" => {
                #[derive(Deserialize)]
                struct P {
                    counts: [u32; 4],
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(edt_core::staffing::class_count_preview(&o.project, p.counts)))
            }
            "apply_class_counts" => {
                #[derive(Deserialize)]
                struct P {
                    counts: [u32; 4],
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Modification du nombre de classes", |pr| {
                    edt_core::staffing::apply_class_counts(pr, p.counts, p.confirm).map(|_| ())
                })
            }
            "set_staffing_settings" => {
                #[derive(Deserialize)]
                struct P {
                    min_weekly: u32,
                    max_weekly: u32,
                }
                let p: P = param(params)?;
                self.state_json("Plage de service", |pr| {
                    if p.min_weekly == 0 || p.max_weekly < p.min_weekly || p.max_weekly > 40 * 60 {
                        return Err(Refusal::new(
                            codes::SAISIE_INVALIDE,
                            "La plage de service doit aller d'un minimum positif à un maximum supérieur ou égal (40h au plus).",
                        ));
                    }
                    pr.settings.staffing = StaffingSettings { min_weekly: p.min_weekly, max_weekly: p.max_weekly };
                    Ok(())
                })
            }
            "create_demo_project" => Ok(json!(self.create_demo_project()?)),
            "create_demo_rooms_project" => Ok(json!(self.create_demo_rooms_project()?)),
            "create_demo_groups_project" => Ok(json!(self.create_demo_groups_project()?)),
            "open_project" => {
                let p: IdParam = param(params)?;
                Ok(json!(self.open_project(&p.id)?))
            }
            "close_project" => {
                self.close_project();
                Ok(Value::Null)
            }
            "undo" => Ok(json!(self.undo()?)),
            "redo" => Ok(json!(self.redo()?)),
            "get_state" => Ok(json!(self.state())),
            "save_project" => Ok(json!(self.save()?)),
            "duplicate_project" => {
                #[derive(Deserialize)]
                struct P {
                    id: String,
                    name: Option<String>,
                }
                let p: P = param(params)?;
                Ok(json!(self.duplicate_project(&p.id, p.name)?))
            }
            "delete_project" => {
                let p: IdParam = param(params)?;
                self.delete_project(&p.id)?;
                Ok(Value::Null)
            }
            "export_project_json" => {
                let (filename, content) = self.export_json()?;
                Ok(json!({ "filename": filename, "content": content }))
            }
            "export_project_file" => {
                #[derive(Deserialize)]
                struct P {
                    path: PathBuf,
                }
                let p: P = param(params)?;
                let (_, content) = self.export_json()?;
                std::fs::write(&p.path, content)
                    .map_err(|e| ApiError::new("EXPORT", format!("Impossible d'écrire {} : {e}", p.path.display())))?;
                Ok(Value::Null)
            }
            "export_timetable" | "export_timetable_file" => {
                #[derive(Deserialize)]
                struct P {
                    format: String,
                    #[serde(default = "default_view")]
                    view: edt_core::export::ExportView,
                    #[serde(default = "default_weeks")]
                    weeks: edt_core::export::ExportWeeks,
                    #[serde(default)]
                    date: String,
                    path: Option<PathBuf>,
                }
                fn default_view() -> edt_core::export::ExportView {
                    edt_core::export::ExportView::Class
                }
                fn default_weeks() -> edt_core::export::ExportWeeks {
                    edt_core::export::ExportWeeks::Both
                }
                let p: P = param(params)?;
                let (name, content) = {
                    let guard = lock(&self.open);
                    let o = guard.as_ref().ok_or_else(no_project)?;
                    let safe: String =
                        o.project.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
                    match p.format.as_str() {
                        "csv" => (format!("{safe}-emplois-du-temps.csv"), edt_core::export::timetable_csv(&o.project)),
                        "html" => {
                            let v = match p.view {
                                edt_core::export::ExportView::Class => "classes",
                                edt_core::export::ExportView::Teacher => "professeurs",
                                edt_core::export::ExportView::Room => "salles",
                                edt_core::export::ExportView::Group => "groupes",
                            };
                            (format!("{safe}-{v}.html"), edt_core::export::timetable_html(&o.project, p.view, p.weeks, &p.date))
                        }
                        other => return Err(ApiError::new(codes::SAISIE_INVALIDE, format!("Format d'export inconnu : {other}"))),
                    }
                };
                if method == "export_timetable_file" {
                    let path = p.path.ok_or_else(|| ApiError::new(codes::SAISIE_INVALIDE, "Chemin manquant."))?;
                    std::fs::write(&path, content)
                        .map_err(|e| ApiError::new("EXPORT", format!("Impossible d'écrire {} : {e}", path.display())))?;
                    return Ok(Value::Null);
                }
                Ok(json!({ "filename": name, "content": content }))
            }
            "import_project_json" => {
                #[derive(Deserialize)]
                struct P {
                    content: String,
                }
                let p: P = param(params)?;
                Ok(json!(self.import_json(&p.content)?))
            }
            "update_project_meta" => {
                #[derive(Deserialize)]
                struct P {
                    name: String,
                    school_year: String,
                }
                let p: P = param(params)?;
                if p.name.trim().is_empty() {
                    return Err(ApiError::new(codes::SAISIE_INVALIDE, "Le nom de l'établissement ne peut pas être vide."));
                }
                self.state_json("Modification de l'établissement", |pr| {
                    pr.name = p.name.trim().into();
                    pr.school_year = p.school_year.trim().into();
                    Ok(())
                })
            }
            // Classes
            "add_class" => {
                #[derive(Deserialize)]
                struct P {
                    level: Level,
                    name: Option<String>,
                }
                let p: P = param(params)?;
                self.state_json("Ajout d'une classe", |pr| ops::add_class(pr, p.level, p.name.as_deref()).map(|_| ()))
            }
            "rename_class" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    name: String,
                }
                let p: P = param(params)?;
                self.state_json("Renommage d'une classe", |pr| ops::rename_class(pr, p.id, &p.name))
            }
            "delete_class" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'une classe", |pr| ops::delete_class(pr, p.id, p.confirm).map(|_| ()))
            }
            "set_class_override" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    subject_id: u32,
                    minutes: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'un volume de classe", |pr| ops::set_class_override(pr, p.class_id, p.subject_id, p.minutes))
            }
            // Matières
            "upsert_subject" => {
                #[derive(Deserialize)]
                struct P {
                    subject: Subject,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'une matière", |pr| ops::upsert_subject(pr, p.subject).map(|_| ()))
            }
            "update_subjects" => {
                #[derive(Deserialize)]
                struct P {
                    subjects: Vec<Subject>,
                }
                let p: P = param(params)?;
                self.state_json("Modification des matières", |pr| ops::update_subjects(pr, p.subjects))
            }
            "delete_subject" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'une matière", |pr| ops::delete_subject(pr, p.id, p.confirm).map(|_| ()))
            }
            // Professeurs
            "upsert_teacher" => {
                #[derive(Deserialize)]
                struct P {
                    teacher: Teacher,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'un professeur", |pr| ops::upsert_teacher(pr, p.teacher).map(|_| ()))
            }
            "delete_teacher" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'un professeur", |pr| ops::delete_teacher(pr, p.id, p.confirm).map(|_| ()))
            }
            // Affectations
            "set_assignment" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    subject_id: u32,
                    teacher_id: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'une affectation", |pr| ops::set_assignment(pr, p.class_id, p.subject_id, p.teacher_id))
            }
            "assign_many" => {
                #[derive(Deserialize)]
                struct P {
                    teacher_id: u32,
                    subject_id: u32,
                    class_ids: Vec<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Affectation groupée", |pr| ops::assign_many(pr, p.teacher_id, p.subject_id, &p.class_ids))
            }
            // Paramètres
            "set_settings" => {
                #[derive(Deserialize)]
                struct P {
                    settings: Settings,
                }
                let p: P = param(params)?;
                self.state_json("Modification des paramètres", |pr| ops::set_settings(pr, p.settings))
            }
            // Cours
            "add_lesson" => {
                #[derive(Deserialize)]
                struct P {
                    draft: LessonDraft,
                }
                let p: P = param(params)?;
                self.state_json("Création d'un cours", |pr| ops::add_lesson(pr, &p.draft).map(|_| ()))
            }
            "update_lesson" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    draft: LessonDraft,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'un cours", |pr| ops::update_lesson(pr, p.id, &p.draft))
            }
            "move_lesson" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    day: u8,
                    start: u32,
                    weeks: Option<WeekPattern>,
                }
                let p: P = param(params)?;
                self.state_json("Déplacement d'un cours", |pr| ops::move_lesson(pr, p.id, p.day, p.start, p.weeks))
            }
            "delete_lesson" => {
                let p: NumIdParam = param(params)?;
                self.state_json("Suppression d'un cours", |pr| ops::delete_lesson(pr, p.id))
            }
            "set_locked" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    locked: bool,
                }
                let p: P = param(params)?;
                self.state_json(if p.locked { "Verrouillage d'un cours" } else { "Déverrouillage d'un cours" }, |pr| {
                    ops::set_locked(pr, p.id, p.locked)
                })
            }
            "set_locked_all" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: Option<u32>,
                    locked: bool,
                }
                let p: P = param(params)?;
                self.state_json(if p.locked { "Verrouillage des cours" } else { "Déverrouillage des cours" }, |pr| {
                    ops::set_locked_all(pr, p.class_id, p.locked);
                    Ok(())
                })
            }
            "clear_unlocked" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Suppression des cours non verrouillés", |pr| {
                    ops::clear_unlocked(pr, p.class_id);
                    Ok(())
                })
            }
            // Salles (V2.2)
            "upsert_room" => {
                #[derive(Deserialize)]
                struct P {
                    room: Room,
                }
                let p: P = param(params)?;
                let label = if p.room.id == 0 { "Création d'une salle" } else { "Modification d'une salle" };
                self.state_json(label, |pr| ops::upsert_room(pr, p.room).map(|_| ()))
            }
            "add_rooms" => {
                #[derive(Deserialize)]
                struct P {
                    template: Room,
                    prefix: String,
                    first: u32,
                    count: u32,
                }
                let p: P = param(params)?;
                self.state_json("Création de plusieurs salles", |pr| {
                    ops::add_rooms(pr, &p.template, &p.prefix, p.first, p.count).map(|_| ())
                })
            }
            "delete_room" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'une salle", |pr| ops::delete_room(pr, p.id, p.confirm).map(|_| ()))
            }
            "set_lesson_room" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    room_id: Option<u32>,
                    #[serde(default)]
                    fixed: bool,
                }
                let p: P = param(params)?;
                self.state_json("Affectation d'une salle", |pr| ops::set_lesson_room(pr, p.id, p.room_id, p.fixed))
            }
            "set_class_headcount" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    headcount: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'un effectif", |pr| ops::set_class_headcount(pr, p.class_id, p.headcount))
            }
            "set_subject_room_kinds" => {
                #[derive(Deserialize)]
                struct P {
                    subject_id: u32,
                    kinds: Vec<RoomKind>,
                }
                let p: P = param(params)?;
                self.state_json("Besoins en salles d'une matière", |pr| ops::set_subject_room_kinds(pr, p.subject_id, p.kinds))
            }
            "set_allowed_rooms" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    subject_id: u32,
                    rooms: Vec<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Salles autorisées d'un enseignement", |pr| ops::set_allowed_rooms(pr, p.class_id, p.subject_id, p.rooms))
            }
            "set_rooms_mode" => {
                #[derive(Deserialize)]
                struct P {
                    enabled: bool,
                }
                let p: P = param(params)?;
                let label = if p.enabled { "Activation du mode avec salles" } else { "Retour au mode sans salles" };
                self.state_json(label, |pr| {
                    pr.settings.rooms.enabled = p.enabled;
                    Ok(())
                })
            }
            "assign_rooms" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: Option<u32>,
                }
                let p: P = param(params)?;
                let ((outcome, view), _) = (
                    self.mutate("Affectation automatique des salles", |pr| {
                        let ids: Vec<u32> = pr
                            .lessons
                            .iter()
                            .filter(|l| p.class_id.is_none_or(|c| pr.lesson_classes(l).contains(&c)))
                            .map(|l| l.id)
                            .collect();
                        Ok(edt_core::rooms::assign_rooms(pr, &ids))
                    })?,
                    (),
                );
                Ok(json!({ "state": view, "assigned": outcome.assigned, "unassigned": outcome.unassigned }))
            }
            "room_options" => {
                #[derive(Deserialize)]
                struct P {
                    draft: LessonDraft,
                    lesson_id: Option<u32>,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(edt_core::rooms::room_options(&o.project, &p.draft, p.lesson_id)))
            }
            // Groupes et alignements (V2.3)
            "split_population" => {
                #[derive(Deserialize)]
                struct P {
                    key: u32,
                    names: [String; 2],
                    #[serde(default)]
                    headcounts: [Option<u32>; 2],
                }
                let p: P = param(params)?;
                self.state_json("Découpage d'une population", |pr| {
                    group_ops::split_population(pr, p.key, p.names, p.headcounts).map(|_| ())
                })
            }
            "update_population" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    name: String,
                    headcount: Option<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Modification d'une population", |pr| group_ops::update_population(pr, p.id, &p.name, p.headcount))
            }
            "undivide_class" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                }
                let p: P = param(params)?;
                self.state_json("Réunion des populations d'une classe", |pr| group_ops::undivide_class(pr, p.class_id))
            }
            "split_class_in_two" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    names: [String; 2],
                    short_names: [String; 2],
                    #[serde(default)]
                    headcounts: [Option<u32>; 2],
                }
                let p: P = param(params)?;
                self.state_json("Dédoublement d'une classe", |pr| {
                    group_ops::split_class_in_two(pr, p.class_id, p.names, p.short_names, p.headcounts).map(|_| ())
                })
            }
            "upsert_group" => {
                #[derive(Deserialize)]
                struct P {
                    group: GroupDraft,
                }
                let p: P = param(params)?;
                let label = if p.group.id == 0 { "Création d'un groupe" } else { "Modification d'un groupe" };
                self.state_json(label, |pr| group_ops::upsert_group(pr, &p.group).map(|_| ()))
            }
            "group_usage" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(group_ops::group_usage(&o.project, p.id)))
            }
            "delete_group" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'un groupe", |pr| group_ops::delete_group(pr, p.id, p.confirm).map(|_| ()))
            }
            "set_group_teaching" => {
                #[derive(Deserialize)]
                struct P {
                    group_id: u32,
                    subject_id: u32,
                    teaching: Option<GroupTeaching>,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = param(params)?;
                self.state_json("Enseignement d'un groupe", |pr| {
                    group_ops::set_group_teaching(pr, p.group_id, p.subject_id, p.teaching, p.confirm)
                })
            }
            "split_teaching" => {
                #[derive(Deserialize)]
                struct P {
                    class_id: u32,
                    subject_id: u32,
                    class_weekly: u32,
                    parts: Vec<group_ops::SplitPart>,
                }
                let p: P = param(params)?;
                self.state_json("Répartition classe entière / groupes", |pr| {
                    group_ops::split_teaching(pr, p.class_id, p.subject_id, p.class_weekly, &p.parts)
                })
            }
            "upsert_alignment" => {
                #[derive(Deserialize)]
                struct P {
                    alignment: Alignment,
                }
                let p: P = param(params)?;
                let label = if p.alignment.id == 0 { "Création d'un alignement" } else { "Modification d'un alignement" };
                self.state_json(label, |pr| group_ops::upsert_alignment(pr, p.alignment).map(|_| ()))
            }
            "delete_alignment" => {
                #[derive(Deserialize)]
                struct P {
                    id: u32,
                }
                let p: P = param(params)?;
                self.state_json("Suppression d'un alignement", |pr| group_ops::delete_alignment(pr, p.id).map(|_| ()))
            }
            "alignment_problems" => {
                #[derive(Deserialize)]
                struct P {
                    alignment: Alignment,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(group_ops::alignment_problems(&o.project, &p.alignment)))
            }
            "add_aligned_session" => {
                #[derive(Deserialize)]
                struct P {
                    align_id: u32,
                    day: u8,
                    start: u32,
                    #[serde(default)]
                    locked: bool,
                    /// Salle de chaque cours (dans l'ordre des membres), facultative.
                    #[serde(default)]
                    rooms: Vec<Option<u32>>,
                }
                let p: P = param(params)?;
                // Une seule action annulable pour toute la séance.
                self.state_json("Ajout d'une séance alignée", |pr| {
                    group_ops::add_aligned_session(pr, p.align_id, p.day, p.start, p.locked, &p.rooms).map(|_| ())
                })
            }
            "preview_aligned_session" => {
                #[derive(Deserialize)]
                struct P {
                    align_id: u32,
                    day: u8,
                    start: u32,
                    #[serde(default)]
                    rooms: Vec<Option<u32>>,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(group_ops::preview_aligned_session(&o.project, p.align_id, p.day, p.start, &p.rooms)?))
            }
            "teaching_room_options" => {
                #[derive(Deserialize)]
                struct P {
                    audience: Audience,
                    subject_id: u32,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                Ok(json!(edt_core::rooms::teaching_room_options(&o.project, p.audience, p.subject_id)))
            }
            "set_group_allowed_rooms" => {
                #[derive(Deserialize)]
                struct P {
                    group_id: u32,
                    subject_id: u32,
                    rooms: Vec<u32>,
                }
                let p: P = param(params)?;
                self.state_json("Salles autorisées d'un enseignement de groupe", |pr| {
                    group_ops::set_group_allowed_rooms(pr, p.group_id, p.subject_id, p.rooms)
                })
            }
            // Validation et génération
            "precheck" => {
                #[derive(Deserialize)]
                struct P {
                    class_ids: Option<Vec<u32>>,
                    #[serde(default)]
                    mode: GenerationMode,
                }
                let p: P = param(params)?;
                let guard = lock(&self.open);
                let o = guard.as_ref().ok_or_else(no_project)?;
                let ids = p.class_ids.unwrap_or_else(|| o.project.classes.iter().map(|c| c.id).collect());
                Ok(json!(precheck_mode(&o.project, &ids, p.mode).all_issues()))
            }
            "start_generation" => {
                #[derive(Deserialize)]
                struct P {
                    class_ids: Option<Vec<u32>>,
                    time_limit_seconds: Option<u32>,
                    #[serde(default)]
                    mode: GenerationMode,
                    #[serde(default)]
                    allow_partial: bool,
                }
                let p: P = param(params)?;
                Ok(json!({ "job_id": self.start_generation_with(p.class_ids, p.time_limit_seconds, p.mode, p.allow_partial)? }))
            }
            "generation_status" => {
                #[derive(Deserialize)]
                struct P {
                    job_id: u64,
                }
                let p: P = param(params)?;
                Ok(json!(self.generation_status(p.job_id)?))
            }
            "cancel_generation" => {
                #[derive(Deserialize)]
                struct P {
                    job_id: u64,
                }
                let p: P = param(params)?;
                self.cancel_generation(p.job_id)?;
                Ok(Value::Null)
            }
            "accept_proposal" => {
                #[derive(Deserialize)]
                struct P {
                    job_id: u64,
                }
                let p: P = param(params)?;
                Ok(json!(self.accept_proposal(p.job_id)?))
            }
            "discard_proposal" => {
                #[derive(Deserialize)]
                struct P {
                    job_id: u64,
                }
                let p: P = param(params)?;
                self.discard_proposal(p.job_id)?;
                Ok(Value::Null)
            }
            other => Err(ApiError::new("METHODE_INCONNUE", format!("Commande inconnue : {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(svc: &AppService, job: u64) -> JobStatus {
        for _ in 0..600 {
            let st = svc.generation_status(job).unwrap();
            if !st.running {
                return st;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("génération trop longue");
    }

    #[test]
    fn cycle_complet_par_le_repartiteur() {
        let svc = AppService::in_memory().unwrap();
        let input = json!({"input": {"name": "Collège Test", "school_year": "2026-2027", "class_counts": [1, 1, 0, 0]}});
        let state = svc.dispatch("create_project", input).unwrap();
        let pid = state["project"]["id"].as_str().unwrap().to_string();
        assert_eq!(state["report"]["status"], "incomplete");
        // Génération en arrière-plan : le planning existant n'est pas modifié avant acceptation.
        let job = svc.dispatch("start_generation", json!({"time_limit_seconds": 10})).unwrap()["job_id"].as_u64().unwrap();
        let st = wait(&svc, job);
        assert_eq!(st.result.as_ref().unwrap().outcome, Outcome::Complete);
        assert!(svc.state().unwrap().project.lessons.is_empty());
        let state = svc.accept_proposal(job).unwrap();
        assert_eq!(state.report.status, PlanningStatus::Complete);
        assert!(state.dirty);
        svc.save().unwrap();
        // Réouverture.
        svc.dispatch("close_project", Value::Null).unwrap();
        let reopened = svc.open_project(&pid).unwrap();
        assert_eq!(reopened.project, state.project);
        assert!(!reopened.dirty);
        // Duplication.
        let dup = svc.duplicate_project(&pid, None).unwrap();
        assert_ne!(dup.id, pid);
        assert_eq!(svc.list_projects().unwrap().len(), 2);
    }

    #[test]
    fn groupes_par_le_repartiteur_annuler_retablir_et_reouverture() {
        let svc = AppService::in_memory().unwrap();
        let input = json!({"input": {"name": "Collège Groupes", "school_year": "2026-2027", "class_counts": [0, 2, 0, 0]}});
        let state = svc.dispatch("create_project", input).unwrap();
        let pid = state["project"]["id"].as_str().unwrap().to_string();
        let p0 = svc.state().unwrap().project;
        let (a, b) = (p0.classes[0].id, p0.classes[1].id);
        let lv2 = p0.subjects.iter().find(|s| s.short_name == "LV2").unwrap().id;
        // Assistant : dédoublement de 5A.
        svc.dispatch(
            "split_class_in_two",
            json!({"class_id": a, "names": ["5A gr1", "5A gr2"], "short_names": ["A1", "A2"], "headcounts": [12, 13]}),
        )
        .unwrap();
        let s1 = svc.state().unwrap();
        assert_eq!(s1.history.undo_label.as_deref(), Some("Dédoublement d'une classe"));
        assert_eq!(s1.project.class_pops(a).len(), 2);
        // Groupe commun aux deux classes : 5A-1 + 5B (classe non découpée entière).
        let a1 = s1.project.class_pops(a)[0];
        svc.dispatch("upsert_group", json!({"group": {"name": "LV2 commune", "short_name": "LV2C", "population_ids": [a1, b]}})).unwrap();
        let g = svc.state().unwrap().project.groups.iter().find(|g| g.name == "LV2 commune").unwrap().id;
        svc.dispatch("set_group_teaching", json!({"group_id": g, "subject_id": lv2, "teaching": {"weekly": 150}})).unwrap();
        let draft = json!({"class_id": a, "group_id": g, "subject_id": lv2, "day": 0, "start": 480, "duration": 60, "weeks": "both"});
        svc.dispatch("add_lesson", json!({"draft": draft})).unwrap();
        let s2 = svc.state().unwrap();
        assert_eq!(s2.project.lessons.len(), 1);
        assert_eq!(s2.report, validate(&s2.project));
        // Annuler jusqu'avant le découpage, puis tout rétablir.
        for _ in 0..4 {
            svc.undo().unwrap();
        }
        assert_eq!(svc.state().unwrap().project, p0);
        for _ in 0..4 {
            svc.redo().unwrap();
        }
        assert_eq!(svc.state().unwrap().project, s2.project);
        // Sauvegarde, réouverture, duplication.
        svc.save().unwrap();
        svc.dispatch("close_project", Value::Null).unwrap();
        let reopened = svc.open_project(&pid).unwrap();
        assert_eq!(reopened.project, s2.project);
        let dup = svc.duplicate_project(&pid, None).unwrap();
        let copy = svc.open_project(&dup.id).unwrap();
        assert_eq!(copy.project.groups, s2.project.groups);
        assert_eq!(copy.project.populations, s2.project.populations);
        assert_eq!(copy.project.lessons, s2.project.lessons);
        // Suppression expliquée avant confirmation.
        let err = svc.dispatch("delete_group", json!({"id": g})).unwrap_err();
        assert!(err.to_string().contains("1 cours"), "{err}");
    }

    #[test]
    fn finitions_salles_de_groupe_et_seance_alignee_annulables() {
        let svc = AppService::in_memory().unwrap();
        let st = svc.create_demo_groups_project().unwrap();
        let pid = st.project.id.clone();
        svc.save().unwrap();
        let p0 = svc.state().unwrap().project;
        let g = p0.groups.iter().find(|g| g.name.starts_with("LV2 espagnol")).unwrap().clone();
        let (&sid, _) = g.teachings.iter().next().unwrap();
        // Salles autorisées d'un enseignement de groupe : choix d'une salle déjà utilisée
        // par ses cours (sinon le moteur refuserait), annulable et enregistrée.
        let used = p0.lessons.iter().find(|l| l.group_id == Some(g.id)).and_then(|l| l.room_id);
        let rooms: Vec<u32> = p0
            .lessons
            .iter()
            .filter(|l| l.group_id == Some(g.id))
            .filter_map(|l| l.room_id)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert!(used.is_some());
        let opts = svc.dispatch("teaching_room_options", json!({"audience": {"kind": "group", "id": g.id}, "subject_id": sid})).unwrap();
        assert_eq!(opts.as_array().unwrap().len(), p0.rooms.len());
        svc.dispatch("set_group_allowed_rooms", json!({"group_id": g.id, "subject_id": sid, "rooms": rooms})).unwrap();
        let s1 = svc.state().unwrap();
        assert_eq!(s1.history.undo_label.as_deref(), Some("Salles autorisées d'un enseignement de groupe"));
        assert_eq!(s1.project.group(g.id).unwrap().teachings[&sid].allowed_rooms, rooms);
        svc.undo().unwrap();
        assert!(svc.state().unwrap().project.group(g.id).unwrap().teachings[&sid].allowed_rooms.is_empty());
        svc.redo().unwrap();
        svc.save().unwrap();
        svc.dispatch("close_project", Value::Null).unwrap();
        let reopened = svc.open_project(&pid).unwrap();
        assert_eq!(reopened.project.group(g.id).unwrap().teachings[&sid].allowed_rooms, rooms);
        // Séance alignée : on retire une séance de la barrette puis on la replace depuis
        // la grille (une seule action annulable).
        let a = reopened.project.alignments.iter().find(|a| a.name.starts_with("Barrette")).unwrap().clone();
        let inst: Vec<Lesson> = reopened.project.alignment_instances(a.id)[0].iter().map(|l| (*l).clone()).collect();
        svc.dispatch("delete_lesson", json!({"id": inst[0].id})).unwrap();
        let n = svc.state().unwrap().project.lessons.len();
        let room_list: Vec<Option<u32>> = inst.iter().map(|l| l.room_id).collect();
        let pv = svc
            .dispatch("preview_aligned_session", json!({"align_id": a.id, "day": inst[0].day, "start": inst[0].start, "rooms": room_list}))
            .unwrap();
        assert!(pv["refusal"].is_null(), "{pv}");
        assert_eq!(pv["members"].as_array().unwrap().len(), 2);
        let depth = svc.state().unwrap().history.undo_depth;
        svc.dispatch("add_aligned_session", json!({"align_id": a.id, "day": inst[0].day, "start": inst[0].start, "rooms": room_list}))
            .unwrap();
        let s2 = svc.state().unwrap();
        assert_eq!(s2.project.lessons.len(), n + 2);
        assert_eq!(s2.history.undo_depth, depth + 1, "une seule action");
        assert_eq!(s2.report.error_count, 0);
        svc.undo().unwrap();
        assert_eq!(svc.state().unwrap().project.lessons.len(), n);
    }

    #[test]
    fn parcours_simplifie_par_le_repartiteur() {
        let svc = AppService::in_memory().unwrap();
        let pv = svc.dispatch("simple_setup_preview", json!({"name": "Collège Simple", "counts": [2, 0, 2, 0]})).unwrap();
        assert_eq!(pv["class_names"].as_array().unwrap().len(), 4);
        assert!(svc.state().is_none(), "l'aperçu n'ouvre aucun projet");
        assert_eq!(svc.list_projects().unwrap().len(), 0, "rien n'est créé par l'aperçu");
        let st = svc.dispatch("create_simple_project", json!({"name": "Collège Simple", "counts": [2, 0, 2, 0]})).unwrap();
        let pid = st["project"]["id"].as_str().unwrap().to_string();
        assert_eq!(svc.list_projects().unwrap().len(), 1, "créé et enregistré en une opération");
        let s0 = svc.state().unwrap();
        assert!(!s0.history.can_undo);
        assert!(s0.project.school_year.contains('-'));
        let rep = svc.dispatch("staffing_report", Value::Null).unwrap();
        assert_eq!(rep["teachings_assigned"], rep["teachings_total"]);
        // Attribuer 6A en mathématiques à un nouveau professeur, puis recalculer : l'attribution reste.
        let math = s0.project.subjects.iter().find(|s| s.short_name == "MATH").unwrap().id;
        let c6a = s0.project.classes[0].id;
        svc.dispatch("add_subject_teacher", json!({"subject_id": math})).unwrap();
        let t2 = svc.state().unwrap().project.teachers.iter().find(|t| t.name == "Mathématiques 2").unwrap().id;
        svc.dispatch("assign_teaching", json!({"class_id": c6a, "subject_id": math, "teacher_id": t2})).unwrap();
        let plan = svc.dispatch("plan_staffing", json!({"options": {"keep_existing": false}})).unwrap();
        assert!(plan["changes"].as_array().unwrap().iter().all(|c| c["audience"]["id"] != json!(c6a) || c["subject_id"] != json!(math)));
        svc.dispatch("recompute_staffing", json!({"options": {"keep_existing": false}})).unwrap();
        assert_eq!(svc.state().unwrap().project.assigned_teacher(c6a, math), Some(t2));
        // Nombre de classes : aperçu puis application, une seule action annulable.
        let cpv = svc.dispatch("class_count_preview", json!({"counts": [3, 0, 2, 0]})).unwrap();
        assert_eq!(cpv["added"], json!(["6C"]));
        let n = svc.state().unwrap().project.classes.len();
        svc.dispatch("apply_class_counts", json!({"counts": [3, 0, 2, 0]})).unwrap();
        let s2 = svc.state().unwrap();
        assert_eq!(s2.project.classes.len(), n + 1);
        assert_eq!(s2.history.undo_label.as_deref(), Some("Modification du nombre de classes"));
        svc.undo().unwrap();
        assert_eq!(svc.state().unwrap().project.classes.len(), n);
        svc.redo().unwrap();
        svc.save().unwrap();
        svc.dispatch("close_project", Value::Null).unwrap();
        let reopened = svc.open_project(&pid).unwrap();
        assert_eq!(reopened.project, s2.project);
    }

    #[test]
    fn demonstration_groupes() {
        let svc = AppService::in_memory().unwrap();
        let st = svc.create_demo_groups_project().unwrap();
        assert_eq!(st.report.status, PlanningStatus::Complete, "{:?}", st.report.issues.iter().take(3).collect::<Vec<_>>());
        assert!(st.report.teachers_ready);
        assert!(!st.project.alignments.is_empty());
    }

    #[test]
    fn import_en_erreur_n_ecrase_pas_le_projet_ouvert() {
        let svc = AppService::in_memory().unwrap();
        let state = svc.create_demo_project().unwrap();
        let before = svc.state().unwrap().project;
        assert_eq!(before, state.project);
        let err = svc.dispatch("import_project_json", json!({"content": "{ pas du json"})).unwrap_err();
        assert_eq!(err.code, "IMPORT_INVALIDE");
        let err = svc.dispatch("import_project_json", json!({"content": "{\"format\": \"autre\"}"})).unwrap_err();
        assert_eq!(err.code, "IMPORT_INVALIDE");
        assert_eq!(svc.state().unwrap().project, before);
        assert_eq!(svc.list_projects().unwrap().len(), 1);
        // Export puis import valide : nouveau projet, le projet ouvert reste le même.
        let exported = svc.dispatch("export_project_json", Value::Null).unwrap();
        let summary = svc.dispatch("import_project_json", json!({"content": exported["content"]})).unwrap();
        assert_ne!(summary["id"], before.id.as_str());
        assert_eq!(svc.state().unwrap().project, before);
        assert_eq!(svc.list_projects().unwrap().len(), 2);
        let imported = svc.open_project(summary["id"].as_str().unwrap()).unwrap();
        assert_eq!(imported.project.lessons, before.lessons);
        assert_eq!(imported.report.status, PlanningStatus::Complete);
    }

    #[test]
    fn import_et_ouverture_d_un_projet_v1() {
        let svc = AppService::in_memory().unwrap();
        let open = svc.create_demo_project().unwrap().project;
        let v1 = include_str!("../../edt-core/tests/fixtures/projet-v1.edt.json");
        let summary = svc.import_json(v1).unwrap();
        assert_eq!(svc.state().unwrap().project, open, "l'import ne touche pas le projet ouvert");
        let st = svc.open_project(&summary.id).unwrap();
        assert!(st.project.teachers.is_empty());
        assert_eq!(st.project.lessons.len(), 107);
        assert!(!st.report.teachers_ready);
        let job = svc.start_generation(None, Some(10), GenerationMode::ClassesOnly).unwrap();
        let res = wait(&svc, job).result.unwrap();
        assert!(res.proposal.is_some() || res.outcome != Outcome::Complete);
    }

    #[test]
    fn deplacement_refuse_par_le_service() {
        let svc = AppService::in_memory().unwrap();
        let state = svc.create_demo_project().unwrap();
        let l = state.project.lessons[0].clone();
        let other = state
            .project
            .lessons
            .iter()
            .find(|x| x.class_id == l.class_id && x.id != l.id && x.weeks == WeekPattern::Both && x.day != l.day)
            .unwrap()
            .clone();
        let err = svc.dispatch("move_lesson", json!({"id": l.id, "day": other.day, "start": other.start})).unwrap_err();
        assert!(err.message.starts_with("Modification refusée"), "{}", err.message);
        let after = svc.state().unwrap();
        assert_eq!(after.project.lesson(l.id), Some(&l));
        assert!(!after.dirty);
    }

    #[test]
    fn proposition_refusee_si_projet_modifie() {
        let svc = AppService::in_memory().unwrap();
        svc.dispatch("create_project", json!({"input": {"name": "C", "school_year": "2026", "class_counts": [1, 0, 0, 0]}})).unwrap();
        let job = svc.start_generation(None, Some(10), GenerationMode::ClassesOnly).unwrap();
        wait(&svc, job);
        svc.dispatch("rename_class", json!({"id": svc.state().unwrap().project.classes[0].id, "name": "6 Bleue"})).unwrap();
        assert_eq!(svc.accept_proposal(job).unwrap_err().code, "PROJET_MODIFIE");
    }

    #[test]
    fn resultat_d_un_ancien_projet_jamais_applique() {
        let svc = AppService::in_memory().unwrap();
        let a =
            svc.dispatch("create_project", json!({"input": {"name": "A", "school_year": "2026", "class_counts": [1, 0, 0, 0]}})).unwrap();
        let a_id = a["project"]["id"].as_str().unwrap().to_string();
        let job = svc.start_generation(None, Some(10), GenerationMode::ClassesOnly).unwrap();
        // Changement de projet pendant (ou après) la génération.
        let b =
            svc.dispatch("create_project", json!({"input": {"name": "B", "school_year": "2026", "class_counts": [1, 0, 0, 0]}})).unwrap();
        assert_eq!(svc.job_count(), 0, "les générations de l'ancien projet sont libérées");
        assert!(svc.generation_status(job).is_err());
        assert!(svc.accept_proposal(job).is_err());
        let st = svc.state().unwrap();
        assert_eq!(st.project.id, b["project"]["id"].as_str().unwrap());
        assert!(st.project.lessons.is_empty());
        // Retour au projet A : toujours rien d'appliqué.
        let a2 = svc.open_project(&a_id).unwrap();
        assert!(a2.project.lessons.is_empty());
    }

    #[test]
    fn resultat_d_un_autre_projet_refuse_meme_si_le_job_subsiste() {
        let svc = AppService::in_memory().unwrap();
        svc.dispatch("create_project", json!({"input": {"name": "A", "school_year": "2026", "class_counts": [1, 0, 0, 0]}})).unwrap();
        let job = svc.start_generation(None, Some(10), GenerationMode::ClassesOnly).unwrap();
        wait(&svc, job);
        // Remplacement direct du projet ouvert sans passer par set_open (garde-fou).
        {
            let mut g = lock(&svc.open);
            g.as_mut().unwrap().project.id = "autre".into();
        }
        let err = svc.generation_status(job).unwrap_err();
        assert_eq!(err.code, "GENERATION_AUTRE_PROJET");
        assert_eq!(svc.job_count(), 0);
    }

    #[test]
    fn fermeture_annule_la_generation_et_rejet_conserve_les_cours() {
        let svc = AppService::in_memory().unwrap();
        let st = svc.create_demo_project().unwrap();
        let pid = st.project.id.clone();
        let lessons = st.project.lessons.clone();
        assert!(!lessons.is_empty());
        let job = svc.start_generation(None, Some(30), GenerationMode::WithTeachers).unwrap();
        let ctrl = lock(&svc.jobs).get(&job).unwrap().ctrl.clone();
        svc.dispatch("close_project", Value::Null).unwrap();
        assert!(ctrl.is_cancelled());
        assert_eq!(svc.job_count(), 0);
        // Réouverture : cours enregistrés intacts ; une proposition rejetée ne les touche pas.
        let st = svc.open_project(&pid).unwrap();
        assert_eq!(st.project.lessons, lessons);
        let job = svc.start_generation(None, Some(10), GenerationMode::WithTeachers).unwrap();
        wait(&svc, job);
        svc.discard_proposal(job).unwrap();
        assert_eq!(svc.job_count(), 0);
        assert_eq!(svc.state().unwrap().project.lessons, lessons);
        svc.dispatch("close_project", Value::Null).unwrap();
        assert_eq!(svc.open_project(&pid).unwrap().project.lessons, lessons);
    }

    #[test]
    fn annuler_retablir() {
        let svc = AppService::in_memory().unwrap();
        let s0 = svc.create_demo_project().unwrap();
        assert!(!s0.history.can_undo);
        let p0 = s0.project.clone();
        let l = p0.lessons[0].clone();
        let check = |st: &StateView| assert_eq!(st.report, validate(&st.project), "rapport cohérent");
        // Suppression, création, déplacement invalide (refusé : pas d'historique), verrou.
        svc.dispatch("delete_lesson", json!({"id": l.id})).unwrap();
        let s1 = svc.state().unwrap();
        assert!(s1.history.can_undo);
        assert_eq!(s1.history.undo_label.as_deref(), Some("Suppression d'un cours"));
        assert!(s1.dirty);
        let draft = json!({"class_id": l.class_id, "subject_id": l.subject_id, "day": l.day, "start": l.start, "duration": l.duration, "weeks": l.weeks, "locked": false});
        svc.dispatch("add_lesson", json!({"draft": draft})).unwrap();
        let depth = svc.state().unwrap().history.undo_depth;
        assert!(svc.dispatch("move_lesson", json!({"id": p0.lessons[1].id, "day": 9, "start": 0})).is_err());
        assert_eq!(svc.state().unwrap().history.undo_depth, depth, "un refus n'est pas une action");
        let added = svc.state().unwrap().project.lessons.iter().map(|x| x.id).max().unwrap();
        svc.dispatch("set_locked", json!({"id": added, "locked": true})).unwrap();
        // Affectation.
        let c = p0.classes[0].id;
        let (&sid, _) = p0.classes[0].assignments.iter().next().unwrap();
        svc.dispatch("set_assignment", json!({"class_id": c, "subject_id": sid, "teacher_id": null})).unwrap();
        let s4 = svc.state().unwrap();
        check(&s4);
        assert!(!s4.report.teachers_ready);
        // Annulations successives jusqu'à l'état initial.
        let u = svc.undo().unwrap();
        check(&u);
        assert!(u.report.teachers_ready, "affectation restaurée avec sa validation");
        assert_eq!(u.history.redo_label.as_deref(), Some("Modification d'une affectation"));
        svc.undo().unwrap();
        svc.undo().unwrap();
        let back = svc.undo().unwrap();
        assert_eq!(back.project, p0);
        assert!(!back.dirty, "retour à l'état enregistré");
        assert!(!back.history.can_undo);
        assert!(svc.undo().is_err());
        // Rétablir tout.
        for _ in 0..4 {
            svc.redo().unwrap();
        }
        assert_eq!(svc.state().unwrap().project, s4.project);
        assert!(svc.redo().is_err());
        // Une nouvelle action vide la pile « rétablir ».
        svc.undo().unwrap();
        svc.dispatch("rename_class", json!({"id": c, "name": "6 Rouge"})).unwrap();
        assert!(!svc.state().unwrap().history.can_redo);
    }

    #[test]
    fn acceptation_annulable_en_une_seule_action() {
        let svc = AppService::in_memory().unwrap();
        svc.dispatch("create_project", json!({"input": {"name": "C", "school_year": "2026", "class_counts": [1, 1, 0, 0]}})).unwrap();
        let before = svc.state().unwrap().project;
        let job = svc.start_generation(None, Some(10), GenerationMode::ClassesOnly).unwrap();
        wait(&svc, job);
        let st = svc.accept_proposal(job).unwrap();
        assert_eq!(st.report.status, PlanningStatus::Complete);
        assert_eq!(st.history.undo_label.as_deref(), Some("Acceptation d'une génération"));
        assert_eq!(st.history.undo_depth, 1);
        let u = svc.undo().unwrap();
        assert_eq!(u.project, before);
        assert_eq!(u.report.status, PlanningStatus::Incomplete);
        let r = svc.redo().unwrap();
        assert_eq!(r.project, st.project);
        assert_eq!(r.report.status, PlanningStatus::Complete);
        // L'historique est propre au projet : vidé à la réouverture.
        svc.save().unwrap();
        let id = r.project.id.clone();
        let reopened = svc.open_project(&id).unwrap();
        assert!(!reopened.history.can_undo && !reopened.history.can_redo);
        assert_eq!(reopened.project, r.project);
    }

    #[test]
    fn generation_partielle_par_le_service() {
        let svc = AppService::in_memory().unwrap();
        let p = edt_core::benchsets::bench_set("impossible-16").unwrap().project;
        let summary = svc.import_json(&edt_core::format::export_json(&p)).unwrap();
        svc.open_project(&summary.id).unwrap();
        let job = svc.start_generation(None, Some(20), GenerationMode::WithTeachers).unwrap();
        let r = wait(&svc, job).result.unwrap();
        assert_eq!(r.outcome, Outcome::Infeasible);
        assert!(r.partial_available && r.proposal.is_none());
        let job = svc.start_generation_with(None, Some(20), GenerationMode::WithTeachers, true).unwrap();
        let r = wait(&svc, job).result.unwrap();
        assert_eq!(r.outcome, Outcome::Partial, "{}", r.message);
        let before = svc.state().unwrap().project;
        let st = svc.accept_proposal(job).unwrap();
        let excluded = &r.excluded[0].class_ids;
        let keep = |x: &Project| -> Vec<Lesson> { x.lessons.iter().filter(|l| excluded.contains(&l.class_id)).cloned().collect() };
        assert_eq!(keep(&st.project), keep(&before));
        assert_eq!(st.report.error_count, 0);
    }

    #[test]
    fn salles_persistance_annuler_retablir() {
        let svc = AppService::in_memory().unwrap();
        let st = svc.create_demo_rooms_project().unwrap();
        let p0 = st.project.clone();
        assert!(p0.settings.rooms.enabled && p0.rooms.len() >= 10);
        assert!(p0.classes.iter().all(|c| c.headcount.is_some()));
        assert_eq!(st.report.error_count, 0, "{:?}", st.report.errors().collect::<Vec<_>>());
        let with_room = p0.lessons.iter().filter(|l| l.room_id.is_some()).count();
        assert!(with_room > p0.lessons.len() * 9 / 10, "{with_room}/{}", p0.lessons.len());
        // Sauvegarde et réouverture : salles, effectifs, besoins et salles des cours relus.
        svc.dispatch("close_project", Value::Null).unwrap();
        let back = svc.open_project(&p0.id).unwrap();
        assert_eq!(back.project, p0);
        // Retrait de la salle d'un cours puis annuler / rétablir.
        let l = p0.lessons.iter().find(|l| l.room_id.is_some()).unwrap().clone();
        svc.dispatch("set_lesson_room", json!({"id": l.id, "room_id": null})).unwrap();
        let s1 = svc.state().unwrap();
        assert!(s1.report.issues.iter().any(|i| i.code == codes::SALLE_MANQUANTE && i.lesson_ids == vec![l.id]));
        assert_eq!(s1.history.undo_label.as_deref(), Some("Affectation d'une salle"));
        assert_eq!(svc.undo().unwrap().project, p0);
        svc.redo().unwrap();
        // Réaffectation automatique des salles des cours placés.
        let r = svc.dispatch("assign_rooms", json!({"class_id": l.class_id})).unwrap();
        assert_eq!(r["assigned"], 1);
        // Suppression d'une salle utilisée : confirmation, puis plus aucune référence.
        let rid = l.room_id.unwrap();
        let err = svc.dispatch("delete_room", json!({"id": rid})).unwrap_err();
        assert_eq!(err.code, codes::CONFIRMATION_REQUISE);
        svc.dispatch("delete_room", json!({"id": rid, "confirm": true})).unwrap();
        let st = svc.state().unwrap();
        assert!(st.project.lessons.iter().all(|x| x.room_id != Some(rid)));
        assert_eq!(st.report.error_count, 0);
        svc.undo().unwrap();
        assert!(svc.state().unwrap().project.room(rid).is_some());
        // Export / import JSON avec salles.
        svc.save().unwrap();
        let exported = svc.dispatch("export_project_json", Value::Null).unwrap();
        let summary = svc.import_json(exported["content"].as_str().unwrap()).unwrap();
        let imported = svc.open_project(&summary.id).unwrap();
        assert_eq!(imported.project.rooms, svc.state().unwrap().project.rooms);
        assert_eq!(imported.project.lessons.len(), p0.lessons.len());
    }
}
