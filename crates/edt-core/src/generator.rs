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
//! - **Amélioration** : solutions complètes supplémentaires (budget borné) ; la meilleure
//!   selon la pénalité de préférences du validateur est conservée.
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
use crate::model::*;
use crate::precheck::{fixed_lessons, is_teacher_code, precheck_mode};
use crate::time::{fmt_duration, Minutes};
use crate::validate::{check_locked_preserved, validate, PlanningStatus, Report};

pub use crate::model::GenerationMode;

/// Paramètres d'une génération.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GenerationRequest {
    /// Classes à générer (`None` = toutes). Les autres classes sont conservées telles quelles.
    #[serde(default)]
    pub class_ids: Option<Vec<u32>>,
    /// Limite de temps en millisecondes.
    pub time_limit_ms: u64,
    #[serde(default)]
    pub mode: GenerationMode,
}

/// Suivi partagé (progression, annulation) entre le fil de calcul et l'interface.
#[derive(Debug, Default)]
pub struct Progress {
    pub nodes: AtomicU64,
    pub classes_done: AtomicU32,
    pub classes_total: AtomicU32,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unplaced {
    pub subject_id: u32,
    pub minutes: Minutes,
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
    /// Temps écoulé jusqu'à la première solution complète (toutes les composantes), si
    /// une solution complète a été trouvée.
    #[serde(default)]
    pub first_complete_ms: Option<u64>,
}

// ------------------------------------------------------------------ moteur

#[derive(Clone, Copy, Debug)]
struct Cand {
    dur: Minutes,
    day: usize,
    start: Minutes,
    mask: u128,
}

struct Unit {
    class: usize,
    subject_id: u32,
    teacher: Option<usize>,
    remaining: Minutes,
    cands: Vec<Cand>,
    /// reach[k] : un reste de k pas est atteignable avec les durées autorisées.
    reach: Vec<bool>,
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
}

#[derive(Clone, Copy, Debug)]
struct Move {
    unit: usize,
    cand: usize,
    pat: Pat,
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
    class_ids: Vec<u32>,
    cocc: Vec<Week2<u128>>,
    cload: Vec<Week2<Minutes>>,
    cweek: Vec<[Minutes; 2]>,
    crem: Vec<Minutes>,
    tocc: Vec<Week2<u128>>,
    tavail: Vec<Week2<u128>>,
    tload: Vec<Week2<Minutes>>,
    trem: Vec<Minutes>,
    units: Vec<Unit>,
    class_units: Vec<Vec<usize>>,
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
    deadline: Instant,
    ctrl: &'a GenerationControl,
    rng: u64,
    noise: bool,
    partial: bool,
}

impl<'a> Search<'a> {
    fn key(&self, u: usize, cand: usize, pat: Pat) -> usize {
        pat as usize * self.units[u].cands.len() + cand
    }

