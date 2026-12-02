//! Génération automatique des emplois du temps.
//!
//! # Méthode (V2)
//!
//! Recherche arborescente **complète** avec retour arrière, menée simultanément sur
//! toutes les classes qui partagent des professeurs.
//!
//! - **Décomposition** : en mode « avec professeurs », les classes du périmètre sont
//!   regroupées en *composantes* : deux classes sont dans la même composante si un même
//!   professeur y enseigne (fermeture transitive). Les composantes sont indépendantes et
//!   résolues l'une après l'autre ; une composante est résolue **globalement** (toutes ses
//!   classes ensemble), ce qui traite les contraintes entre classes. En mode « classes
//!   seules » (V1), chaque classe est sa propre composante et les professeurs sont ignorés.
//! - **Variables** : pour chaque enseignement (classe, matière), les séances restant à
//!   placer (durée, occurrence toutes/paire/impaire, jour, début) jusqu'à atteindre
//!   exactement le volume du cycle (une séance hebdomadaire compte double).
//! - **Choix de variable** : MRV — l'enseignement ayant le moins de placements possibles
//!   dans l'état courant (classe ET professeur), départage par le volume restant. Les
//!   compteurs sont mis en cache et recalculés uniquement pour les enseignements de la
//!   classe et du professeur touchés par le dernier placement.
//! - **Choix de valeur** : score heuristique des préférences (séances hebdomadaires,
//!   répartition sur la semaine, compacité, équilibre paire/impaire, charge journalière du
//!   professeur).
//! - **Élagage valide** (ne retire aucune solution) : masques de bits `u128` par semaine et
//!   jour pour chaque classe et chaque professeur (chevauchements, créneaux fermés,
//!   indisponibilités) ; durées et heures de fin autorisées ; pause déjeuner des classes (et
//!   des professeurs si la règle est activée), propriété monotone ; atteignabilité exacte du
//!   reste ; capacité libre restante de la classe et du professeur touchés.
//! - **Brisure de symétrie** : séances d'un même enseignement dans un ordre canonique strict.
//! - **Redémarrages** : limite de nœuds doublée à chaque tour, ordre de valeurs perturbé.
//!   Chaque tour est complet : un tour terminé sans solution et sans atteindre sa limite
//!   **démontre** l'impossibilité. Une limite de temps n'est jamais présentée comme une
//!   preuve.
//! - **Composantes bloquées** : si les contrôles préalables démontrent qu'une composante
//!   n'a pas de solution complète (classe ou professeur), elle est signalée avec ses
//!   classes et ses professeurs. La génération s'arrête, sauf demande explicite de
//!   génération partielle (`allow_partial`) : les autres composantes sont alors générées et
//!   le planning actuel des classes exclues est conservé.
//! - **Amélioration** (phase 2, après une solution complète de toutes les composantes) :
//!   recherche locale ([`crate::optimize`]) sur le score pondéré des préférences
//!   ([`crate::metrics`]). La meilleure solution complète est conservée ; une proposition
//!   améliorée n'est retenue que si elle est valide et de score inférieur ou égal.
//!
//! **Compromis** : la recherche reste exacte et sans dépendance externe, mais le retour
//! arrière chronologique peut s'enliser sur de grandes composantes très contraintes (pas
//! d'apprentissage de conflits comme un solveur CP-SAT/SAT). Dans ce cas le résultat est
//! « limite de temps atteinte », jamais un faux diagnostic d'impossibilité.
//!
//! Chaque proposition est vérifiée par le validateur indépendant ([`crate::validate`])
//! avant d'être présentée.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::issues::{codes, Issue, Severity};
use crate::metrics::{quality, quality_classes, QualityMetrics};
use crate::model::*;
use crate::optimize::{optimize, OptRequest, OptStop, PlacedLesson};
use crate::precheck::{is_teacher_code, precheck_mode, TeacherCapacity};
use crate::time::{fmt_duration, Minutes};
use crate::validate::{check_locked_preserved, validate, Report};

pub use crate::model::GenerationMode;

/// Paramètres d'une génération.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GenerationRequest {
    /// Classes à générer (`None` = toutes). Les autres classes sont conservées telles quelles.
    #[serde(default)]
    pub class_ids: Option<Vec<u32>>,
    /// Limite de temps en millisecondes : couvre la recherche **et** l'amélioration.
    pub time_limit_ms: u64,
    #[serde(default)]
    pub mode: GenerationMode,
    /// Génération partielle explicite : si l'impossibilité est démontrée pour certaines
    /// composantes (classes liées par des professeurs communs), générer les autres et
    /// conserver tel quel le planning actuel des classes exclues. Sans cette option, une
    /// telle impossibilité arrête la génération (aucune proposition) en indiquant que la
    /// génération partielle est possible.
    #[serde(default)]
    pub allow_partial: bool,
    /// Effort d'amélioration après la première solution complète : itérations par séance
    /// déplaçable (`None` = valeur par défaut, `Some(0)` = pas d'amélioration).
    #[serde(default)]
    pub optimization_effort: Option<u64>,
}

/// Effort d'amélioration par défaut (itérations par séance déplaçable).
pub const DEFAULT_OPTIMIZATION_EFFORT: u64 = 50_000;

/// Suivi partagé (progression, annulation) entre le fil de calcul et l'interface.
#[derive(Debug, Default)]
pub struct Progress {
    pub nodes: AtomicU64,
    pub classes_done: AtomicU32,
    pub classes_total: AtomicU32,
    /// Phase : 0 = recherche d'une solution complète, 1 = amélioration des préférences.
    pub phase: AtomicU32,
}

#[derive(Clone, Debug, Default)]
pub struct GenerationControl {
    pub cancel: Arc<AtomicBool>,
    pub progress: Arc<Progress>,
}