    fn feasible(&self, u: usize, ci: usize, pat: Pat) -> bool {
        let unit = &self.units[u];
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
            let m = self.cocc[unit.class][w][c.day];
            if m & c.mask != 0 || !self.lunch.ok(m | c.mask) {
                return false;
            }
            if let Some(t) = unit.teacher {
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
        true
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
        let c = self.units[u].class;
        for &x in &self.class_units[c] {
            self.dirty[x] = true;
        }
        if let Some(t) = self.units[u].teacher {
            for &x in &self.teacher_units[t] {
                self.dirty[x] = true;
            }
        }
    }

    fn class_capacity_ok(&self, c: usize) -> bool {
        let mut free = 0;
        for w in 0..2 {
            for d in 0..self.day_open.len() {
                free += (self.day_open[d] & !self.cocc[c][w][d]).count_ones() * self.step;
            }
        }
        self.crem[c] <= free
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
        let cls = unit.class;
        let step = self.step as i64;
        let mut score: i64 = 0;
        if mv.pat != Pat::Both {
            let w = mv.pat.weeks()[0];
            score += if unit.remaining >= 2 * c.dur { 40 } else { 4 };
            let after = self.cweek[cls][w] as i64 + c.dur as i64 - self.cweek[cls][1 - w] as i64;
            score += after.max(0) / step * 3;
        }
        let first_slot = c.start / self.step;
        let last_slot = first_slot + c.dur / self.step;
        let weeks = mv.pat.weeks();
        let mut per_week: i64 = 0;
        for &w in weeks {
            let m = self.cocc[cls][w][c.day];
            per_week += self.unit_day[mv.unit][w][c.day] as i64 * 30;
            if m == 0 {
                per_week += 2;
            } else {
                let before = first_slot > 0 && (m >> (first_slot - 1)) & 1 == 1;
                let after = last_slot < 128 && (m >> last_slot) & 1 == 1;
                if before || after {
                    per_week -= 4;
                } else {
                    let below = m & ((1u128 << first_slot) - 1);
                    let above = if last_slot >= 128 { 0 } else { m >> last_slot };
                    let d1 = if below != 0 { first_slot - (127 - below.leading_zeros()) - 1 } else { 99 };
                    let d2 = if above != 0 { above.trailing_zeros() } else { 99 };
                    per_week += d1.min(d2) as i64 * 3;
                }
            }
            per_week += self.cload[cls][w][c.day] as i64 / 45;
            if let Some(t) = unit.teacher {
                per_week += self.tload[t][w][c.day] as i64 / 60;
            }
        }
        score += per_week / weeks.len() as i64;
        score += (first_slot.saturating_sub(self.day_start_slot[c.day])) as i64 / 2;
        if unit.remaining >= 4 * c.dur {
            score -= c.dur as i64 / step;
        }
        if self.noise {
            score += (self.next_rand() % 5) as i64;
        }
        score
    }

    fn apply(&mut self, mv: Move) {
        let (cls, teacher, c) = {
            let u = &self.units[mv.unit];
            (u.class, u.teacher, u.cands[mv.cand])
        };
        for &w in mv.pat.weeks() {
            self.cocc[cls][w][c.day] |= c.mask;
            self.cload[cls][w][c.day] += c.dur;
            self.cweek[cls][w] += c.dur;
            self.unit_day[mv.unit][w][c.day] += 1;
            if let Some(t) = teacher {
                self.tocc[t][w][c.day] |= c.mask;
                self.tload[t][w][c.day] += c.dur;
            }
        }
        let contrib = c.dur * mv.pat.mult();
        self.units[mv.unit].remaining -= contrib;
        self.crem[cls] -= contrib;
        if let Some(t) = teacher {
            self.trem[t] -= contrib;
        }
        self.total_rem -= contrib;
        self.placed_minutes += contrib;
        self.placed.push(mv);
        self.mark_dirty(mv.unit);
    }

    fn undo(&mut self, mv: Move) {
        let (cls, teacher, c) = {
            let u = &self.units[mv.unit];
            (u.class, u.teacher, u.cands[mv.cand])
        };
        for &w in mv.pat.weeks() {
            self.cocc[cls][w][c.day] &= !c.mask;
            self.cload[cls][w][c.day] -= c.dur;
            self.cweek[cls][w] -= c.dur;
            self.unit_day[mv.unit][w][c.day] -= 1;
            if let Some(t) = teacher {
                self.tocc[t][w][c.day] &= !c.mask;
                self.tload[t][w][c.day] -= c.dur;
            }
        }
        let contrib = c.dur * mv.pat.mult();
        self.units[mv.unit].remaining += contrib;
        self.crem[cls] += contrib;
        if let Some(t) = teacher {
            self.trem[t] += contrib;
        }
        self.total_rem += contrib;
        self.placed_minutes -= contrib;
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
        // Capacité de la classe et du professeur touchés par le dernier placement.
        if !self.partial {
            if let Some(mv) = self.placed.last() {
                let u = &self.units[mv.unit];
                if !self.class_capacity_ok(u.class) || u.teacher.is_some_and(|t| !self.teacher_capacity_ok(t)) {
                    return Status::Exhausted;
                }
            }
        }
        // MRV sur les enseignements restants (compteurs en cache).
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
        let mut moves: Vec<(i64, Move)> = vec![];
        for ci in 0..self.units[u].cands.len() {
            for pat in PATS {
                if self.feasible(u, ci, pat) {
                    let mv = Move { unit: u, cand: ci, pat };
                    let sc = self.score(&mv);
                    moves.push((sc, mv));
                }
            }
        }
        moves.sort_by_key(|(sc, mv)| (*sc, mv.pat as u8, mv.cand));
        for (_, mv) in moves {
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
        (0..self.class_ids.len()).all(|c| self.class_capacity_ok(c)) && (0..self.tocc.len()).all(|t| self.teacher_capacity_ok(t))
    }
}

/// (classe, matière, jour, début, durée, occurrence)
type PlacedLesson = (u32, u32, u8, Minutes, Minutes, WeekPattern);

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

    // Professeurs de la composante (mode avec professeurs).
    let mut teacher_ids: Vec<u32> = vec![];
    let classes: Vec<&Class> = comp.iter().filter_map(|&id| project.class(id)).collect();
    if mode == GenerationMode::WithTeachers {
        for c in &classes {
            for (&sid, &tid) in &c.assignments {
                let expected = project.subject(sid).map(|s| project.cycle_expected(c, s)).unwrap_or(0);
                if expected > 0 && project.teacher(tid).is_some() && !teacher_ids.contains(&tid) {
                    teacher_ids.push(tid);
                }
            }
        }
    }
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

    let mut cocc: Vec<Week2<u128>> = vec![];
    let mut cload: Vec<Week2<Minutes>> = vec![];
    let mut cweek = vec![];
    let mut units: Vec<Unit> = vec![];
    for (ci, class) in classes.iter().enumerate() {
        let mut occ = empty();
        let mut load = zero();
        let mine: Vec<&&Lesson> = fixed.iter().filter(|l| l.class_id == class.id).collect();
        for l in &mine {
            mark(&mut occ, &mut load, l);
        }
        cweek.push([load[0].iter().sum(), load[1].iter().sum()]);
        cocc.push(occ);
        cload.push(load);
        for subject in &project.subjects {
            let expected = project.cycle_expected(class, subject);
            let locked: Minutes = mine.iter().filter(|l| l.subject_id == subject.id).map(|l| l.duration * l.weeks.multiplicity()).sum();
            let remaining = expected.saturating_sub(locked);
            if remaining == 0 {
                continue;
            }
            let teacher = if mode == GenerationMode::WithTeachers {
                class.assignments.get(&subject.id).and_then(|tid| teacher_ids.iter().position(|x| x == tid))
            } else {
                None
            };
            let mut rules: Vec<&DurationRule> = subject.enabled_rules().collect();
            rules.sort_by_key(|r| std::cmp::Reverse(r.minutes));
            let mut cands = vec![];
            for r in &rules {
                for (di, d) in days.iter().enumerate() {
                    let mut t = d.start;
                    while t + r.minutes <= d.end {
                        let mask = bits(slot(t), slot(t + r.minutes));
                        let usable = match teacher {
                            Some(ti) => (0..2).any(|w| tavail[ti][w][di] & mask == mask),
                            None => day_open[di] & mask == mask,
                        };
                        if usable && day_open[di] & mask == mask && r.allows_end(t + r.minutes) {
                            cands.push(Cand { dur: r.minutes, day: di, start: t, mask });
                        }
                        t += step;
                    }
                }
            }
            let coins: Vec<usize> = rules.iter().map(|r| (r.minutes / step) as usize).collect();
            let n = (remaining / step) as usize;
            let mut reach = vec![false; n + 1];
            reach[0] = true;
            for i in 1..=n {
                reach[i] = coins.iter().any(|&c| c > 0 && c <= i && reach[i - c]);
            }
            units.push(Unit { class: ci, subject_id: subject.id, teacher, remaining, cands, reach });
        }
    }
    let mut class_units = vec![vec![]; classes.len()];
    let mut teacher_units = vec![vec![]; teacher_ids.len()];
    let mut crem = vec![0; classes.len()];
    let mut trem = vec![0; teacher_ids.len()];
    for (i, u) in units.iter().enumerate() {
        class_units[u.class].push(i);
        crem[u.class] += u.remaining;
        if let Some(t) = u.teacher {
            teacher_units[t].push(i);
            trem[t] += u.remaining;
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
        class_ids: classes.iter().map(|c| c.id).collect(),
        cocc,
        cload,
        cweek,
        crem,
        tocc,
        tavail,
        tload,
        trem,
        unit_day: (0..nu).map(|_| [vec![0u8; nd], vec![0u8; nd]]).collect(),
        units,
        class_units,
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
        deadline,
        ctrl,
        rng: 0x9E37_79B9_7F4A_7C15 ^ comp.first().copied().unwrap_or(0) as u64,
        noise: false,
        partial: false,
    }
}

struct CompOutcome {
    status: ClassStatus,
    /// Instant de la première solution complète de la composante.
    found_at: Option<Instant>,
    lessons: Vec<PlacedLesson>,
    /// Reste non placé par (classe, matière).
    unplaced: BTreeMap<u32, Vec<Unplaced>>,
    nodes: u64,
}

fn to_lessons(search: &Search, moves: &[Move]) -> Vec<PlacedLesson> {
    moves
        .iter()
        .map(|mv| {
            let u = &search.units[mv.unit];
            let c = u.cands[mv.cand];
            (search.class_ids[u.class], u.subject_id, search.day_ids[c.day], c.start, c.dur, mv.pat.to_pattern())
        })
        .collect()
}

/// Pénalité de préférences des classes d'une composante (validateur central).
type Evaluator<'e> = &'e dyn Fn(&[PlacedLesson]) -> u32;

fn solve(mut search: Search, deadline: Instant, improve_budget: Duration, ctrl: &GenerationControl, eval: Evaluator) -> CompOutcome {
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
            search.rng ^= round.wrapping_mul(0xD1B5_4A32_D192_ED03);
            let r = search.dfs();
            total_nodes += search.nodes;
            match r {
                Status::Found => {
                    found_at = Some(Instant::now());
                    break ClassStatus::Complete;
                }
                // Recherche complète terminée sans solution : impossibilité démontrée.
                Status::Exhausted => break ClassStatus::Infeasible,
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
    if status == ClassStatus::Infeasible && !ctrl.is_cancelled() {
        search.partial = true;
        search.noise = false;
        search.reset_round();
        search.node_limit = 20_000;
        search.deadline = deadline.max(Instant::now() + Duration::from_millis(200));
        let _ = search.dfs();
        total_nodes += search.nodes;
    }
    let mut lessons = to_lessons(&search, &search.best);
    // Amélioration des préférences (budget borné).
    if status == ClassStatus::Complete {
        let first_nodes = search.nodes.max(200);
        let improve_deadline = deadline.min(Instant::now() + improve_budget);
        let mut best_pen = eval(&lessons);
        for i in 0..24u64 {
            if best_pen == 0 || ctrl.is_cancelled() || Instant::now() >= improve_deadline {
                break;
            }
            search.best.clear();
            search.best_minutes = 0;
            search.reset_round();
            search.node_limit = first_nodes * 4;
            search.noise = true;
            search.rng ^= (i + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            search.deadline = improve_deadline;
            let r = search.dfs();
            total_nodes += search.nodes;
            if r == Status::Found {
                let cand = to_lessons(&search, &search.best);
                let pen = eval(&cand);
                if pen < best_pen {
                    best_pen = pen;
                    lessons = cand;
                }
            }
        }
    }
    let mut unplaced: BTreeMap<u32, Vec<Unplaced>> = BTreeMap::new();
    for u in &search.units {
        let cid = search.class_ids[u.class];
        let placed: Minutes = lessons.iter().filter(|l| l.0 == cid && l.1 == u.subject_id).map(|l| l.4 * l.5.multiplicity()).sum();
        let missing = u.remaining.saturating_sub(placed);
        if missing > 0 {
            unplaced.entry(cid).or_default().push(Unplaced { subject_id: u.subject_id, minutes: missing });
        }
    }
    CompOutcome { status, found_at, lessons, unplaced, nodes: total_nodes }
}

/// Composantes de classes liées par un professeur commun (mode avec professeurs) ;
/// une classe par composante en mode « classes seules ».
fn components(project: &Project, scope: &[u32], mode: GenerationMode) -> Vec<Vec<u32>> {
    let n = scope.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut Vec<usize>, x: usize) -> usize {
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
    if mode == GenerationMode::WithTeachers {
        let mut first_class_of: BTreeMap<u32, usize> = BTreeMap::new();
        for (i, &cid) in scope.iter().enumerate() {
            let Some(c) = project.class(cid) else { continue };
            for (&sid, &tid) in &c.assignments {
                let expected = project.subject(sid).map(|s| project.cycle_expected(c, s)).unwrap_or(0);
                if expected == 0 || project.teacher(tid).is_none() {
                    continue;
                }
                match first_class_of.get(&tid) {
                    Some(&j) => {
                        let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                        parent[a] = b;
                    }
                    None => {
                        first_class_of.insert(tid, i);
                    }
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (i, &cid) in scope.iter().enumerate() {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(cid);
    }
    let mut out: Vec<Vec<u32>> = groups.into_values().collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.len()));
    out
}

/// Pénalité de préférences pour les classes `comp` avec les cours conservés + placés.
fn comp_penalty(project: &Project, comp: &[u32], fixed: &[&Lesson], placed: &[PlacedLesson]) -> u32 {
    let mut p = Project {
        id: String::new(),
        name: String::new(),
        school_year: String::new(),
        settings: project.settings.clone(),
        subjects: project.subjects.clone(),
        classes: project.classes.iter().filter(|c| comp.contains(&c.id)).cloned().collect(),
        lessons: fixed.iter().filter(|l| comp.contains(&l.class_id)).map(|l| (*l).clone()).collect(),
        teachers: vec![],
        next_id: 0,
    };
    p.normalize_next_id();
    for &(class_id, subject_id, day, start, duration, weeks) in placed {
        let id = p.alloc_id();
        p.lessons.push(Lesson { id, class_id, subject_id, day, start, duration, weeks, locked: false });
    }
    validate(&p).preference_penalty
}

#[allow(clippy::too_many_arguments)]
fn finish(
    outcome: Outcome,
    mode: GenerationMode,
    title: &str,
    message: String,
    classes: Vec<ClassResult>,
    precheck: Vec<Issue>,
    proposal: Option<Proposal>,
    report: Option<Report>,
    started: Instant,
    nodes: u64,
    teachers_complete: bool,
) -> GenerationResult {
    GenerationResult {
        outcome,
        mode,
        title: title.to_string(),
        message,
        classes,
        precheck,
        proposal,
        report,
        elapsed_ms: started.elapsed().as_millis() as u64,
        nodes,
        teachers_complete,
        first_complete_ms: None,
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
    ctrl.progress.classes_total.store(scope.len() as u32, Ordering::Relaxed);
    let pre = precheck_mode(project, &scope, mode);
    let pre_issues = pre.all_issues();
    // Affectations complètes et compatibles pour le périmètre ?
    let teachers_complete = mode == GenerationMode::WithTeachers
        && !project.teachers.is_empty()
        && !pre_issues.iter().any(|i| i.code == codes::AFFECTATION_MANQUANTE || i.code == codes::AFFECTATION_INCOMPATIBLE);
    let fin = |outcome, title: &str, message: String, classes, proposal, report, nodes| {
        finish(
            outcome,
            mode,
            title,
            message,
            classes,
            pre_issues.clone(),
            proposal,
            report,
            started,
            nodes,
            teachers_complete && outcome == Outcome::Complete,
        )
    };
    if scope.is_empty() {
        return fin(
            Outcome::Infeasible,
            "Aucune classe à générer",
            "Créez au moins une classe avant de lancer la génération.".into(),
            vec![],
            None,
            None,
            0,
        );
    }
    let locked_blocking = pre
        .per_class
        .values()
        .flatten()
        .any(|i| i.severity == Severity::Error && (i.code == codes::VERROU_INVALIDE || i.code == codes::VERROU_DEPASSE));
    if pre.global_blocking() || locked_blocking {
        let first = pre_issues.iter().find(|i| i.severity == Severity::Error).map(|i| i.message.clone()).unwrap_or_default();
        return fin(
            Outcome::Infeasible,
            "Génération impossible : contrôles préalables",
            format!("Les contrôles préalables démontrent une impossibilité ou un paramétrage incohérent. {first}"),
            vec![],
            None,
            None,
            0,
        );
    }

    let fixed = fixed_lessons(project, &scope);
    let comps = components(project, &scope, mode);
    // (composante, résultat, durée)
    let mut results: Vec<(Vec<u32>, CompOutcome, u64)> = vec![];
    let mut retry: Vec<usize> = vec![];
    let mut classes_left = scope.len() as u32;
    for comp in &comps {
        if ctrl.is_cancelled() {
            break;
        }
        let t0 = Instant::now();
        let left = deadline.saturating_duration_since(t0);
        let share = left.mul_f64(comp.len() as f64 / classes_left.max(1) as f64);
        let blocked = comp.iter().any(|c| pre.class_blocking(*c));
        let comp_deadline = if blocked { t0 + share / 4 } else { t0 + share };
        let improve = Duration::from_millis(150 * comp.len() as u64).min(share / 4);
        let search = build_search(project, comp, mode, &fixed, comp_deadline, ctrl);
        let eval = |pl: &[PlacedLesson]| comp_penalty(project, comp, &fixed, pl);
        let mut o = solve(search, comp_deadline, improve, ctrl, &eval);
        if blocked && o.status != ClassStatus::Cancelled {
            // Impossibilité démontrée par les contrôles préalables de la classe.
            o.status = ClassStatus::Infeasible;
        }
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
        let search = build_search(project, &comp, mode, &fixed, deadline, ctrl);
        let eval = |pl: &[PlacedLesson]| comp_penalty(project, &comp, &fixed, pl);
        let o = solve(search, deadline, Duration::from_millis(150 * comp.len() as u64), ctrl, &eval);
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
    let nodes: u64 = results.iter().map(|r| r.1.nodes).sum();
    if ctrl.is_cancelled() {
        return fin(
            Outcome::Cancelled,
            "Génération annulée",
            "La génération a été annulée. Le planning existant est inchangé.".into(),
            vec![],
            None,
            None,
            nodes,
        );
    }

    // Proposition : cours conservés + cours générés.
    let mut candidate = project.clone();
    candidate.lessons = fixed.iter().map(|l| (*l).clone()).collect();
    let mut class_results = vec![];
    for (comp, o, ms) in &results {
        for &(class_id, subject_id, day, start, duration, weeks) in &o.lessons {
            let id = candidate.alloc_id();
            candidate.lessons.push(Lesson { id, class_id, subject_id, day, start, duration, weeks, locked: false });
        }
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
                ClassStatus::Infeasible => {
                    let reasons: Vec<String> = comp
                        .iter()
                        .flat_map(|c| pre.per_class.get(c).into_iter().flatten())
                        .filter(|i| i.severity == Severity::Error)
                        .map(|i| i.message.clone())
                        .collect();
                    if reasons.is_empty() {
                        format!(
                            "Impossibilité démontrée{together} : la recherche exhaustive n'a trouvé aucun emploi du temps complet respectant les contraintes obligatoires. {} non placées pour cette classe dans la meilleure proposition.",
                            fmt_duration(unplaced_total)
                        )
                    } else {
                        format!("Impossibilité démontrée : {}", reasons.join(" "))
                    }
                }
                ClassStatus::TimeLimit => format!(
                    "Limite de temps atteinte sans solution complète{together} ({} non placées). Ce n'est pas une preuve d'impossibilité : augmentez la limite de temps ou assouplissez les contraintes.",
                    fmt_duration(unplaced_total)
                ),
                ClassStatus::Cancelled => "Annulée.".to_string(),
                ClassStatus::NotSearched => "Classe non traitée.".to_string(),
            };
            class_results.push(ClassResult {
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
    for &cid in &scope {
        if !class_results.iter().any(|c| c.class_id == cid) {
            let class = project.class(cid).expect("classe");
            class_results.push(ClassResult {
                class_id: cid,
                class_name: class.name.clone(),
                status: ClassStatus::NotSearched,
                unplaced: vec![],
                unplaced_total: 0,
                nodes: 0,
                elapsed_ms: 0,
                explanation: "Classe non traitée.".into(),
                component_size: 0,
            });
        }
    }
    class_results.sort_by_key(|c| project.classes.iter().position(|x| x.id == c.class_id));
    candidate.lessons.sort_by_key(|l| (l.class_id, l.day, l.start, l.id));

    // Vérification par le validateur indépendant : aucune nouvelle violation obligatoire.
    let mut base_fixed = project.clone();
    base_fixed.lessons = fixed.iter().map(|l| (*l).clone()).collect();
    let before: std::collections::HashSet<String> = validate(&base_fixed).errors().map(|i| i.key()).collect();
    let report = validate(&candidate);
    let mut problems: Vec<Issue> = report
        .errors()
        .filter(|i| !before.contains(&i.key()))
        .filter(|i| mode == GenerationMode::WithTeachers || !is_teacher_code(&i.code))
        .cloned()
        .collect();
    problems.extend(check_locked_preserved(project, &candidate));
    for cr in &class_results {
        if cr.status == ClassStatus::Complete && report.class(cr.class_id).map(|c| c.status) == Some(PlanningStatus::Incomplete) {
            problems.push(Issue::error(
                codes::ERREUR_INTERNE,
                format!("{} : la solution annoncée complète ne l'est pas selon le validateur.", cr.class_name),
            ));
        }
    }
    if !problems.is_empty() {
        return fin(
            Outcome::InternalError,
            "Erreur interne : proposition rejetée",
            format!(
                "Le validateur indépendant a rejeté la proposition ({} problème(s)). Elle n'est pas proposée. Premier problème : {}",
                problems.len(),
                problems[0].message
            ),
            class_results,
            None,
            None,
            nodes,
        );
    }

    let any = |st: ClassStatus| class_results.iter().any(|c| c.status == st);
    let unplaced_total: Minutes = class_results.iter().map(|c| c.unplaced_total).sum();
    let placed_new = candidate.lessons.len() > fixed.len();
    let proposal = Proposal { lessons: candidate.lessons.clone(), next_id: candidate.next_id };
    let names = |st: ClassStatus| -> String {
        class_results.iter().filter(|c| c.status == st).map(|c| c.class_name.clone()).collect::<Vec<_>>().join(", ")
    };
    let teacher_conflicts = report.issues.iter().filter(|i| i.severity == Severity::Error && is_teacher_code(&i.code)).count();

    if !any(ClassStatus::Infeasible) && !any(ClassStatus::TimeLimit) && !any(ClassStatus::NotSearched) {
        let (title, message) = match mode {
            GenerationMode::WithTeachers if teachers_complete => (
                "Solution complète valide avec professeurs",
                format!(
                    "Tous les volumes sont placés pour {} classe(s), en respectant les contraintes des classes et des professeurs (vérifié par le validateur indépendant). Acceptez la proposition pour remplacer le planning actuel.",
                    class_results.len()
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
                        class_results.len(),
                        teacher_conflicts
                    )
                } else {
                    format!("Tous les volumes sont placés pour {} classe(s). Les contraintes des professeurs n'ont pas été prises en compte.", class_results.len())
                },
            ),
        };
        let mut r = fin(Outcome::Complete, title, message, class_results, Some(proposal), Some(report), nodes);
        r.first_complete_ms =
            results.iter().filter_map(|x| x.1.found_at).max().map(|t| t.saturating_duration_since(started).as_millis() as u64);
        return r;
    }
    if any(ClassStatus::TimeLimit) {
        return fin(
            Outcome::TimeLimit,
            "Limite de temps atteinte sans solution complète",
            format!(
                "Aucune solution complète trouvée dans le temps imparti pour : {}. Ce n'est pas une preuve d'impossibilité. {}",
                names(ClassStatus::TimeLimit),
                if placed_new {
                    format!("Une proposition partielle est disponible ({} non placées sur le cycle).", fmt_duration(unplaced_total))
                } else {
                    String::new()
                }
            ),
            class_results,
            placed_new.then_some(proposal),
            placed_new.then_some(report),
            nodes,
        );
    }
    if placed_new {
        return fin(
            Outcome::Partial,
            "Proposition partielle",
            format!(
                "Un emploi du temps complet est impossible pour : {} (impossibilité démontrée). La proposition laisse {} non placées sur le cycle.",
                names(ClassStatus::Infeasible),
                fmt_duration(unplaced_total)
            ),
            class_results,
            Some(proposal),
            Some(report),
            nodes,
        );
    }
    fin(
        Outcome::Infeasible,
        "Impossibilité démontrée",
        format!("Aucun emploi du temps complet n'existe pour : {}. Consultez les explications par classe.", names(ClassStatus::Infeasible)),
        class_results,
        None,
        None,
        nodes,
    )
}