impl GenerationControl {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Résultat global, distinguant explicitement les cas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Solution complète, vérifiée valide.
    Complete,
    /// Proposition partielle : des heures restent non placées ; pour chaque classe
    /// incomplète, l'impossibilité d'une solution complète a été démontrée.
    Partial,
    /// Impossibilité démontrée (contrôles préalables ou recherche exhaustive) sans proposition utile.
    Infeasible,
    /// Limite de temps atteinte sans solution complète (ce n'est PAS une preuve d'impossibilité).
    TimeLimit,
    /// Génération annulée par l'utilisateur.
    Cancelled,
    /// Mode avec salles : la recherche s'est terminée sans solution complète, mais le
    /// choix des salles n'étant pas exhaustif, ce n'est PAS une preuve d'impossibilité.
    NotFound,
    /// Incohérence interne détectée par le validateur indépendant (aucune proposition).
    InternalError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassStatus {
    Complete,
    Infeasible,
    TimeLimit,
    Cancelled,
    NotSearched,
    /// Mode avec salles : aucune solution trouvée, sans preuve d'impossibilité.
    Unproven,
    /// Exclue d'une génération partielle (impossibilité démontrée) : planning actuel conservé.
    Excluded,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unplaced {
    pub subject_id: u32,
    pub minutes: Minutes,
    /// Groupe concerné (V2.3), sinon classe entière.
    #[serde(default)]
    pub group_id: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClassResult {
    pub class_id: u32,
    pub class_name: String,
    pub status: ClassStatus,
    /// Heures non placées sur le cycle (proposition partielle).
    pub unplaced: Vec<Unplaced>,
    pub unplaced_total: Minutes,
    pub nodes: u64,
    pub elapsed_ms: u64,
    pub explanation: String,
    /// Nombre de classes résolues conjointement avec celle-ci (composante).
    #[serde(default)]
    pub component_size: usize,
}

/// Cours proposés pour l'ensemble du projet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposal {
    pub lessons: Vec<Lesson>,
    pub next_id: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenerationResult {
    pub outcome: Outcome,
    pub mode: GenerationMode,
    pub title: String,
    pub message: String,
    pub classes: Vec<ClassResult>,
    /// Problèmes détectés par les contrôles préalables.
    pub precheck: Vec<Issue>,
    pub proposal: Option<Proposal>,
    /// Validation indépendante de la proposition.
    pub report: Option<Report>,
    pub elapsed_ms: u64,
    pub nodes: u64,
    /// Vrai seulement en mode « avec professeurs » quand tous les enseignements du
    /// périmètre ont un professeur compatible : condition pour parler d'emploi du temps
    /// complet avec professeurs.
    pub teachers_complete: bool,
    /// Temps écoulé jusqu'à la première solution complète (toutes les composantes
    /// recherchées), si elle a été trouvée.
    #[serde(default)]
    pub first_complete_ms: Option<u64>,
    /// Groupes de classes exclus : impossibilité démontrée par les contrôles préalables.
    #[serde(default)]
    pub excluded: Vec<ExcludedGroup>,
    /// Vrai si une génération partielle (`allow_partial`) produirait une proposition pour
    /// les autres classes.
    #[serde(default)]
    pub partial_available: bool,
    /// Professeurs dont la charge dépasse les disponibilités.
    #[serde(default)]
    pub capacity: Vec<TeacherCapacity>,
    /// Bilan de la phase d'amélioration.
    #[serde(default)]
    pub optimization: Option<OptimizationSummary>,
    /// Comparaison du planning actuel (au lancement) et de la proposition.
    #[serde(default)]
    pub comparison: Option<Comparison>,
    /// Vrai seulement si la proposition est complète pour toutes les classes du périmètre
    /// (aucune heure restante, aucune classe exclue).
    #[serde(default)]
    pub proposal_complete: bool,
    /// Mode avec salles : cours du périmètre restés sans salle dans la proposition.
    #[serde(default)]
    pub rooms_missing: usize,
}

/// Classes exclues d'une génération : impossibilité démontrée pour leur composante.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExcludedGroup {
    pub class_ids: Vec<u32>,
    pub class_names: Vec<String>,
    /// Professeurs à l'origine de l'impossibilité (s'il y en a).
    pub teacher_ids: Vec<u32>,
    pub teacher_names: Vec<String>,
    pub reasons: Vec<String>,
    /// Planning actuel de ces classes, conservé à l'identique si la proposition est acceptée.
    pub kept_lessons: usize,
    pub kept_minutes: Minutes,
    /// Heures non placées (cycle) dans ce planning conservé.
    pub remaining_minutes: Minutes,
}

/// Bilan de l'amélioration (somme sur les composantes complètes).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OptimizationSummary {
    /// Score pondéré de la première solution complète.
    pub initial_score: u64,
    /// Score de la proposition (jamais supérieur au score initial).
    pub final_score: u64,
    pub iterations: u64,
    pub improvements: u64,
    pub stop: OptStop,
    /// Vrai si l'amélioration a été écartée par le contrôle de sécurité final.
    pub reverted: bool,
}

impl Default for OptimizationSummary {
    fn default() -> Self {
        OptimizationSummary { initial_score: 0, final_score: 0, iterations: 0, improvements: 0, stop: OptStop::Nothing, reverted: false }
    }
}

/// Indicateurs d'un planning (actuel ou proposé).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanSide {
    /// Violations de contraintes obligatoires.
    pub errors: usize,
    pub placed_minutes: Minutes,
    pub remaining_minutes: Minutes,
    pub metrics: QualityMetrics,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comparison {
    pub current: PlanSide,
    pub proposed: PlanSide,
}

// ------------------------------------------------------------------ moteur

#[derive(Clone, Copy, Debug)]
struct Cand {
    dur: Minutes,
    day: usize,
    start: Minutes,
    mask: u128,
}

/// Nombre maximal de cours d'une unité (séance alignée).
const MAXM: usize = crate::group_ops::MAX_ALIGNED;
const NO_ROOM: u16 = u16::MAX;

/// Un cours d'une unité de recherche : un enseignement (public, matière).
#[derive(Clone)]
struct Member {
    audience: Audience,
    /// Classe de rattachement du public (affichage, cours produits).
    class_id: u32,
    subject_id: u32,
    /// Populations élémentaires (indices) occupées par le cours.
    pops: Vec<usize>,
    teacher: Option<usize>,
    /// Salles compatibles (indices), par ordre de préférence.
    rooms: Vec<usize>,
    /// Le cours doit recevoir une salle (mode avec salles, ou salle imposée).
    needs_room: bool,
    /// Cours existant replacé (salle imposée seule, ou position verrouillée seule en mode
    /// avec salles) : son identifiant est conservé.
    origin: Option<u32>,
}

/// Unité de recherche : séances d'un enseignement, ou séances alignées (V2.3) dont tous
/// les cours sont placés ensemble au même jour, à la même heure, avec la même durée et les
/// mêmes semaines.
struct Unit {
    members: Vec<Member>,
    remaining: Minutes,
    cands: Vec<Cand>,
    /// reach[k] : un reste de k pas est atteignable avec les durées autorisées.
    reach: Vec<bool>,
    /// Occurrence imposée (cours existant replacé, alignement).
    only_pat: Option<Pat>,
    /// Alignement des séances de l'unité.
    align: Option<u32>,
    /// Membres incompatibles entre eux (élèves ou professeur communs) : aucune position
    /// n'est possible (l'épuisement est alors une preuve).
    impossible: bool,
    /// Un cours au moins doit recevoir une salle (calculé à la construction).
    rooms_needed: bool,
}

impl Unit {
    fn needs_room(&self) -> bool {
        self.rooms_needed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pat {
    Both = 0,
    Even = 1,
    Odd = 2,
}

const PATS: [Pat; 3] = [Pat::Both, Pat::Even, Pat::Odd];

impl Pat {
    fn weeks(self) -> &'static [usize] {
        match self {
            Pat::Both => &[0, 1],
            Pat::Even => &[0],
            Pat::Odd => &[1],
        }
    }
    fn mult(self) -> Minutes {
        if self == Pat::Both {
            2
        } else {
            1
        }
    }
    fn to_pattern(self) -> WeekPattern {
        match self {
            Pat::Both => WeekPattern::Both,
            Pat::Even => WeekPattern::Even,
            Pat::Odd => WeekPattern::Odd,
        }
    }
    fn of(w: WeekPattern) -> Pat {
        match w {
            WeekPattern::Both => Pat::Both,
            WeekPattern::Even => Pat::Even,
            WeekPattern::Odd => Pat::Odd,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Move {
    unit: usize,
    cand: usize,
    pat: Pat,
    /// Salle choisie pour chaque cours de l'unité (`NO_ROOM` = aucune).
    rooms: [u16; MAXM],
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Status {
    Found,
    Exhausted,
    NodeLimit,
    Deadline,
    Cancelled,
}

#[derive(Clone, Copy)]
struct LunchMasks {
    window: u128,
    min_slots: u32,
}

impl LunchMasks {
    /// Une journée avec au moins un cours doit garder `min_slots` créneaux libres
    /// consécutifs dans la fenêtre. Monotone : ajouter un cours ne rétablit jamais la pause.
    fn ok(&self, m: u128) -> bool {
        if m == 0 {
            return true;
        }
        let mut free = !m & self.window;
        for _ in 1..self.min_slots {
            free &= free >> 1;
        }
        free != 0
    }
}

fn bits(from_slot: u32, to_slot: u32) -> u128 {
    if to_slot <= from_slot {
        return 0;
    }
    let width = to_slot - from_slot;
    let m = if width >= 128 { u128::MAX } else { (1u128 << width) - 1 };
    m << from_slot
}

type Week2<T> = [Vec<T>; 2];

struct Search<'a> {
    step: Minutes,
    day_ids: Vec<u8>,
    day_open: Vec<u128>,
    day_start_slot: Vec<u32>,
    /// Populations élémentaires de la composante (clés) et leur occupation (V2.3 : une
    /// classe non découpée est une population).
    pop_ids: Vec<u32>,
    pocc: Vec<Week2<u128>>,
    pload: Vec<Week2<Minutes>>,
    pweek: Vec<[Minutes; 2]>,
    prem: Vec<Minutes>,
    tocc: Vec<Week2<u128>>,
    tavail: Vec<Week2<u128>>,
    tload: Vec<Week2<Minutes>>,
    trem: Vec<Minutes>,
    units: Vec<Unit>,
    pop_units: Vec<Vec<usize>>,
    teacher_units: Vec<Vec<usize>>,
    unit_day: Vec<Week2<u8>>,
    last_key: Vec<Option<usize>>,
    count: Vec<usize>,
    dirty: Vec<bool>,
    lunch: LunchMasks,
    tlunch: Option<LunchMasks>,
    total_rem: Minutes,
    placed: Vec<Move>,
    placed_minutes: Minutes,
    best: Vec<Move>,
    best_minutes: Minutes,
    nodes: u64,
    node_limit: u64,
    /// Alternatives de salles explorées (sinon : première salle libre seulement, tours
    /// rapides du début ; une recherche épuisée n'y prouve alors rien).
    room_alts: bool,
    deadline: Instant,
    ctrl: &'a GenerationControl,
    rng: u64,
    noise: bool,
    partial: bool,
    room_ids: Vec<u32>,
    rocc: Vec<Week2<u128>>,
    ravail: Vec<Week2<u128>>,
    room_units: Vec<Vec<usize>>,
    /// Classe d'équivalence statique des salles (disponibilités et cours candidats).
    room_class: Vec<usize>,
}

impl<'a> Search<'a> {
    fn room_free(&self, r: usize, c: &Cand, pat: Pat) -> bool {
        pat.weeks().iter().all(|&w| self.rocc[r][w][c.day] & c.mask == 0 && c.mask & !self.ravail[r][w][c.day] == 0)
    }

    /// Affectations de salles (une par cours de l'unité qui en exige une, toutes
    /// distinctes), compatibles, disponibles et libres, dans l'ordre de préférence. Avec
    /// `dedup`, les salles interchangeables (même classe statique, même occupation, non
    /// choisies par un autre cours de l'unité) ne sont essayées qu'une fois : échanger deux
    /// telles salles transforme une solution en une autre, la recherche reste exhaustive.
    #[allow(clippy::too_many_arguments)]
    fn room_combos(&self, u: usize, c: &Cand, pat: Pat, k: usize, cur: &mut [u16; MAXM], out: &mut Vec<[u16; MAXM]>, limit: usize) {
        if out.len() >= limit {
            return;
        }
        let unit = &self.units[u];
        if k == unit.members.len() {
            out.push(*cur);
            return;
        }
        let m = &unit.members[k];
        if !m.needs_room {
            cur[k] = NO_ROOM;
            self.room_combos(u, c, pat, k + 1, cur, out, limit);
            return;
        }
        let mut tried: Vec<usize> = vec![];
        for &r in &m.rooms {
            if cur[..k].contains(&(r as u16)) || !self.room_free(r, c, pat) {
                continue;
            }
            if tried.iter().any(|&o| self.room_class[o] == self.room_class[r] && self.rocc[o] == self.rocc[r]) {
                continue;
            }
            tried.push(r);
            cur[k] = r as u16;
            self.room_combos(u, c, pat, k + 1, cur, out, limit);
            if out.len() >= limit {
                return;
            }
        }
    }

    fn first_rooms(&self, u: usize, ci: usize, pat: Pat) -> Option<[u16; MAXM]> {
        let c = self.units[u].cands[ci];
        // Chemin rapide (cas courant) : un seul cours, première salle libre.
        if self.units[u].members.len() == 1 {
            let m = &self.units[u].members[0];
            let mut rooms = [NO_ROOM; MAXM];
            if m.needs_room {
                rooms[0] = m.rooms.iter().copied().find(|&r| self.room_free(r, &c, pat))? as u16;
            }
            return Some(rooms);
        }
        let mut out = vec![];
        self.room_combos(u, &c, pat, 0, &mut [NO_ROOM; MAXM], &mut out, 1);
        out.pop()
    }

    fn key(&self, u: usize, cand: usize, pat: Pat) -> usize {
        pat as usize * self.units[u].cands.len() + cand
    }

    fn feasible(&self, u: usize, ci: usize, pat: Pat) -> bool {
        let unit = &self.units[u];
        if unit.impossible || unit.only_pat.is_some_and(|p| p != pat) {
            return false;
        }
        let c = &unit.cands[ci];
        let contrib = c.dur * pat.mult();
        if contrib > unit.remaining {
            return false;
        }
        if !self.partial && !unit.reach[((unit.remaining - contrib) / self.step) as usize] {
            return false;
        }
        if let Some(last) = self.last_key[u] {
            if self.key(u, ci, pat) <= last {
                return false;
            }
        }
        for &w in pat.weeks() {
            for m in &unit.members {
                for &p in &m.pops {
                    let pm = self.pocc[p][w][c.day];
                    if pm & c.mask != 0 || !self.lunch.ok(pm | c.mask) {
                        return false;
                    }
                }
                if let Some(t) = m.teacher {
                    let tm = self.tocc[t][w][c.day];
                    if tm & c.mask != 0 || c.mask & !self.tavail[t][w][c.day] != 0 {
                        return false;
                    }
                    if let Some(tl) = &self.tlunch {
                        if !tl.ok(tm | c.mask) {
                            return false;
                        }
                    }
                }
            }
        }
        !unit.needs_room() || self.first_rooms(u, ci, pat).is_some()
    }

    fn count_moves(&self, u: usize) -> usize {
        let mut n = 0;
        for ci in 0..self.units[u].cands.len() {
            for pat in PATS {
                if self.feasible(u, ci, pat) {
                    n += 1;
                }
            }
        }
        n
    }

    fn mark_dirty(&mut self, u: usize) {
        for k in 0..self.units[u].members.len() {
            for i in 0..self.units[u].members[k].pops.len() {
                let p = self.units[u].members[k].pops[i];
                for &x in &self.pop_units[p] {
                    self.dirty[x] = true;
                }
            }
            if let Some(t) = self.units[u].members[k].teacher {
                for &x in &self.teacher_units[t] {
                    self.dirty[x] = true;
                }
            }
        }
    }

    fn pop_capacity_ok(&self, p: usize) -> bool {
        let mut free = 0;
        for w in 0..2 {
            for d in 0..self.day_open.len() {
                free += (self.day_open[d] & !self.pocc[p][w][d]).count_ones() * self.step;
            }
        }
        self.prem[p] <= free
    }

    fn teacher_capacity_ok(&self, t: usize) -> bool {
        let mut free = 0;
        for w in 0..2 {
            for d in 0..self.day_open.len() {
                free += (self.day_open[d] & self.tavail[t][w][d] & !self.tocc[t][w][d]).count_ones() * self.step;
            }
        }
        self.trem[t] <= free
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn score(&mut self, mv: &Move) -> i64 {
        let unit = &self.units[mv.unit];
        let c = unit.cands[mv.cand];
        let step = self.step as i64;
        let mut score: i64 = 0;
        let p0 = unit.members.first().and_then(|m| m.pops.first().copied());
        if mv.pat != Pat::Both {
            let w = mv.pat.weeks()[0];
            score += if unit.remaining >= 2 * c.dur { 40 } else { 4 };
            if let Some(p0) = p0 {
                let after = self.pweek[p0][w] as i64 + c.dur as i64 - self.pweek[p0][1 - w] as i64;
                score += after.max(0) / step * 3;
            }
        }
        let first_slot = c.start / self.step;
        let last_slot = first_slot + c.dur / self.step;
        let weeks = mv.pat.weeks();
        let mut per_week: i64 = 0;
        let mut samples: i64 = 0;
        for &w in weeks {
            per_week += self.unit_day[mv.unit][w][c.day] as i64 * 30;
            for m in &unit.members {
                for &p in &m.pops {
                    samples += 1;
                    let pm = self.pocc[p][w][c.day];
                    if pm == 0 {
                        per_week += 2;
                    } else {
                        let before = first_slot > 0 && (pm >> (first_slot - 1)) & 1 == 1;
                        let after = last_slot < 128 && (pm >> last_slot) & 1 == 1;
                        if before || after {
                            per_week -= 4;
                        } else {
                            let below = pm & ((1u128 << first_slot) - 1);
                            let above = if last_slot >= 128 { 0 } else { pm >> last_slot };
                            let d1 = if below != 0 { first_slot - (127 - below.leading_zeros()) - 1 } else { 99 };
                            let d2 = if above != 0 { above.trailing_zeros() } else { 99 };
                            per_week += d1.min(d2) as i64 * 3;
                        }
                    }
                    per_week += self.pload[p][w][c.day] as i64 / 45;
                }
                if let Some(t) = m.teacher {
                    per_week += self.tload[t][w][c.day] as i64 / 60;
                }
            }
        }
        // Moyenne sur les populations (identique à la V2.2 pour une classe non découpée).
        let per_pop = samples.max(1) / weeks.len() as i64;
        score += per_week / weeks.len() as i64 / per_pop.max(1);
        score += (first_slot.saturating_sub(self.day_start_slot[c.day])) as i64 / 2;
        if unit.remaining >= 4 * c.dur {
            score -= c.dur as i64 / step;
        }
        if self.noise {
            score += (self.next_rand() % 5) as i64;
        }
        score
    }

    fn occupy(&mut self, mv: &Move, on: bool) {
        let c = self.units[mv.unit].cands[mv.cand];
        for k in 0..self.units[mv.unit].members.len() {
            let r = mv.rooms[k];
            if r != NO_ROOM {
                let r = r as usize;
                for &w in mv.pat.weeks() {
                    if on {
                        self.rocc[r][w][c.day] |= c.mask;
                    } else {
                        self.rocc[r][w][c.day] &= !c.mask;
                    }
                }
                for i in 0..self.room_units[r].len() {
                    let x = self.room_units[r][i];
                    self.dirty[x] = true;
                }
            }
            let teacher = self.units[mv.unit].members[k].teacher;
            for &w in mv.pat.weeks() {
                for i in 0..self.units[mv.unit].members[k].pops.len() {
                    let p = self.units[mv.unit].members[k].pops[i];
                    if on {
                        self.pocc[p][w][c.day] |= c.mask;
                        self.pload[p][w][c.day] += c.dur;
                        self.pweek[p][w] += c.dur;
                    } else {
                        self.pocc[p][w][c.day] &= !c.mask;
                        self.pload[p][w][c.day] -= c.dur;
                        self.pweek[p][w] -= c.dur;
                    }
                }
                if let Some(t) = teacher {
                    if on {
                        self.tocc[t][w][c.day] |= c.mask;
                        self.tload[t][w][c.day] += c.dur;
                    } else {
                        self.tocc[t][w][c.day] &= !c.mask;
                        self.tload[t][w][c.day] -= c.dur;
                    }
                }
            }
            let contrib = c.dur * mv.pat.mult();
            for i in 0..self.units[mv.unit].members[k].pops.len() {
                let p = self.units[mv.unit].members[k].pops[i];
                if on {
                    self.prem[p] -= contrib;
                } else {
                    self.prem[p] += contrib;
                }
            }
            if let Some(t) = teacher {
                if on {
                    self.trem[t] -= contrib;
                } else {
                    self.trem[t] += contrib;
                }
            }
        }
        for &w in mv.pat.weeks() {
            if on {
                self.unit_day[mv.unit][w][c.day] += 1;
            } else {
                self.unit_day[mv.unit][w][c.day] -= 1;
            }
        }
        let contrib = c.dur * mv.pat.mult();
        if on {
            self.units[mv.unit].remaining -= contrib;
            self.total_rem -= contrib;
            self.placed_minutes += contrib;
        } else {
            self.units[mv.unit].remaining += contrib;
            self.total_rem += contrib;
            self.placed_minutes -= contrib;
        }
    }

    fn apply(&mut self, mut mv: Move) {
        if self.units[mv.unit].needs_room() && mv.rooms.iter().take(self.units[mv.unit].members.len()).all(|&r| r == NO_ROOM) {
            if let Some(r) = self.first_rooms(mv.unit, mv.cand, mv.pat) {
                mv.rooms = r;
            }
        }
        self.occupy(&mv, true);
        self.placed.push(mv);
        self.mark_dirty(mv.unit);
    }

    fn undo(&mut self, mv: Move) {
        // Les salles choisies sont celles enregistrées au placement.
        let mv = self.placed.last().copied().unwrap_or(mv);
        self.occupy(&mv, false);
        self.placed.pop();
        self.mark_dirty(mv.unit);
    }

    fn dfs(&mut self) -> Status {
        self.nodes += 1;
        if self.nodes & 127 == 0 {
            self.ctrl.progress.nodes.fetch_add(128, Ordering::Relaxed);
            if self.ctrl.is_cancelled() {
                return Status::Cancelled;
            }
            if Instant::now() >= self.deadline {
                return Status::Deadline;
            }
        }
        if self.nodes > self.node_limit {
            return Status::NodeLimit;
        }
        if self.placed_minutes > self.best_minutes {
            self.best_minutes = self.placed_minutes;
            self.best = self.placed.clone();
        }
        if self.total_rem == 0 {
            return Status::Found;
        }
        // Capacité des populations et des professeurs touchés par le dernier placement.
        if !self.partial {
            if let Some(mv) = self.placed.last() {
                let u = &self.units[mv.unit];
                for m in &u.members {
                    if m.pops.iter().any(|&p| !self.pop_capacity_ok(p)) || m.teacher.is_some_and(|t| !self.teacher_capacity_ok(t)) {
                        return Status::Exhausted;
                    }
                }
            }
        }
        // MRV sur les unités restantes (compteurs en cache).
        let mut chosen: Option<(usize, usize)> = None;
        for u in 0..self.units.len() {
            if self.units[u].remaining == 0 {
                continue;
            }
            if self.dirty[u] {
                self.count[u] = self.count_moves(u);
                self.dirty[u] = false;
            }
            let n = self.count[u];
            if n == 0 {
                if self.partial {
                    continue;
                }
                return Status::Exhausted;
            }
            let better = match chosen {
                None => true,
                Some((cu, cn)) => n < cn || (n == cn && self.units[u].remaining > self.units[cu].remaining),
            };
            if better {
                chosen = Some((u, n));
            }
        }
        let Some((u, _)) = chosen else {
            return Status::Exhausted;
        };
        // Placements possibles ; avec salles, une alternative par affectation de salles
        // (les salles interchangeables dans l'état courant ne sont essayées qu'une fois).
        let mut moves: Vec<(i64, usize, Move)> = vec![];
        let limit = if self.room_alts { usize::MAX } else { 1 };
        for ci in 0..self.units[u].cands.len() {
            for pat in PATS {
                if self.feasible(u, ci, pat) {
                    let mv = Move { unit: u, cand: ci, pat, rooms: [NO_ROOM; MAXM] };
                    let sc = self.score(&mv);
                    if self.units[u].needs_room() {
                        let mut combos = vec![];
                        let c = self.units[u].cands[ci];
                        self.room_combos(u, &c, pat, 0, &mut [NO_ROOM; MAXM], &mut combos, limit);
                        for (rank, rooms) in combos.into_iter().enumerate() {
                            moves.push((sc, rank, Move { rooms, ..mv }));
                        }
                    } else {
                        moves.push((sc, 0, mv));
                    }
                }
            }
        }
        // D'abord chaque placement avec ses salles préférées (comportement glouton, rapide),
        // puis les alternatives de salles : elles ne sont explorées qu'au retour arrière.
        moves.sort_by_key(|(sc, rank, mv)| (*rank, *sc, mv.pat as u8, mv.cand));
        for (_, _, mv) in moves {
            let prev = self.last_key[u];
            self.last_key[u] = Some(self.key(u, mv.cand, mv.pat));
            self.apply(mv);
            let r = self.dfs();
            self.undo(mv);
            self.last_key[u] = prev;
            if r != Status::Exhausted {
                return r;
            }
        }
        Status::Exhausted
    }

    fn reset_round(&mut self) {
        self.nodes = 0;
        for d in self.dirty.iter_mut() {
            *d = true;
        }
    }

    fn root_capacity_ok(&self) -> bool {
        (0..self.pop_ids.len()).all(|p| self.pop_capacity_ok(p)) && (0..self.tocc.len()).all(|t| self.teacher_capacity_ok(t))
    }
}

/// Devenir d'un cours existant du périmètre lors d'une génération.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// Conservé tel quel (position verrouillée, et salle imposée ou mode sans salles).
    Kept,
    /// Replacé par la recherche en conservant son identité (voir [`is_replaced`]).
    Replaced,
    /// Remplacé par les séances générées.
    Regenerated,
}

/// Devenir d'un cours. Une séance alignée est traitée en entier : replacée si l'un de ses
/// cours doit l'être, conservée si l'un de ses cours est verrouillé.
pub(crate) fn fate(project: &Project, l: &Lesson) -> Fate {
    if l.align_id.is_some() {
        let inst = project.aligned_with(l);
        if inst.iter().any(|x| is_replaced(project, x)) {
            return Fate::Replaced;
        }
        if inst.iter().any(|x| x.locked) {
            return Fate::Kept;
        }
        return Fate::Regenerated;
    }
    if is_replaced(project, l) {
        Fate::Replaced
    } else if l.locked {
        Fate::Kept
    } else {
        Fate::Regenerated
    }
}

/// Salles (indices) compatibles et assez grandes pour un enseignement, par ordre de
/// préférence : salle attitrée du professeur, salles ordinaires pour les matières sans
/// exigence (les salles spécialisées restent libres), plus petite capacité.
fn room_order(project: &Project, audience: Audience, subject: &Subject, room_ids: &[u32]) -> Vec<usize> {
    let home = project.teaching_teacher(audience, subject.id).and_then(|t| project.teacher(t)).and_then(|t| t.home_room);
    let mut v: Vec<&Room> = project.fitting_rooms(audience, subject.id);
    v.sort_by_key(|r| {
        (Some(r.id) != home, subject.room_kinds.is_empty() && r.kind != RoomKind::Ordinary, r.capacity.unwrap_or(u32::MAX), r.id)
    });
    v.iter().filter_map(|r| room_ids.iter().position(|&x| x == r.id)).collect()
}

/// Construit la recherche d'une composante (classes résolues conjointement).
fn build_search<'a>(
    project: &Project,
    comp: &[u32],
    mode: GenerationMode,
    fixed: &[&Lesson],
    deadline: Instant,
    ctrl: &'a GenerationControl,
) -> Search<'a> {
    let s = &project.settings;
    let step = s.grid_step;
    let days: Vec<&DayConfig> = s.enabled_days().collect();
    let nd = days.len();
    let day_ids: Vec<u8> = days.iter().map(|d| d.day).collect();
    let slot = |t: Minutes| t / step;
    let day_open: Vec<u128> = days
        .iter()
        .map(|d| {
            let mut m = 0u128;
            let mut t = d.start;
            while t + step <= d.end {
                if d.slot_open(t, step) {
                    m |= 1u128 << slot(t);
                }
                t += step;
            }
            m
        })
        .collect();
    let day_start_slot = days.iter().map(|d| slot(d.start)).collect();
    let empty = || [vec![0u128; nd], vec![0u128; nd]];
    let zero = || [vec![0 as Minutes; nd], vec![0 as Minutes; nd]];
    let mark = |occ: &mut Week2<u128>, load: &mut Week2<Minutes>, l: &Lesson| {
        if let Some(di) = day_ids.iter().position(|&d| d == l.day) {
            let m = bits(slot(l.start), slot(l.end()));
            for w in Week::ALL {
                if l.weeks.includes(w) {
                    occ[w.index()][di] |= m;
                    load[w.index()][di] += l.duration;
                }
            }
        }
    };

    // Populations de la composante.
    let pop_ids: Vec<u32> = comp.iter().flat_map(|&c| project.class_pops(c)).collect();
    let pop_index = |keys: &[u32]| -> Vec<usize> { keys.iter().filter_map(|k| pop_ids.iter().position(|x| x == k)).collect() };
    let in_comp = |l: &Lesson| project.lesson_classes(l).iter().any(|c| comp.contains(c));
    let teachings = project.teachings_of_classes(comp);

    // Cours existants replacés par la recherche (voir `fate`).
    let replaced: Vec<&Lesson> = project.lessons.iter().filter(|l| in_comp(l) && fate(project, l) == Fate::Replaced).collect();
    let rooms_on = s.rooms.enabled || replaced.iter().any(|l| l.room_fixed);
    let room_ids: Vec<u32> = if rooms_on { project.rooms.iter().filter(|r| r.active).map(|r| r.id).collect() } else { vec![] };
    let ravail: Vec<Week2<u128>> = room_ids
        .iter()
        .map(|&rid| {
            let r = project.room(rid).expect("salle");
            let mut a = empty();
            for w in Week::ALL {
                for (di, d) in days.iter().enumerate() {
                    let mut m = day_open[di];
                    for sp in r.unavailable(w).iter().filter(|sp| sp.day == d.day) {
                        m &= !(1u128 << slot(sp.start));
                    }
                    a[w.index()][di] = m;
                }
            }
            a
        })
        .collect();
    let mut rocc: Vec<Week2<u128>> = room_ids.iter().map(|_| empty()).collect();
    for l in fixed {
        if let (Some(ri), Some(di)) =
            (l.room_id.and_then(|r| room_ids.iter().position(|&x| x == r)), day_ids.iter().position(|&d| d == l.day))
        {
            for w in Week::ALL {
                if l.weeks.includes(w) {
                    rocc[ri][w.index()][di] |= bits(slot(l.start), slot(l.end()));
                }
            }
        }
    }

    // Professeurs de la composante (mode avec professeurs).
    let mut teacher_ids: Vec<u32> = vec![];
    if mode == GenerationMode::WithTeachers {
        for t in &teachings {
            if let Some(tid) = project.teaching_teacher(t.audience, t.subject_id).filter(|tid| project.teacher(*tid).is_some()) {
                if !teacher_ids.contains(&tid) {
                    teacher_ids.push(tid);
                }
            }
        }
    }
    let teacher_of = |a: Audience, sid: u32| -> Option<usize> {
        if mode != GenerationMode::WithTeachers {
            return None;
        }
        project.teaching_teacher(a, sid).and_then(|tid| teacher_ids.iter().position(|x| *x == tid))
    };
    let mut tocc: Vec<Week2<u128>> = teacher_ids.iter().map(|_| empty()).collect();
    let mut tload: Vec<Week2<Minutes>> = teacher_ids.iter().map(|_| zero()).collect();
    let tavail: Vec<Week2<u128>> = teacher_ids
        .iter()
        .map(|&tid| {
            let t = project.teacher(tid).expect("professeur");
            let mut a = empty();
            for w in Week::ALL {
                for (di, d) in days.iter().enumerate() {
                    let mut m = day_open[di];
                    for sp in t.unavailable(w).iter().filter(|sp| sp.day == d.day) {
                        m &= !(1u128 << slot(sp.start));
                    }
                    a[w.index()][di] = m;
                }
            }
            a
        })
        .collect();
    for l in fixed {
        if let Some(tid) = project.lesson_teacher(l) {
            if let Some(ti) = teacher_ids.iter().position(|&x| x == tid) {
                mark(&mut tocc[ti], &mut tload[ti], l);
            }
        }
    }

    // Occupation des populations par les cours conservés.
    let mut pocc: Vec<Week2<u128>> = pop_ids.iter().map(|_| empty()).collect();
    let mut pload: Vec<Week2<Minutes>> = pop_ids.iter().map(|_| zero()).collect();
    for l in fixed {
        for p in pop_index(&project.lesson_pops(l)) {
            mark(&mut pocc[p], &mut pload[p], l);
        }
    }
    let pweek: Vec<[Minutes; 2]> = pload.iter().map(|l| [l[0].iter().sum(), l[1].iter().sum()]).collect();

    let member = |a: Audience, subject: &Subject, origin: Option<&Lesson>| -> Member {
        let fixed_room = origin.filter(|l| l.room_fixed).and_then(|l| l.room_id);
        let rooms = match fixed_room {
            Some(r) => room_ids.iter().position(|&x| x == r).into_iter().collect(),
            None if rooms_on => room_order(project, a, subject, &room_ids),
            None => vec![],
        };
        Member {
            audience: a,
            class_id: project.audience_main_class(a).unwrap_or(0),
            subject_id: subject.id,
            pops: pop_index(&project.audience_pops(a)),
            teacher: teacher_of(a, subject.id),
            rooms,
            needs_room: s.rooms.enabled || fixed_room.is_some(),
            origin: origin.map(|l| l.id),
        }
    };
    let impossible = |members: &[Member]| -> bool {
        members.iter().enumerate().any(|(i, m)| {
            members[..i].iter().any(|o| o.pops.iter().any(|p| m.pops.contains(p)) || (o.teacher.is_some() && o.teacher == m.teacher))
        })
    };
    let reach_for = |remaining: Minutes, coins: &[usize]| -> Vec<bool> {
        let n = (remaining / step) as usize;
        let mut reach = vec![false; n + 1];
        reach[0] = true;
        for i in 1..=n {
            reach[i] = coins.iter().any(|&c| c > 0 && c <= i && reach[i - c]);
        }
        reach
    };
    let positions = |dur: Minutes, ok_end: &dyn Fn(Minutes) -> bool, teachers: &[usize]| -> Vec<Cand> {
        let mut cands = vec![];
        for (di, d) in days.iter().enumerate() {
            let mut t = d.start;
            while t + dur <= d.end {
                let mask = bits(slot(t), slot(t + dur));
                let usable = teachers.iter().all(|&ti| (0..2).any(|w| tavail[ti][w][di] & mask == mask));
                if usable && day_open[di] & mask == mask && ok_end(t + dur) {
                    cands.push(Cand { dur, day: di, start: t, mask });
                }
                t += step;
            }
        }
        cands
    };

    let mut units: Vec<Unit> = vec![];
    // Alignements de la composante : séances restant à placer (hors séances conservées
    // ou replacées).
    let mut align_rest: BTreeMap<u32, u32> = BTreeMap::new();
    for a in &project.alignments {
        let classes: Vec<u32> = a.members.iter().flat_map(|m| project.audience_classes(m.audience)).collect();
        if !classes.iter().any(|c| comp.contains(c)) {
            continue;
        }
        let done =
            project.alignment_instances(a.id).iter().filter(|inst| matches!(fate(project, inst[0]), Fate::Kept | Fate::Replaced)).count()
                as u32;
        let rest = a.sessions.saturating_sub(done);
        align_rest.insert(a.id, rest);
        if rest == 0 {
            continue;
        }
        let subjects: Vec<&Subject> = a.members.iter().filter_map(|m| project.subject(m.subject_id)).collect();
        if subjects.len() != a.members.len() {
            continue;
        }
        let members: Vec<Member> = a.members.iter().zip(&subjects).map(|(m, subj)| member(m.audience, subj, None)).collect();
        let teachers: Vec<usize> = members.iter().filter_map(|m| m.teacher).collect();
        let rules: Vec<Option<&DurationRule>> = subjects.iter().map(|x| x.rule(a.duration)).collect();
        let cands = if rules.iter().all(|r| r.is_some()) {
            positions(a.duration, &|end| rules.iter().all(|r| r.is_some_and(|r| r.allows_end(end))), &teachers)
        } else {
            vec![]
        };
        let pat = Pat::of(a.weeks);
        let contrib = a.duration * pat.mult();
        let remaining = rest * contrib;
        let coin = (contrib / step) as usize;
        let reach = (0..=(remaining / step) as usize).map(|k| coin > 0 && k % coin == 0).collect();
        let bad = impossible(&members) || members.len() > MAXM;
        let rooms_needed = members.iter().any(|m| m.needs_room);
        units.push(Unit { members, remaining, cands, reach, only_pat: Some(pat), align: Some(a.id), impossible: bad, rooms_needed });
    }
    // Enseignements : volume libre = attendu − cours conservés ou replacés − séances
    // alignées restantes.
    for t in &teachings {
        let Some(subject) = project.subject(t.subject_id) else { continue };
        let expected = 2 * project.teaching_weekly(t.audience, t.subject_id);
        let taken: Minutes = fixed
            .iter()
            .copied()
            .chain(replaced.iter().copied())
            .filter(|l| l.teaching() == *t)
            .map(|l| l.duration * l.weeks.multiplicity())
            .sum();
        let aligned: Minutes = project
            .alignments
            .iter()
            .filter(|a| a.members.contains(t))
            .map(|a| align_rest.get(&a.id).copied().unwrap_or(0) * a.duration * a.weeks.multiplicity())
            .sum();
        let remaining = expected.saturating_sub(taken + aligned);
        if remaining == 0 {
            continue;
        }
        let m = member(t.audience, subject, None);
        if m.pops.is_empty() {
            continue;
        }
        let teachers: Vec<usize> = m.teacher.into_iter().collect();
        let rule = project.teaching_rule(*t);
        let rule_ok = |c: &Cand| rule.is_none_or(|r| r.position_ok(day_ids[c.day], c.start, c.dur));
        // Organisation imposée : une unité par durée, nombre exact de séances, occurrence
        // fixée (un bloc de 2h reste un bloc de 2h).
        if let Some(r) = rule.filter(|r| !r.sessions.is_empty()) {
            let pat = Pat::of(r.pattern().unwrap_or(WeekPattern::Both));
            for (d, n) in crate::teaching_rules::expected_sessions(r) {
                let kept_d: Minutes = fixed
                    .iter()
                    .copied()
                    .chain(replaced.iter().copied())
                    .filter(|l| l.teaching() == *t && l.duration == d)
                    .map(|l| l.duration * l.weeks.multiplicity())
                    .sum();
                let rem = (n as Minutes * d * pat.mult()).saturating_sub(kept_d);
                if rem == 0 {
                    continue;
                }
                let srule = subject.rule(d);
                let cands: Vec<Cand> =
                    positions(d, &|end| srule.is_none_or(|x| x.allows_end(end)), &teachers).into_iter().filter(rule_ok).collect();
                let coin = (d * pat.mult() / step) as usize;
                let reach = (0..=(rem / step) as usize).map(|k| coin > 0 && k % coin == 0).collect();
                let rooms_needed = m.needs_room;
                units.push(Unit {
                    members: vec![m.clone()],
                    remaining: rem,
                    cands,
                    reach,
                    only_pat: Some(pat),
                    align: None,
                    impossible: false,
                    rooms_needed,
                });
            }
            continue;
        }
        let mut rules: Vec<&DurationRule> = subject.enabled_rules().collect();
        rules.sort_by_key(|r| std::cmp::Reverse(r.minutes));
        let mut cands = vec![];
        for r in &rules {
            cands.extend(positions(r.minutes, &|end| r.allows_end(end), &teachers).into_iter().filter(rule_ok));
        }
        let coins: Vec<usize> = rules.iter().map(|r| (r.minutes / step) as usize).collect();
        let reach = reach_for(remaining, &coins);
        let rooms_needed = m.needs_room;
        let only_pat = rule.and_then(|r| r.weeks).map(Pat::of);
        units.push(Unit { members: vec![m], remaining, cands, reach, only_pat, align: None, impossible: false, rooms_needed });
    }
    // Cours existants replacés : une unité par cours (ou par séance alignée), même durée
    // et même occurrence.
    let mut seen: Vec<u32> = vec![];
    for l in &replaced {
        if seen.contains(&l.id) {
            continue;
        }
        let group: Vec<&Lesson> = if l.align_id.is_some() { project.aligned_with(l) } else { vec![*l] };
        seen.extend(group.iter().map(|x| x.id));
        let subjects: Vec<&Subject> = group.iter().filter_map(|x| project.subject(x.subject_id)).collect();
        if subjects.len() != group.len() {
            continue;
        }
        let members: Vec<Member> = group.iter().zip(&subjects).map(|(x, subj)| member(x.audience(), subj, Some(x))).collect();
        let teachers: Vec<usize> = members.iter().filter_map(|m| m.teacher).collect();
        let cands = if group.iter().any(|x| x.locked) {
            // Position verrouillée : seules les salles sont à choisir.
            days.iter()
                .position(|d| d.day == l.day)
                .map(|di| vec![Cand { dur: l.duration, day: di, start: l.start, mask: bits(slot(l.start), slot(l.end())) }])
                .unwrap_or_default()
        } else {
            let rules: Vec<Option<&DurationRule>> = subjects.iter().map(|x| x.rule(l.duration)).collect();
            let trules: Vec<Option<&TeachingRule>> = group.iter().map(|x| project.teaching_rule(x.teaching())).collect();
            positions(l.duration, &|end| rules.iter().all(|r| r.is_none_or(|r| r.allows_end(end))), &[])
                .into_iter()
                .filter(|c| trules.iter().all(|r| r.is_none_or(|r| r.position_ok(day_ids[c.day], c.start, c.dur))))
                .collect()
        };
        let remaining = l.duration * l.weeks.multiplicity();
        let mut reach = vec![false; (remaining / step) as usize + 1];
        reach[0] = true;
        let _ = &teachers;
        let bad = impossible(&members) || members.len() > MAXM;
        let rooms_needed = members.iter().any(|m| m.needs_room);
        units.push(Unit {
            members,
            remaining,
            cands,
            reach,
            only_pat: Some(Pat::of(l.weeks)),
            align: l.align_id,
            impossible: bad,
            rooms_needed,
        });
    }

    let mut room_units = vec![vec![]; room_ids.len()];
    let mut room_members: Vec<Vec<(usize, usize)>> = vec![vec![]; room_ids.len()];
    for (i, u) in units.iter().enumerate() {
        for (k, m) in u.members.iter().enumerate() {
            for &r in &m.rooms {
                if !room_units[r].contains(&i) {
                    room_units[r].push(i);
                }
                room_members[r].push((i, k));
            }
        }
    }
    let mut room_class: Vec<usize> = vec![0; room_ids.len()];
    for r in 0..room_ids.len() {
        room_class[r] = (0..=r).find(|&o| ravail[o] == ravail[r] && room_members[o] == room_members[r]).unwrap_or(r);
    }
    let mut pop_units = vec![vec![]; pop_ids.len()];
    let mut teacher_units = vec![vec![]; teacher_ids.len()];
    let mut prem = vec![0; pop_ids.len()];
    let mut trem = vec![0; teacher_ids.len()];
    for (i, u) in units.iter().enumerate() {
        for m in &u.members {
            for &p in &m.pops {
                if !pop_units[p].contains(&i) {
                    pop_units[p].push(i);
                }
                prem[p] += u.remaining;
            }
            if let Some(t) = m.teacher {
                if !teacher_units[t].contains(&i) {
                    teacher_units[t].push(i);
                }
                trem[t] += u.remaining;
            }
        }
    }
    let lunch =
        LunchMasks { window: bits(slot(s.lunch.window_start), slot(s.lunch.window_end)), min_slots: (s.lunch.min_duration / step).max(1) };
    let tlunch = (mode == GenerationMode::WithTeachers && s.teacher_lunch.enabled)
        .then(|| LunchMasks { window: lunch.window, min_slots: (s.teacher_lunch.min_duration / step).max(1) });
    let nu = units.len();
    let total_rem = units.iter().map(|u| u.remaining).sum();
    Search {
        step,
        day_ids,
        day_open,
        day_start_slot,
        pop_ids,
        pocc,
        pload,
        pweek,
        prem,
        tocc,
        tavail,
        tload,
        trem,
        unit_day: (0..nu).map(|_| [vec![0u8; nd], vec![0u8; nd]]).collect(),
        units,
        pop_units,
        teacher_units,
        last_key: vec![None; nu],
        count: vec![0; nu],
        dirty: vec![true; nu],
        lunch,
        tlunch,
        total_rem,
        placed: vec![],
        placed_minutes: 0,
        best: vec![],
        best_minutes: 0,
        nodes: 0,
        node_limit: 0,
        room_alts: true,
        deadline,
        ctrl,
        rng: 0x9E37_79B9_7F4A_7C15 ^ comp.first().copied().unwrap_or(0) as u64,
        noise: false,
        partial: false,
        room_ids,
        rocc,
        ravail,
        room_units,
        room_class,
    }
}

struct CompOutcome {
    status: ClassStatus,
    /// Instant de la première solution complète de la composante.
    found_at: Option<Instant>,
    lessons: Vec<PlacedLesson>,
    /// Reste non placé par classe de rattachement.
    unplaced: BTreeMap<u32, Vec<Unplaced>>,
    nodes: u64,
}

fn to_lessons(search: &Search, moves: &[Move]) -> Vec<PlacedLesson> {
    let mut out = vec![];
    for mv in moves {
        let u = &search.units[mv.unit];
        let c = u.cands[mv.cand];
        for (k, m) in u.members.iter().enumerate() {
            out.push(PlacedLesson {
                class_id: m.class_id,
                group_id: match m.audience {
                    Audience::Group(g) => Some(g),
                    Audience::Class(_) => None,
                },
                subject_id: m.subject_id,
                day: search.day_ids[c.day],
                start: c.start,
                duration: c.dur,
                weeks: mv.pat.to_pattern(),
                room_id: (mv.rooms[k] != NO_ROOM).then(|| search.room_ids[mv.rooms[k] as usize]),
                origin: m.origin,
                align_id: u.align,
            });
        }
    }
    out
}

/// Nombre de tours initiaux sans alternative de salle (voir `Search::room_alts`).
const GREEDY_ROOM_ROUNDS: u64 = 5;

/// Recherche d'une solution complète d'une composante (sans amélioration).
fn solve(mut search: Search, deadline: Instant, ctrl: &GenerationControl) -> CompOutcome {
    let mut total_nodes = 0u64;
    let mut limit = 4_000u64;
    let mut round = 0u64;
    let mut found_at = None;
    let status = if !search.root_capacity_ok() {
        ClassStatus::Infeasible
    } else {
        loop {
            if ctrl.is_cancelled() {
                break ClassStatus::Cancelled;
            }
            if Instant::now() >= deadline {
                break ClassStatus::TimeLimit;
            }
            search.reset_round();
            search.node_limit = limit;
            search.noise = round > 0;
            // Premiers tours (courts) : salles préférées seulement, comme une affectation
            // gloutonne ; ensuite toutes les alternatives de salles.
            search.room_alts = round >= GREEDY_ROOM_ROUNDS;
            search.rng ^= round.wrapping_mul(0xD1B5_4A32_D192_ED03);
            let r = search.dfs();
            total_nodes += search.nodes;
            match r {
                Status::Found => {
                    found_at = Some(Instant::now());
                    break ClassStatus::Complete;
                }
                // Toutes les alternatives (horaires, occurrences et salles) explorées :
                // impossibilité démontrée.
                Status::Exhausted if search.room_alts => break ClassStatus::Infeasible,
                // Tour glouton épuisé : rien n'est prouvé, on passe aux alternatives.
                Status::Exhausted => round = round.max(GREEDY_ROOM_ROUNDS),
                Status::Deadline => break ClassStatus::TimeLimit,
                Status::Cancelled => break ClassStatus::Cancelled,
                Status::NodeLimit => {
                    round += 1;
                    limit = limit.saturating_mul(2).min(200_000_000);
                }
            }
        }
    };
    // Proposition partielle maximale, après une preuve d'impossibilité.
    if matches!(status, ClassStatus::Infeasible | ClassStatus::Unproven) && !ctrl.is_cancelled() {
        search.partial = true;
        search.noise = false;
        search.reset_round();
        search.node_limit = 20_000;
        search.deadline = deadline.max(Instant::now() + Duration::from_millis(200));
        let _ = search.dfs();
        total_nodes += search.nodes;
    }
    let lessons = to_lessons(&search, &search.best);
    let mut placed = vec![0 as Minutes; search.units.len()];
    for mv in &search.best {
        let c = search.units[mv.unit].cands[mv.cand];
        placed[mv.unit] += c.dur * mv.pat.mult();
    }
    let mut unplaced: BTreeMap<u32, Vec<Unplaced>> = BTreeMap::new();
    for (i, u) in search.units.iter().enumerate() {
        let missing = u.remaining.saturating_sub(placed[i]);
        if missing == 0 {
            continue;
        }
        for m in &u.members {
            let group_id = match m.audience {
                Audience::Group(g) => Some(g),
                Audience::Class(_) => None,
            };
            let list = unplaced.entry(m.class_id).or_default();
            match list.iter_mut().find(|x| x.subject_id == m.subject_id && x.group_id == group_id) {
                Some(x) => x.minutes += missing,
                None => list.push(Unplaced { subject_id: m.subject_id, minutes: missing, group_id }),
            }
        }
    }
    CompOutcome { status, found_at, lessons, unplaced, nodes: total_nodes }
}

fn uf_find(p: &mut [usize], x: usize) -> usize {
    let mut r = x;
    while p[r] != r {
        r = p[r];
    }
    let mut y = x;
    while p[y] != r {
        let nx = p[y];
        p[y] = r;
        y = nx;
    }
    r
}

/// Classes liées par un groupe commun ou un alignement (V2.3) : elles doivent toujours
/// être générées ensemble.
fn linked_classes(project: &Project) -> Vec<Vec<u32>> {
    let mut sets: Vec<Vec<u32>> = project.groups.iter().map(|g| project.audience_classes(Audience::Group(g.id))).collect();
    for a in &project.alignments {
        sets.push(a.members.iter().flat_map(|m| project.audience_classes(m.audience)).collect());
    }
    sets.retain(|s| s.len() > 1);
    sets
}

/// Périmètre élargi aux classes liées par des groupes ou des alignements.
fn expand_scope(project: &Project, scope: &[u32]) -> Vec<u32> {
    let mut set: Vec<u32> = scope.to_vec();
    let links = linked_classes(project);
    loop {
        let before = set.len();
        for l in &links {
            if l.iter().any(|c| set.contains(c)) {
                for c in l {
                    if !set.contains(c) {
                        set.push(*c);
                    }
                }
            }
        }
        if set.len() == before {
            break;
        }
    }
    project.classes.iter().map(|c| c.id).filter(|c| set.contains(c)).collect()
}

/// Composantes de classes liées par un groupe, un alignement ou (mode avec professeurs)
/// un professeur commun ; une classe par composante sinon.
fn components(project: &Project, scope: &[u32], mode: GenerationMode) -> Vec<Vec<u32>> {
    let n = scope.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let union = |parent: &mut Vec<usize>, a: u32, b: u32| {
        if let (Some(i), Some(j)) = (scope.iter().position(|&x| x == a), scope.iter().position(|&x| x == b)) {
            let (ra, rb) = (uf_find(parent, i), uf_find(parent, j));
            parent[ra] = rb;
        }
    };
    for l in linked_classes(project) {
        for w in l.windows(2) {
            union(&mut parent, w[0], w[1]);
        }
    }
    if mode == GenerationMode::WithTeachers {
        let mut first_class_of: BTreeMap<u32, u32> = BTreeMap::new();
        for t in project.teachings_of_classes(scope) {
            let Some(tid) = project.teaching_teacher(t.audience, t.subject_id).filter(|tid| project.teacher(*tid).is_some()) else {
                continue;
            };
            for c in project.audience_classes(t.audience) {
                match first_class_of.get(&tid) {
                    Some(&f) => union(&mut parent, c, f),
                    None => {
                        first_class_of.insert(tid, c);
                    }
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (i, &cid) in scope.iter().enumerate() {
        let r = uf_find(&mut parent, i);
        groups.entry(r).or_default().push(cid);
    }
    let mut out: Vec<Vec<u32>> = groups.into_values().collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.len()));
    out
}

/// Cours existant que la recherche replace en conservant son identité :
/// - salle imposée sans position verrouillée : jour et horaire libres, salle conservée ;
/// - position verrouillée sans salle imposée, en mode avec salles : horaire conservé,
///   salle choisie par la recherche.
///
/// Position verrouillée + salle imposée : cours conservé tel quel. Ni l'un ni l'autre :
/// cours remplacé par les séances générées.
pub(crate) fn is_replaced(project: &Project, l: &Lesson) -> bool {
    (l.room_fixed && !l.locked) || (l.locked && !l.room_fixed && project.settings.rooms.enabled)
}

/// Regroupe les composantes dont les classes peuvent utiliser une même salle.
fn merge_by_rooms(project: &Project, comps: Vec<Vec<u32>>) -> Vec<Vec<u32>> {
    let rooms_of = |comp: &Vec<u32>| -> std::collections::BTreeSet<u32> {
        let mut set = std::collections::BTreeSet::new();
        for t in project.teachings_of_classes(comp) {
            set.extend(project.compatible_rooms_for(t.audience, t.subject_id).iter().map(|r| r.id));
        }
        set
    };
    let sets: Vec<_> = comps.iter().map(rooms_of).collect();
    let mut group: Vec<usize> = (0..comps.len()).collect();
    for i in 0..comps.len() {
        for j in 0..i {
            if !sets[i].is_disjoint(&sets[j]) {
                let (gi, gj) = (group[i], group[j]);
                for g in group.iter_mut() {
                    if *g == gi {
                        *g = gj;
                    }
                }
            }
        }
    }
    let mut out: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (i, c) in comps.into_iter().enumerate() {
        out.entry(group[i]).or_default().extend(c);
    }
    let mut v: Vec<Vec<u32>> = out.into_values().collect();
    v.sort_by_key(|g| std::cmp::Reverse(g.len()));
    v
}

/// Professeurs (existants) des enseignements des classes `comp`.
fn comp_teachers(project: &Project, comp: &[u32]) -> Vec<u32> {
    let mut out = vec![];
    for t in project.teachings_of_classes(comp) {
        if let Some(tid) = project.teaching_teacher(t.audience, t.subject_id).filter(|tid| project.teacher(*tid).is_some()) {
            if !out.contains(&tid) {
                out.push(tid);
            }
        }
    }
    out
}

/// État d'un planning pour la comparaison avant / après.
fn plan_side(p: &Project, report: &Report) -> PlanSide {
    let metrics = quality(p);
    PlanSide { errors: report.error_count, placed_minutes: metrics.placed_minutes, remaining_minutes: metrics.remaining_minutes, metrics }
}

fn blank(mode: GenerationMode, precheck: Vec<Issue>, capacity: Vec<TeacherCapacity>) -> GenerationResult {
    GenerationResult {
        outcome: Outcome::Infeasible,
        mode,
        title: String::new(),
        message: String::new(),
        classes: vec![],
        precheck,
        proposal: None,
        report: None,
        elapsed_ms: 0,
        nodes: 0,
        teachers_complete: false,
        first_complete_ms: None,
        excluded: vec![],
        partial_available: false,
        capacity,
        optimization: None,
        comparison: None,
        proposal_complete: false,
        rooms_missing: 0,
    }
}

fn class_result(project: &Project, cid: u32, status: ClassStatus, explanation: String) -> ClassResult {
    ClassResult {
        class_id: cid,
        class_name: project.class(cid).map(|c| c.name.clone()).unwrap_or_default(),
        status,
        unplaced: vec![],
        unplaced_total: 0,
        nodes: 0,
        elapsed_ms: 0,
        explanation,
        component_size: 0,
    }
}

/// Lance une génération (bloquante : à exécuter dans un fil dédié).
/// Le projet fourni n'est jamais modifié : le résultat est une proposition.
pub fn generate(project: &Project, req: &GenerationRequest, ctrl: &GenerationControl) -> GenerationResult {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(req.time_limit_ms.max(1));
    let mode = req.mode;
    let scope: Vec<u32> = match &req.class_ids {
        Some(ids) => project.classes.iter().filter(|c| ids.contains(&c.id)).map(|c| c.id).collect(),
        None => project.classes.iter().map(|c| c.id).collect(),
    };
    let original = project;
    // V2.3 : les classes liées par un groupe ou un alignement sont générées ensemble.
    let requested = scope.clone();
    let scope = expand_scope(project, &scope);
    let added: Vec<String> =
        scope.iter().filter(|c| !requested.contains(c)).filter_map(|&c| project.class(c)).map(|c| c.name.clone()).collect();
    ctrl.progress.classes_total.store(scope.len() as u32, Ordering::Relaxed);
    let pre = precheck_mode(project, &scope, mode);
    let pre_issues = pre.all_issues();
    // Affectations complètes et compatibles pour le périmètre ?
    let teachers_assigned = mode == GenerationMode::WithTeachers
        && !project.teachers.is_empty()
        && !pre_issues.iter().any(|i| i.code == codes::AFFECTATION_MANQUANTE || i.code == codes::AFFECTATION_INCOMPATIBLE);
    let mut res = blank(mode, pre_issues.clone(), pre.capacity.clone());
    let done = |mut r: GenerationResult, nodes: u64| -> GenerationResult {
        if !added.is_empty() {
            r.message = format!(
                "{} Classes ajoutées au périmètre car elles partagent un groupe ou un alignement : {}.",
                r.message,
                added.join(", ")
            );
        }
        r.elapsed_ms = started.elapsed().as_millis() as u64;
        r.nodes = nodes;
        r.teachers_complete = teachers_assigned && r.outcome == Outcome::Complete;
        r
    };
    if scope.is_empty() {
        res.title = "Aucune classe à générer".into();
        res.message = "Créez au moins une classe avant de lancer la génération.".into();
        return done(res, 0);
    }
    let locked_blocking = pre
        .per_class
        .values()
        .flatten()
        .any(|i| i.severity == Severity::Error && (i.code == codes::VERROU_INVALIDE || i.code == codes::VERROU_DEPASSE));
    if pre.global_blocking() || locked_blocking {
        let first = pre_issues.iter().find(|i| i.severity == Severity::Error).map(|i| i.message.clone()).unwrap_or_default();
        res.title = "Génération impossible : contrôles préalables".into();
        res.message = format!("Les contrôles préalables démontrent une impossibilité ou un paramétrage incohérent. {first}");
        return done(res, 0);
    }

    let comps = components(project, &scope, mode);
    let current_report = validate(project);

    // ---------------------------------------------------------------- composantes bloquées
    // Une composante est bloquée si les contrôles préalables démontrent qu'aucun emploi du
    // temps complet n'existe pour l'une de ses classes ou l'un de ses professeurs. Les
    // composantes sont indépendantes (aucun professeur commun) : les autres restent
    // générables.
    let mut searchable: Vec<Vec<u32>> = vec![];
    let mut excluded_comps: Vec<Vec<u32>> = vec![];
    for comp in &comps {
        let teachers = if mode == GenerationMode::WithTeachers { comp_teachers(project, comp) } else { vec![] };
        let blocked = comp.iter().any(|&c| pre.class_blocking(c)) || teachers.iter().any(|&t| pre.teacher_blocking(t));
        if blocked {
            let reasons: Vec<String> = comp
                .iter()
                .flat_map(|c| pre.per_class.get(c).into_iter().flatten())
                .chain(teachers.iter().flat_map(|t| pre.per_teacher.get(t).into_iter().flatten()))
                .filter(|i| i.severity == Severity::Error)
                .map(|i| i.message.clone())
                .collect();
            let blocking_teachers: Vec<u32> = teachers.iter().copied().filter(|&t| pre.teacher_blocking(t)).collect();
            let kept: Vec<&Lesson> =
                project.lessons.iter().filter(|l| project.lesson_classes(l).iter().any(|c| comp.contains(c))).collect();
            let remaining: Minutes = comp.iter().filter_map(|&c| current_report.class(c)).map(|c| c.total_remaining).sum();
            res.excluded.push(ExcludedGroup {
                class_ids: comp.clone(),
                class_names: comp.iter().filter_map(|&c| project.class(c)).map(|c| c.name.clone()).collect(),
                teacher_ids: blocking_teachers.clone(),
                teacher_names: blocking_teachers.iter().filter_map(|&t| project.teacher(t)).map(|t| t.name.clone()).collect(),
                reasons,
                kept_lessons: kept.len(),
                kept_minutes: kept.iter().map(|l| l.duration * l.weeks.multiplicity()).sum(),
                remaining_minutes: remaining,
            });
            excluded_comps.push(comp.clone());
        } else {
            searchable.push(comp.clone());
        }
    }
    let excluded_classes: Vec<u32> = excluded_comps.iter().flatten().copied().collect();
    let excluded_names =
        |r: &GenerationResult| -> String { r.excluded.iter().flat_map(|g| g.class_names.clone()).collect::<Vec<_>>().join(", ") };
    let excluded_explanation = |g: &ExcludedGroup| -> String {
        format!(
            "Impossibilité démontrée par les contrôles préalables : {} En génération partielle, cette classe est exclue et son planning actuel est conservé tel quel à l'acceptation ({} cours, {} placées, {} non placées).",
            g.reasons.join(" "),
            g.kept_lessons,
            fmt_duration(g.kept_minutes),
            fmt_duration(g.remaining_minutes)
        )
    };
    if !res.excluded.is_empty() && (!req.allow_partial || searchable.is_empty()) {
        res.partial_available = !searchable.is_empty();
        for g in res.excluded.clone() {
            for &cid in &g.class_ids {
                res.classes.push(class_result(project, cid, ClassStatus::Infeasible, excluded_explanation(&g)));
            }
        }
        for comp in &searchable {
            for &cid in comp {
                res.classes.push(class_result(
                    project,
                    cid,
                    ClassStatus::NotSearched,
                    "Non traitée : ses professeurs ne sont pas concernés par l'impossibilité ; elle peut être générée par une génération partielle.".into(),
                ));
            }
        }
        res.classes.sort_by_key(|c| project.classes.iter().position(|x| x.id == c.class_id));
        res.title = "Impossibilité démontrée pour une partie des classes".into();
        res.message = if res.partial_available {
            format!(
                "Aucun emploi du temps complet n'existe pour : {} (voir les explications). Les autres classes ne partagent aucun professeur avec elles : vous pouvez lancer une génération partielle, qui les générera et conservera le planning actuel des classes exclues. Rien n'a été modifié.",
                excluded_names(&res)
            )
        } else {
            format!(
                "Aucun emploi du temps complet n'existe pour : {}. Corrigez les causes indiquées puis relancez. Rien n'a été modifié.",
                excluded_names(&res)
            )
        };
        return done(res, 0);
    }

    // ---------------------------------------------------------------- phase 1 : recherche
    // Cours conservés pour la recherche : autres classes, verrouillés, salles imposées et
    // planning des classes exclues (leurs salles et professeurs restent occupés).
    let keep = |l: &Lesson| -> bool {
        let classes = project.lesson_classes(l);
        !classes.iter().any(|c| scope.contains(c)) || classes.iter().any(|c| excluded_classes.contains(c)) || fate(project, l) == Fate::Kept
    };
    let kept_search: Vec<&Lesson> = project.lessons.iter().filter(|l| keep(l)).collect();
    // Mode avec salles : des classes sans professeur commun peuvent partager une salle ;
    // elles sont alors recherchées ensemble.
    if project.settings.rooms.enabled && searchable.len() > 1 {
        searchable = merge_by_rooms(project, searchable);
    }
    let search_total: u32 = searchable.iter().map(|c| c.len() as u32).sum();
    ctrl.progress.classes_total.store(search_total, Ordering::Relaxed);
    let mut results: Vec<(Vec<u32>, CompOutcome, u64)> = vec![];
    let mut retry: Vec<usize> = vec![];
    let mut classes_left = search_total;
    for comp in &searchable {
        if ctrl.is_cancelled() {
            break;
        }
        let t0 = Instant::now();
        let left = deadline.saturating_duration_since(t0);
        let share = left.mul_f64(comp.len() as f64 / classes_left.max(1) as f64);
        let search = build_search(project, comp, mode, &kept_search, t0 + share, ctrl);
        let o = solve(search, t0 + share, ctrl);
        if o.status == ClassStatus::TimeLimit {
            retry.push(results.len());
        }
        results.push((comp.clone(), o, t0.elapsed().as_millis() as u64));
        classes_left = classes_left.saturating_sub(comp.len() as u32);
        ctrl.progress.classes_done.fetch_add(comp.len() as u32, Ordering::Relaxed);
    }
    // Second passage avec le temps restant pour les composantes ayant atteint leur part.
    for idx in retry {
        if ctrl.is_cancelled() || Instant::now() >= deadline {
            break;
        }
        let comp = results[idx].0.clone();
        let t0 = Instant::now();
        let search = build_search(project, &comp, mode, &kept_search, deadline, ctrl);
        let o = solve(search, deadline, ctrl);
        let prev_unplaced: Minutes = results[idx].1.unplaced.values().flatten().map(|u| u.minutes).sum();
        let new_unplaced: Minutes = o.unplaced.values().flatten().map(|u| u.minutes).sum();
        let nodes = results[idx].1.nodes + o.nodes;
        let elapsed = results[idx].2 + t0.elapsed().as_millis() as u64;
        if o.status == ClassStatus::Complete || o.status == ClassStatus::Infeasible || new_unplaced < prev_unplaced {
            results[idx] = (comp, CompOutcome { nodes, ..o }, elapsed);
        } else {
            results[idx].1.nodes = nodes;
            results[idx].2 = elapsed;
        }
    }
    let mut nodes: u64 = results.iter().map(|r| r.1.nodes).sum();
    let all_complete = results.len() == searchable.len() && results.iter().all(|r| r.1.status == ClassStatus::Complete);
    if all_complete {
        res.first_complete_ms =
            results.iter().filter_map(|x| x.1.found_at).max().map(|t| t.saturating_duration_since(started).as_millis() as u64);
    }
    if ctrl.is_cancelled() && !all_complete {
        res.outcome = Outcome::Cancelled;
        res.title = "Génération annulée".into();
        res.message = "La génération a été annulée avant d'obtenir une solution complète. Le planning existant est inchangé.".into();
        return done(res, nodes);
    }

    // ---------------------------------------------------------------- phase 2 : amélioration
    let effort = req.optimization_effort.unwrap_or(DEFAULT_OPTIMIZATION_EFFORT);
    let unoptimized: Vec<Vec<PlacedLesson>> = results.iter().map(|r| r.1.lessons.clone()).collect();
    let mut opt_summary: Option<OptimizationSummary> = None;
    if effort > 0 && results.iter().any(|r| r.1.status == ClassStatus::Complete) && !ctrl.is_cancelled() {
        ctrl.progress.phase.store(1, Ordering::Relaxed);
        let mut summary = OptimizationSummary::default();
        let mut left: u32 = results.iter().filter(|r| r.1.status == ClassStatus::Complete).map(|r| r.0.len() as u32).sum();
        for r in results.iter_mut().filter(|r| r.1.status == ClassStatus::Complete) {
            let now = Instant::now();
            let share = deadline.saturating_duration_since(now).mul_f64(r.0.len() as f64 / left.max(1) as f64);
            left = left.saturating_sub(r.0.len() as u32);
            let out = optimize(OptRequest {
                project,
                comp: &r.0,
                fixed: &kept_search,
                placed: r.1.lessons.clone(),
                with_teachers: mode == GenerationMode::WithTeachers,
                deadline: now + share,
                ctrl,
                seed: 0x0C0F_FEE0 ^ (r.0[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
                effort,
            });
            summary.initial_score += out.initial;
            summary.final_score += out.best;
            summary.iterations += out.iterations;
            summary.improvements += out.improvements;
            summary.stop = summary.stop.max_with(out.stop);
            nodes += out.iterations;
            if out.best < out.initial {
                r.1.lessons = out.placed;
            }
        }
        opt_summary = Some(summary);
    }

    // ---------------------------------------------------------------- proposition
    // Cours conservés : verrouillés, autres classes, et tout le planning actuel des
    // classes exclues (génération partielle).
    let kept: Vec<&Lesson> = project.lessons.iter().filter(|l| keep(l)).collect();
    let assemble = |sets: &[Vec<PlacedLesson>]| -> Project {
        let mut candidate = project.clone();
        candidate.lessons = kept.iter().map(|l| (*l).clone()).collect();
        for set in sets {
            for pl in set {
                // Cours existant replacé : même identifiant, verrou et imposition conservés.
                if let Some(orig) = pl.origin.and_then(|o| project.lesson(o)) {
                    candidate.lessons.push(Lesson { day: pl.day, start: pl.start, room_id: pl.room_id, ..orig.clone() });
                    continue;
                }
                let id = candidate.alloc_id();
                candidate.lessons.push(Lesson {
                    id,
                    class_id: pl.class_id,
                    subject_id: pl.subject_id,
                    day: pl.day,
                    start: pl.start,
                    duration: pl.duration,
                    weeks: pl.weeks,
                    locked: false,
                    room_id: pl.room_id,
                    room_fixed: false,
                    group_id: pl.group_id,
                    align_id: pl.align_id,
                });
            }
        }
        candidate.lessons.sort_by_key(|l| (l.class_id, l.day, l.start, l.id));
        // Mode « avec salles » : salles des cours placés du périmètre (y compris les cours
        // verrouillés sans salle), sans déplacer de cours.
        if project.settings.rooms.enabled {
            let targets: Vec<u32> = candidate
                .lessons
                .iter()
                .filter(|l| scope.contains(&l.class_id) && !excluded_classes.contains(&l.class_id) && l.room_id.is_none())
                .map(|l| l.id)
                .collect();
            crate::rooms::assign_rooms(&mut candidate, &targets);
        }
        candidate
    };
    let mut base_fixed = project.clone();
    base_fixed.lessons = kept.iter().map(|l| (*l).clone()).collect();
    let before: std::collections::HashSet<String> = validate(&base_fixed).errors().map(|i| i.key()).collect();
    let problems_of = |candidate: &Project, report: &Report| -> Vec<Issue> {
        let mut problems: Vec<Issue> = report
            .errors()
            .filter(|i| !before.contains(&i.key()))
            .filter(|i| mode == GenerationMode::WithTeachers || !is_teacher_code(&i.code))
            .cloned()
            .collect();
        problems.extend(check_locked_preserved(project, candidate));
        for (comp, o, _) in &results {
            if o.status != ClassStatus::Complete {
                continue;
            }
            for &cid in comp {
                // Les salles manquantes (mode avec salles) sont traitées à part : seul le
                // volume placé est contrôlé ici.
                if report.class(cid).is_some_and(|c| c.total_remaining > 0) {
                    let name = project.class(cid).map(|c| c.name.clone()).unwrap_or_default();
                    problems.push(Issue::error(
                        codes::ERREUR_INTERNE,
                        format!("{name} : la solution annoncée complète ne l'est pas selon le validateur."),
                    ));
                }
            }
        }
        problems
    };
    let optimized_sets: Vec<Vec<PlacedLesson>> = results.iter().map(|r| r.1.lessons.clone()).collect();
    let changed = optimized_sets != unoptimized;
    let mut candidate = assemble(&optimized_sets);
    let mut report = validate(&candidate);
    let mut problems = problems_of(&candidate, &report);
    if changed {
        // Garde-fou : la proposition améliorée ne doit ni introduire de violation, ni avoir
        // un score moins bon que la première solution complète (à poids identiques).
        let plain = assemble(&unoptimized);
        let score_of = |p: &Project| if mode == GenerationMode::WithTeachers { quality(p).score } else { quality_classes(p).score };
        let worse = score_of(&candidate) > score_of(&plain);
        if !problems.is_empty() || worse {
            let plain_report = validate(&plain);
            let plain_problems = problems_of(&plain, &plain_report);
            if plain_problems.is_empty() {
                candidate = plain;
                report = plain_report;
                problems = plain_problems;
                if let Some(s) = opt_summary.as_mut() {
                    s.reverted = true;
                    s.final_score = s.initial_score;
                }
            }
        }
    }

    // Résultats par classe.
    for (comp, o, ms) in &results {
        for &cid in comp {
            let class = project.class(cid).expect("classe");
            let unplaced = o.unplaced.get(&cid).cloned().unwrap_or_default();
            let unplaced_total: Minutes = unplaced.iter().map(|u| u.minutes).sum();
            let together = if comp.len() > 1 {
                format!(" (résolue avec {} autre(s) classe(s) partageant des professeurs)", comp.len() - 1)
            } else {
                String::new()
            };
            let explanation = match o.status {
                ClassStatus::Complete => format!("Emploi du temps complet{together}."),
                ClassStatus::Infeasible => format!(
                    "Impossibilité démontrée{together} : la recherche exhaustive n'a trouvé aucun emploi du temps complet respectant les contraintes obligatoires. {} non placées pour cette classe dans la meilleure proposition.",
                    fmt_duration(unplaced_total)
                ),
                ClassStatus::TimeLimit => format!(
                    "Limite de temps atteinte sans solution complète{together} ({} non placées). Ce n'est pas une preuve d'impossibilité : augmentez la limite de temps ou assouplissez les contraintes.",
                    fmt_duration(unplaced_total)
                ),
                ClassStatus::Unproven => format!(
                    "Aucune solution complète trouvée avec les salles{together} ({} non placées). Le choix des salles n'étant pas exhaustif, ce n'est pas une preuve d'impossibilité : ajoutez des salles compatibles, assouplissez les besoins ou augmentez la limite de temps.",
                    fmt_duration(unplaced_total)
                ),
                ClassStatus::Cancelled => "Annulée.".to_string(),
                ClassStatus::NotSearched | ClassStatus::Excluded => "Classe non traitée.".to_string(),
            };
            res.classes.push(ClassResult {
                class_id: cid,
                class_name: class.name.clone(),
                status: o.status,
                unplaced,
                unplaced_total,
                nodes: o.nodes,
                elapsed_ms: *ms,
                explanation,
                component_size: comp.len(),
            });
        }
    }
    for g in res.excluded.clone() {
        for &cid in &g.class_ids {
            let mut c = class_result(project, cid, ClassStatus::Excluded, excluded_explanation(&g));
            c.unplaced_total = current_report.class(cid).map(|r| r.total_remaining).unwrap_or(0);
            c.component_size = g.class_ids.len();
            res.classes.push(c);
        }
    }
    for &cid in &scope {
        if !res.classes.iter().any(|c| c.class_id == cid) {
            res.classes.push(class_result(project, cid, ClassStatus::NotSearched, "Classe non traitée.".into()));
        }
    }
    res.classes.sort_by_key(|c| project.classes.iter().position(|x| x.id == c.class_id));

    if !problems.is_empty() {
        res.outcome = Outcome::InternalError;
        res.title = "Erreur interne : proposition rejetée".into();
        res.message = format!(
            "Le validateur indépendant a rejeté la proposition ({} problème(s)). Elle n'est pas proposée. Premier problème : {}",
            problems.len(),
            problems[0].message
        );
        return done(res, nodes);
    }

    let any = |r: &GenerationResult, st: ClassStatus| r.classes.iter().any(|c| c.status == st);
    let names = |r: &GenerationResult, st: ClassStatus| -> String {
        r.classes.iter().filter(|c| c.status == st).map(|c| c.class_name.clone()).collect::<Vec<_>>().join(", ")
    };
    let unplaced_total: Minutes = res.classes.iter().filter(|c| c.status != ClassStatus::Excluded).map(|c| c.unplaced_total).sum();
    let placed_new = candidate.lessons.len() > kept.len();
    let teacher_conflicts = report.issues.iter().filter(|i| i.severity == Severity::Error && is_teacher_code(&i.code)).count();
    let searched_complete = !any(&res, ClassStatus::Infeasible)
        && !any(&res, ClassStatus::TimeLimit)
        && !any(&res, ClassStatus::NotSearched)
        && !any(&res, ClassStatus::Unproven);
    let rooms_missing = if project.settings.rooms.enabled {
        candidate
            .lessons
            .iter()
            .filter(|l| scope.contains(&l.class_id) && !excluded_classes.contains(&l.class_id) && l.room_id.is_none())
            .count()
    } else {
        0
    };
    res.rooms_missing = rooms_missing;
    res.proposal_complete = searched_complete && res.excluded.is_empty() && rooms_missing == 0;
    res.comparison = Some(Comparison { current: plan_side(original, &validate(original)), proposed: plan_side(&candidate, &report) });
    let opt_note = |s: &Option<OptimizationSummary>| -> String {
        match s {
            None => String::new(),
            Some(s) if s.reverted => {
                " L'amélioration a été écartée (contrôle de sécurité) : la première solution complète est proposée.".into()
            }
            Some(s) => {
                let stop = match s.stop {
                    OptStop::Budget | OptStop::Nothing => "",
                    OptStop::TimeLimit => " (interrompue par la limite de temps)",
                    OptStop::Cancelled => " (interrompue par l'annulation)",
                };
                if s.final_score < s.initial_score {
                    format!(
                        " Préférences améliorées après la première solution{stop} : score {} → {} (plus bas = meilleur ; ce n'est pas une preuve d'optimalité).",
                        s.initial_score, s.final_score
                    )
                } else {
                    format!(" Aucune amélioration des préférences trouvée{stop} : score {}.", s.initial_score)
                }
            }
        }
    };
    let note = opt_note(&opt_summary);
    res.optimization = opt_summary;
    let proposal = Proposal { lessons: candidate.lessons.clone(), next_id: candidate.next_id };

    if ctrl.is_cancelled() {
        // Annulation pendant l'amélioration : la meilleure solution complète déjà obtenue
        // reste consultable, sans être appliquée.
        res.outcome = Outcome::Cancelled;
        res.title = "Génération annulée — meilleure proposition disponible".into();
        res.message = format!(
            "La génération a été annulée pendant l'amélioration. La meilleure proposition complète obtenue jusque-là peut être consultée ; elle n'est appliquée que si vous l'acceptez.{note}"
        );
        res.proposal = Some(proposal);
        res.report = Some(report);
        return done(res, nodes);
    }
    if searched_complete && res.excluded.is_empty() && rooms_missing > 0 {
        // Mode avec salles : les cours sont placés mais certains n'ont pas de salle.
        res.outcome = Outcome::Partial;
        res.title = "Proposition partielle : salles manquantes".into();
        res.message = format!(
            "Ce n'est pas une solution complète : tous les volumes sont placés mais {rooms_missing} cours n'ont pas de salle. Les salles sont affectées après le placement, sans déplacer les cours : ce n'est pas une preuve d'impossibilité. Affectez-les manuellement ou ajoutez des salles compatibles.{note}"
        );
        res.proposal = Some(proposal);
        res.report = Some(report);
        return done(res, nodes);
    }
    if searched_complete && res.excluded.is_empty() {
        let (title, message) = match mode {
            GenerationMode::WithTeachers if teachers_assigned => (
                "Solution complète valide avec professeurs",
                format!(
                    "Tous les volumes sont placés pour {} classe(s), en respectant les contraintes des classes et des professeurs (vérifié par le validateur indépendant). Acceptez la proposition pour remplacer le planning actuel.",
                    res.classes.len()
                ),
            ),
            GenerationMode::WithTeachers => (
                "Solution complète pour les classes — affectations incomplètes",
                "Tous les volumes sont placés et les professeurs affectés sont respectés, mais des enseignements n'ont pas de professeur : ce n'est pas un emploi du temps complet avec professeurs. Complétez les affectations puis régénérez.".to_string(),
            ),
            GenerationMode::ClassesOnly => (
                "Solution complète valide (classes seules)",
                if teacher_conflicts > 0 {
                    format!(
                        "Tous les volumes sont placés pour {} classe(s). Les professeurs n'ont pas été pris en compte : {} conflit(s) de professeurs subsistent (voir Validation). Utilisez le mode « avec professeurs » pour les éviter.",
                        res.classes.len(),
                        teacher_conflicts
                    )
                } else {
                    format!("Tous les volumes sont placés pour {} classe(s). Les contraintes des professeurs n'ont pas été prises en compte.", res.classes.len())
                },
            ),
        };
        res.outcome = Outcome::Complete;
        res.title = title.into();
        res.message = format!("{message}{note}");
        res.proposal = Some(proposal);
        res.report = Some(report);
        return done(res, nodes);
    }
    if any(&res, ClassStatus::Unproven) && !any(&res, ClassStatus::TimeLimit) {
        res.outcome = Outcome::NotFound;
        res.title = "Aucune solution complète trouvée avec les salles".into();
        res.message = format!(
            "Pour : {}. La recherche avec salles choisit la salle de chaque séance sans revenir sur ce choix : ce n'est pas une preuve d'impossibilité. {}",
            names(&res, ClassStatus::Unproven),
            if placed_new {
                format!("Une proposition partielle est disponible ({} non placées sur le cycle).", fmt_duration(unplaced_total))
            } else {
                String::new()
            }
        );
        if placed_new {
            res.proposal = Some(proposal);
            res.report = Some(report);
        }
        return done(res, nodes);
    }
    if any(&res, ClassStatus::TimeLimit) {
        res.outcome = Outcome::TimeLimit;
        res.title = "Limite de temps atteinte sans solution complète".into();
        res.message = format!(
            "Aucune solution complète trouvée dans le temps imparti pour : {}. Ce n'est pas une preuve d'impossibilité. {}",
            names(&res, ClassStatus::TimeLimit),
            if placed_new {
                format!("Une proposition partielle est disponible ({} non placées sur le cycle).", fmt_duration(unplaced_total))
            } else {
                String::new()
            }
        );
        if placed_new {
            res.proposal = Some(proposal);
            res.report = Some(report);
        }
        return done(res, nodes);
    }
    if !res.excluded.is_empty() {
        // Génération partielle demandée : composantes générables traitées, classes exclues
        // conservées.
        let infeasible = names(&res, ClassStatus::Infeasible);
        res.outcome = Outcome::Partial;
        res.title = "Proposition partielle : classes exclues".into();
        res.message = format!(
            "Ce n'est pas une solution complète. Classes exclues (impossibilité démontrée) : {} — leur planning actuel est conservé tel quel si vous acceptez ({} non placées). {}{}{note}",
            excluded_names(&res),
            fmt_duration(res.excluded.iter().map(|g| g.remaining_minutes).sum()),
            if infeasible.is_empty() {
                "Les autres classes sont complètes.".to_string()
            } else {
                format!("Impossibilité démontrée aussi par la recherche pour : {infeasible}. ")
            },
            if unplaced_total > 0 { format!(" {} non placées dans les classes générées.", fmt_duration(unplaced_total)) } else { String::new() }
        );
        res.proposal = Some(proposal);
        res.report = Some(report);
        return done(res, nodes);
    }
    if placed_new {
        res.outcome = Outcome::Partial;
        res.title = "Proposition partielle".into();
        res.message = format!(
            "Ce n'est pas une solution complète : un emploi du temps complet est impossible pour : {} (impossibilité démontrée). La proposition laisse {} non placées sur le cycle.",
            names(&res, ClassStatus::Infeasible),
            fmt_duration(unplaced_total)
        );
        res.proposal = Some(proposal);
        res.report = Some(report);
        return done(res, nodes);
    }
    res.outcome = Outcome::Infeasible;
    res.title = "Impossibilité démontrée".into();
    res.message = format!(
        "Aucun emploi du temps complet n'existe pour : {}. Consultez les explications par classe.",
        names(&res, ClassStatus::Infeasible)
    );
    done(res, nodes)
}
