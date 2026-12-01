//! Génération automatique des emplois du temps des classes.
//!
//! # Méthode
//!
//! Recherche arborescente complète avec retour arrière (backtracking), adaptée au
//! périmètre de la V1 où les classes sont indépendantes (pas encore de professeurs
//! ni de salles partagés) : chaque classe est résolue séparément.
//!
//! - **Variables** : les séances restant à placer pour chaque matière. Une séance est
//!   un quadruplet (durée, occurrence toutes/paire/impaire, jour, début). Le volume
//!   attendu sur le cycle est atteint par une combinaison de séances : une séance
//!   « toutes les semaines » compte double.
//! - **Choix de variable** : heuristique MRV (matière ayant le moins de placements
//!   possibles), départage par le volume restant.
//! - **Choix de valeur** : score heuristique reflétant les préférences (séances
//!   hebdomadaires d'abord, répartition sur plusieurs jours, compacité, équilibre des
//!   semaines).
//! - **Élagage** (toujours valide, ne retire aucune solution) : chevauchements par
//!   masques de bits par semaine et par jour, créneaux fermés, durées et heures de fin
//!   autorisées, pause déjeuner (propriété monotone : ajouter un cours ne peut jamais
//!   rétablir une pause devenue impossible), atteignabilité exacte du volume restant
//!   (somme de durées), capacité libre restante.
//! - **Brisure de symétrie** : les séances d'une même matière sont placées dans un ordre
//!   canonique strictement croissant, ce qui évite d'explorer les permutations tout en
//!   gardant la recherche complète.
//! - **Redémarrages** : la recherche est relancée avec une limite de nœuds doublée à
//!   chaque tour et un léger aléa dans l'ordre des valeurs. Chaque tour est une
//!   recherche complète : s'il se termine sans atteindre sa limite et sans solution,
//!   l'impossibilité est **démontrée**. Si la limite de temps est atteinte, le résultat
//!   n'est jamais présenté comme une preuve d'impossibilité.
//!
//! Chaque proposition est ensuite vérifiée par le validateur indépendant
//! ([`crate::validate`]) avant d'être présentée.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::precheck::precheck;
use crate::time::{fmt_duration, Minutes};
use crate::validate::{check_locked_preserved, validate, PlanningStatus, Report};

/// Paramètres d'une génération.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenerationRequest {
    /// Classes à générer (`None` = toutes). Les autres classes sont conservées telles quelles.
    #[serde(default)]
    pub class_ids: Option<Vec<u32>>,
    /// Limite de temps en millisecondes.
    pub time_limit_ms: u64,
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
}

// ------------------------------------------------------------------ recherche

#[derive(Clone, Copy, Debug)]
struct Cand {
    dur: Minutes,
    day_idx: usize,
    start: Minutes,
    mask: u128,
}

struct SubjectReq {
    subject_id: u32,
    remaining: Minutes,
    cands: Vec<Cand>,
    /// reach[k] : un volume restant de k pas est atteignable avec les durées autorisées.
    reach: Vec<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pat {
    Both = 0,
    Even = 1,
    Odd = 2,
}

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
    subj: usize,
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

struct LunchMasks {
    needed: bool,
    morning: u128,
    afternoon: u128,
    window: u128,
    min_slots: u32,
}

struct Search<'a> {
    step: Minutes,
    day_open: Vec<u128>,
    day_start_slot: Vec<u32>,
    occ: [Vec<u128>; 2],
    load: [Vec<Minutes>; 2],
    week_load: [Minutes; 2],
    /// Nombre de séances par matière, semaine et jour.
    subj_day: Vec<[Vec<u8>; 2]>,
    subjects: Vec<SubjectReq>,
    last_key: Vec<Option<usize>>,
    placed: Vec<Move>,
    placed_minutes: Minutes,
    best: Vec<Move>,
    best_minutes: Minutes,
    lunch: LunchMasks,
    nodes: u64,
    node_limit: u64,
    deadline: Instant,
    ctrl: &'a GenerationControl,
    rng: u64,
    noise: bool,
    /// Mode « proposition partielle » : maximise le volume placé au lieu d'exiger
    /// une solution complète (utilisé seulement après une preuve d'impossibilité).
    partial: bool,
}

fn bits(from_slot: u32, to_slot: u32) -> u128 {
    // bits [from, to)
    if to_slot <= from_slot {
        return 0;
    }
    let width = to_slot - from_slot;
    let m = if width >= 128 { u128::MAX } else { (1u128 << width) - 1 };
    m << from_slot
}

impl<'a> Search<'a> {
    fn lunch_ok(&self, m: u128) -> bool {
        let l = &self.lunch;
        if !l.needed {
            return true;
        }
        if m & l.morning == 0 || m & l.afternoon == 0 {
            return true;
        }
        let mut free = !m & l.window;
        for _ in 1..l.min_slots {
            free &= free >> 1;
        }
        free != 0
    }

    fn total_remaining(&self) -> Minutes {
        self.subjects.iter().map(|s| s.remaining).sum()
    }

    fn free_capacity(&self) -> Minutes {
        let mut n = 0;
        for w in 0..2 {
            for (d, open) in self.day_open.iter().enumerate() {
                n += (open & !self.occ[w][d]).count_ones() * self.step;
            }
        }
        n
    }

    fn key(&self, s: usize, cand: usize, pat: Pat) -> usize {
        pat as usize * self.subjects[s].cands.len() + cand
    }

    fn feasible(&self, s: usize, ci: usize, pat: Pat) -> bool {
        let subj = &self.subjects[s];
        let c = &subj.cands[ci];
        let contrib = c.dur * pat.mult();
        if contrib > subj.remaining {
            return false;
        }
        if !self.partial && !subj.reach[((subj.remaining - contrib) / self.step) as usize] {
            return false;
        }
        if let Some(last) = self.last_key[s] {
            if self.key(s, ci, pat) <= last {
                return false;
            }
        }
        for &w in pat.weeks() {
            let m = self.occ[w][c.day_idx];
            if m & c.mask != 0 {
                return false;
            }
            if !self.lunch_ok(m | c.mask) {
                return false;
            }
        }
        true
    }

    fn moves_count(&self, s: usize, cap: usize) -> usize {
        let mut n = 0;
        for ci in 0..self.subjects[s].cands.len() {
            for pat in [Pat::Both, Pat::Even, Pat::Odd] {
                if self.feasible(s, ci, pat) {
                    n += 1;
                    if n >= cap {
                        return n;
                    }
                }
            }
        }
        n
    }

    fn next_rand(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn score(&mut self, mv: &Move) -> i64 {
        let subj = &self.subjects[mv.subj];
        let c = subj.cands[mv.cand];
        let step = self.step as i64;
        let mut score: i64 = 0;
        // Séances hebdomadaires d'abord : une séance d'une seule semaine n'est
        // naturelle que pour le reliquat (ex. 1h30 = 1h chaque semaine + 1h une semaine sur deux).
        if mv.pat != Pat::Both {
            let w = mv.pat.weeks()[0];
            let other = 1 - w;
            score += if subj.remaining >= 2 * c.dur { 40 } else { 4 };
            // Équilibre des semaines : préférer la semaine la moins chargée.
            let after = self.week_load[w] as i64 + c.dur as i64 - self.week_load[other] as i64;
            score += after.max(0) / step * 3;
        }
        let first_slot = c.start / self.step;
        let last_slot = first_slot + c.dur / self.step; // exclusif
        let weeks = mv.pat.weeks();
        let mut per_week: i64 = 0;
        for &w in weeks {
            let m = self.occ[w][c.day_idx];
            // Répartition de la matière sur plusieurs jours.
            per_week += self.subj_day[mv.subj][w][c.day_idx] as i64 * 30;
            // Compacité : coller aux cours existants, éviter les trous.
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
            // Charge du jour : répartir les heures sur la semaine.
            per_week += self.load[w][c.day_idx] as i64 / 45;
        }
        score += per_week / weeks.len() as i64;
        // Journées commençant tôt plutôt qu'étalées.
        score += (first_slot.saturating_sub(self.day_start_slot[c.day_idx])) as i64 / 2;
        // Séances longues d'abord pour les gros volumes.
        if subj.remaining >= 4 * c.dur {
            score -= c.dur as i64 / step;
        }
        if self.noise {
            score += (self.next_rand() % 5) as i64;
        }
        score
    }

    fn apply(&mut self, mv: Move) {
        let c = self.subjects[mv.subj].cands[mv.cand];
        for &w in mv.pat.weeks() {
            self.occ[w][c.day_idx] |= c.mask;
            self.load[w][c.day_idx] += c.dur;
            self.week_load[w] += c.dur;
            self.subj_day[mv.subj][w][c.day_idx] += 1;
        }
        let contrib = c.dur * mv.pat.mult();
        self.subjects[mv.subj].remaining -= contrib;
        self.placed_minutes += contrib;
        self.placed.push(mv);
    }

    fn undo(&mut self, mv: Move) {
        let c = self.subjects[mv.subj].cands[mv.cand];
        for &w in mv.pat.weeks() {
            self.occ[w][c.day_idx] &= !c.mask;
            self.load[w][c.day_idx] -= c.dur;
            self.week_load[w] -= c.dur;
            self.subj_day[mv.subj][w][c.day_idx] -= 1;
        }
        let contrib = c.dur * mv.pat.mult();
        self.subjects[mv.subj].remaining += contrib;
        self.placed_minutes -= contrib;
        self.placed.pop();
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
        let total = self.total_remaining();
        if total == 0 {
            return Status::Found;
        }
        if !self.partial && total > self.free_capacity() {
            return Status::Exhausted;
        }
        // MRV
        let mut chosen: Option<(usize, usize)> = None;
        for s in 0..self.subjects.len() {
            if self.subjects[s].remaining == 0 {
                continue;
            }
            let cap = chosen.map(|(_, n)| n + 1).unwrap_or(usize::MAX);
            let n = self.moves_count(s, cap);
            if n == 0 {
                if self.partial {
                    continue; // matière bloquée : on place les autres
                }
                return Status::Exhausted;
            }
            let better = match chosen {
                None => true,
                Some((cs, cn)) => n < cn || (n == cn && self.subjects[s].remaining > self.subjects[cs].remaining),
            };
            if better {
                chosen = Some((s, n));
            }
        }
        let Some((s, _)) = chosen else {
            return Status::Exhausted; // mode partiel : plus aucun placement possible
        };
        let mut moves: Vec<(i64, Move)> = vec![];
        for ci in 0..self.subjects[s].cands.len() {
            for pat in [Pat::Both, Pat::Even, Pat::Odd] {
                if self.feasible(s, ci, pat) {
                    let mv = Move { subj: s, cand: ci, pat };
                    let sc = self.score(&mv);
                    moves.push((sc, mv));
                }
            }
        }
        moves.sort_by_key(|(sc, mv)| (*sc, mv.pat as u8, mv.cand));
        for (_, mv) in moves {
            let prev_key = self.last_key[s];
            self.last_key[s] = Some(self.key(s, mv.cand, mv.pat));
            self.apply(mv);
            let r = self.dfs();
            self.undo(mv);
            self.last_key[s] = prev_key;
            match r {
                Status::Exhausted => {}
                // On conserve l'état trouvé : la solution est reconstruite depuis `best`.
                other => return other,
            }
        }
        Status::Exhausted
    }
}

/// Préparation de la recherche pour une classe.
struct ClassProblem {
    class_id: u32,
    day_ids: Vec<u8>,
    step: Minutes,
    search_subjects: Vec<SubjectReq>,
    day_open: Vec<u128>,
    day_start_slot: Vec<u32>,
    occ: [Vec<u128>; 2],
    lunch: LunchMasks,
}

fn build_problem(project: &Project, class: &Class) -> ClassProblem {
    let s = &project.settings;
    let step = s.grid_step;
    let days: Vec<&DayConfig> = s.enabled_days().collect();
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
    let mut occ = [vec![0u128; days.len()], vec![0u128; days.len()]];
    let locked: Vec<&Lesson> = project.lessons.iter().filter(|l| l.class_id == class.id && l.locked).collect();
    for l in &locked {
        if let Some(di) = day_ids.iter().position(|&d| d == l.day) {
            let m = bits(slot(l.start), slot(l.end()));
            for w in Week::ALL {
                if l.weeks.includes(w) {
                    occ[w.index()][di] |= m;
                }
            }
        }
    }
    let lunch_s = &s.lunch;
    let mid = lunch_s.midday();
    let mut morning = 0u128;
    let mut afternoon = 0u128;
    for k in 0..(24 * 60 / step) {
        if k * step < mid {
            morning |= 1u128 << k;
        }
        if (k + 1) * step > mid {
            afternoon |= 1u128 << k;
        }
    }
    let lunch = LunchMasks {
        needed: true,
        morning,
        afternoon,
        window: bits(slot(lunch_s.window_start), slot(lunch_s.window_end)),
        min_slots: (lunch_s.min_duration / step).max(1),
    };

    let mut search_subjects = vec![];
    for subject in &project.subjects {
        let expected = project.cycle_expected(class, subject);
        let locked_min: Minutes = locked.iter().filter(|l| l.subject_id == subject.id).map(|l| l.duration * l.weeks.multiplicity()).sum();
        let remaining = expected.saturating_sub(locked_min);
        if remaining == 0 {
            continue;
        }
        let mut cands = vec![];
        let mut rules: Vec<&DurationRule> = subject.enabled_rules().collect();
        rules.sort_by_key(|r| std::cmp::Reverse(r.minutes));
        for r in &rules {
            for (di, d) in days.iter().enumerate() {
                let mut t = d.start;
                while t + r.minutes <= d.end {
                    let mask = bits(slot(t), slot(t + r.minutes));
                    if day_open[di] & mask == mask && r.allows_end(t + r.minutes) {
                        cands.push(Cand { dur: r.minutes, day_idx: di, start: t, mask });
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
        search_subjects.push(SubjectReq { subject_id: subject.id, remaining, cands, reach });
    }
    ClassProblem { class_id: class.id, day_ids, step, search_subjects, day_open, day_start_slot, occ, lunch }
}

/// Pénalité de préférences d'une classe avec un ensemble de cours (validateur central).
fn class_penalty(project: &Project, class: &Class, placed: &[PlacedLesson]) -> u32 {
    let mut p = Project {
        id: String::new(),
        name: String::new(),
        school_year: String::new(),
        settings: project.settings.clone(),
        subjects: project.subjects.clone(),
        classes: vec![class.clone()],
        lessons: project.lessons.iter().filter(|l| l.class_id == class.id && l.locked).cloned().collect(),
        next_id: 0,
    };
    p.normalize_next_id();
    for &(subject_id, day, start, duration, weeks) in placed {
        let id = p.alloc_id();
        p.lessons.push(Lesson { id, class_id: class.id, subject_id, day, start, duration, weeks, locked: false });
    }
    validate(&p).preference_penalty
}

struct ClassOutcome {
    status: ClassStatus,
    lessons: Vec<PlacedLesson>, // (matière, jour, début, durée, occurrence)
    unplaced: Vec<Unplaced>,
    nodes: u64,
}

type PlacedLesson = (u32, u8, Minutes, Minutes, WeekPattern);

/// Évalue la pénalité de préférences d'un emploi du temps de classe (plus bas = meilleur).
type Evaluator<'e> = &'e dyn Fn(&[PlacedLesson]) -> u32;

fn solve_class(problem: ClassProblem, deadline: Instant, ctrl: &GenerationControl, eval: Evaluator) -> ClassOutcome {
    let n = problem.search_subjects.len();
    let ndays = problem.day_open.len();
    let mut search = Search {
        step: problem.step,
        day_open: problem.day_open,
        day_start_slot: problem.day_start_slot,
        occ: problem.occ,
        load: [vec![0; ndays], vec![0; ndays]],
        week_load: [0, 0],
        subj_day: (0..n).map(|_| [vec![0u8; ndays], vec![0u8; ndays]]).collect(),
        subjects: problem.search_subjects,
        last_key: vec![None; n],
        placed: vec![],
        placed_minutes: 0,
        best: vec![],
        best_minutes: 0,
        lunch: problem.lunch,
        nodes: 0,
        node_limit: 0,
        deadline,
        ctrl,
        rng: 0x9E37_79B9_7F4A_7C15 ^ problem.class_id as u64,
        noise: false,
        partial: false,
    };
    // Charge initiale due aux cours verrouillés.
    for w in 0..2 {
        for d in 0..ndays {
            let m = search.occ[w][d];
            let mins = m.count_ones() * search.step;
            search.load[w][d] = mins;
            search.week_load[w] += mins;
        }
    }
    let mut total_nodes = 0u64;
    let mut limit = 3_000u64;
    let mut round = 0u64;
    let status = loop {
        if ctrl.is_cancelled() {
            break ClassStatus::Cancelled;
        }
        if Instant::now() >= deadline {
            break ClassStatus::TimeLimit;
        }
        search.nodes = 0;
        search.node_limit = limit;
        search.noise = round > 0;
        search.rng ^= round.wrapping_mul(0xD1B5_4A32_D192_ED03);
        let r = search.dfs();
        total_nodes += search.nodes;
        match r {
            Status::Found => break ClassStatus::Complete,
            // Recherche complète terminée sans solution : impossibilité démontrée.
            Status::Exhausted => break ClassStatus::Infeasible,
            Status::Deadline => break ClassStatus::TimeLimit,
            Status::Cancelled => break ClassStatus::Cancelled,
            Status::NodeLimit => {
                round += 1;
                limit = limit.saturating_mul(2).min(50_000_000);
            }
        }
    };
    // Après une preuve d'impossibilité, recherche bornée d'une proposition partielle maximale.
    if status == ClassStatus::Infeasible && !ctrl.is_cancelled() {
        search.partial = true;
        search.noise = false;
        search.nodes = 0;
        search.node_limit = 20_000;
        for l in search.last_key.iter_mut() {
            *l = None;
        }
        let _ = search.dfs();
        total_nodes += search.nodes;
    }
    let day_ids = problem.day_ids.clone();
    let to_lessons = |search: &Search, moves: &[Move]| -> Vec<PlacedLesson> {
        moves
            .iter()
            .map(|mv| {
                let subj = &search.subjects[mv.subj];
                let c = subj.cands[mv.cand];
                (subj.subject_id, day_ids[c.day_idx], c.start, c.dur, mv.pat.to_pattern())
            })
            .collect()
    };
    // `best` contient la meilleure affectation rencontrée (complète en cas de succès,
    // car elle est enregistrée à l'entrée du nœud final avant le retour arrière).
    let mut lessons = to_lessons(&search, &search.best);

    // Amélioration des préférences : quelques solutions complètes supplémentaires avec un
    // ordre de valeurs perturbé ; on garde la meilleure selon le validateur.
    if status == ClassStatus::Complete {
        let first_nodes = search.nodes.max(200);
        let improve_deadline = deadline.min(Instant::now() + Duration::from_millis(150));
        let mut best_pen = eval(&lessons);
        for i in 0..24u64 {
            if best_pen == 0 || ctrl.is_cancelled() || Instant::now() >= improve_deadline {
                break;
            }
            search.best.clear();
            search.best_minutes = 0;
            search.nodes = 0;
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
    // Heures non placées (à partir de la meilleure affectation).
    let mut unplaced = vec![];
    for subj in &search.subjects {
        let placed: Minutes = lessons.iter().filter(|l| l.0 == subj.subject_id).map(|l| l.3 * l.4.multiplicity()).sum();
        // `remaining` est revenu à sa valeur initiale après les retours arrière.
        let missing = subj.remaining.saturating_sub(placed);
        if missing > 0 {
            unplaced.push(Unplaced { subject_id: subj.subject_id, minutes: missing });
        }
    }
    ClassOutcome { status, lessons, unplaced, nodes: total_nodes }
}

fn finish(
    outcome: Outcome,
    title: &str,
    message: String,
    classes: Vec<ClassResult>,
    precheck: Vec<Issue>,
    proposal: Option<Proposal>,
    report: Option<Report>,
    started: Instant,
    nodes: u64,
) -> GenerationResult {
    GenerationResult {
        outcome,
        title: title.to_string(),
        message,
        classes,
        precheck,
        proposal,
        report,
        elapsed_ms: started.elapsed().as_millis() as u64,
        nodes,
    }
}

/// Lance une génération (bloquante : à exécuter dans un fil dédié).
/// Le projet fourni n'est jamais modifié : le résultat est une proposition.
pub fn generate(project: &Project, req: &GenerationRequest, ctrl: &GenerationControl) -> GenerationResult {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(req.time_limit_ms.max(1));
    let scope: Vec<u32> = match &req.class_ids {
        Some(ids) => project.classes.iter().filter(|c| ids.contains(&c.id)).map(|c| c.id).collect(),
        None => project.classes.iter().map(|c| c.id).collect(),
    };
    ctrl.progress.classes_total.store(scope.len() as u32, Ordering::Relaxed);
    let pre = precheck(project, &scope);
    let pre_issues = pre.all_issues();
    if scope.is_empty() {
        return finish(
            Outcome::Infeasible,
            "Aucune classe à générer",
            "Créez au moins une classe avant de lancer la génération.".into(),
            vec![],
            pre_issues,
            None,
            None,
            started,
            0,
        );
    }
    if pre.global_blocking() {
        let first = pre.global.iter().find(|i| i.severity == Severity::Error).map(|i| i.message.clone()).unwrap_or_default();
        return finish(
            Outcome::Infeasible,
            "Paramètres incohérents : génération impossible",
            format!("Les contrôles préalables ont détecté un problème de paramétrage. {first}"),
            vec![],
            pre_issues,
            None,
            None,
            started,
            0,
        );
    }

    // Classes dont les cours verrouillés sont incohérents : non régénérées (leurs cours
    // restent inchangés), impossibilité démontrée par les contrôles préalables.
    let frozen: Vec<u32> = scope
        .iter()
        .copied()
        .filter(|id| {
            pre.per_class.get(id).is_some_and(|v| {
                v.iter().any(|i| i.severity == Severity::Error && (i.code == codes::VERROU_INVALIDE || i.code == codes::VERROU_DEPASSE))
            })
        })
        .collect();
    let searched: Vec<u32> = scope.iter().copied().filter(|id| !frozen.contains(id)).collect();

    // Les classes les plus contraintes d'abord.
    let mut order: Vec<&Class> = project.classes.iter().filter(|c| searched.contains(&c.id)).collect();
    order.sort_by_key(|c| std::cmp::Reverse(project.subjects.iter().map(|s| project.cycle_expected(c, s)).sum::<Minutes>()));

    let mut results: Vec<(u32, ClassOutcome, u64)> = vec![];
    let mut pending_retry: Vec<usize> = vec![];
    let total_nodes = |rs: &Vec<(u32, ClassOutcome, u64)>| rs.iter().map(|r| r.1.nodes).sum::<u64>();
    for (i, class) in order.iter().enumerate() {
        if ctrl.is_cancelled() {
            break;
        }
        let t0 = Instant::now();
        let remaining_classes = (order.len() - i) as u32;
        let now = Instant::now();
        let left = deadline.saturating_duration_since(now);
        let class_deadline = now + left / remaining_classes.max(1);
        let problem = build_problem(project, class);
        let outcome = if pre.class_blocking(class.id) {
            // Impossibilité démontrée par les contrôles préalables ; on cherche tout de même
            // une proposition partielle avec un budget réduit.
            let mut o = solve_class(problem, now + left / (4 * remaining_classes.max(1)), ctrl, &|pl| class_penalty(project, class, pl));
            if o.status != ClassStatus::Cancelled {
                o.status = ClassStatus::Infeasible;
            }
            o
        } else {
            solve_class(problem, class_deadline, ctrl, &|pl| class_penalty(project, class, pl))
        };
        if outcome.status == ClassStatus::TimeLimit {
            pending_retry.push(results.len());
        }
        results.push((class.id, outcome, t0.elapsed().as_millis() as u64));
        ctrl.progress.classes_done.fetch_add(1, Ordering::Relaxed);
    }
    // Second passage avec le temps restant pour les classes ayant atteint leur part de temps.
    for idx in pending_retry {
        if ctrl.is_cancelled() || Instant::now() >= deadline {
            break;
        }
        let class_id = results[idx].0;
        let class = project.class(class_id).expect("classe du périmètre");
        let t0 = Instant::now();
        let o = solve_class(build_problem(project, class), deadline, ctrl, &|pl| class_penalty(project, class, pl));
        let better = o.status == ClassStatus::Complete
            || o.unplaced.iter().map(|u| u.minutes).sum::<Minutes>() < results[idx].1.unplaced.iter().map(|u| u.minutes).sum::<Minutes>();
        let nodes = results[idx].1.nodes + o.nodes;
        let elapsed = results[idx].2 + t0.elapsed().as_millis() as u64;
        if better {
            results[idx] = (class_id, ClassOutcome { nodes, ..o }, elapsed);
        } else if o.status == ClassStatus::Infeasible {
            results[idx].1.status = ClassStatus::Infeasible;
            results[idx].1.nodes = nodes;
            results[idx].2 = elapsed;
        }
    }
    let nodes = total_nodes(&results);

    if ctrl.is_cancelled() {
        return finish(
            Outcome::Cancelled,
            "Génération annulée",
            "La génération a été annulée. Le planning existant est inchangé.".into(),
            vec![],
            pre_issues,
            None,
            None,
            started,
            nodes,
        );
    }

    // Construction de la proposition : classes hors périmètre inchangées, cours verrouillés conservés.
    let mut candidate = project.clone();
    candidate.lessons.retain(|l| !searched.contains(&l.class_id) || l.locked);
    let kept = candidate.lessons.len();
    let mut class_results = vec![];
    for class in &project.classes {
        if frozen.contains(&class.id) {
            let reasons: Vec<String> =
                pre.per_class[&class.id].iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.clone()).collect();
            class_results.push(ClassResult {
                class_id: class.id,
                class_name: class.name.clone(),
                status: ClassStatus::Infeasible,
                unplaced: vec![],
                unplaced_total: 0,
                nodes: 0,
                elapsed_ms: 0,
                explanation: format!("Impossibilité démontrée, classe non régénérée : {}", reasons.join(" ")),
            });
            continue;
        }
        let Some((_, o, ms)) = results.iter().find(|r| r.0 == class.id) else {
            if scope.contains(&class.id) {
                class_results.push(ClassResult {
                    class_id: class.id,
                    class_name: class.name.clone(),
                    status: ClassStatus::NotSearched,
                    unplaced: vec![],
                    unplaced_total: 0,
                    nodes: 0,
                    elapsed_ms: 0,
                    explanation: "Classe non traitée.".into(),
                });
            }
            continue;
        };
        for &(subject_id, day, start, duration, weeks) in &o.lessons {
            let id = candidate.alloc_id();
            candidate.lessons.push(Lesson { id, class_id: class.id, subject_id, day, start, duration, weeks, locked: false });
        }
        let unplaced_total = o.unplaced.iter().map(|u| u.minutes).sum();
        let explanation = match o.status {
            ClassStatus::Complete => "Emploi du temps complet.".to_string(),
            ClassStatus::Infeasible => {
                let reasons: Vec<String> = pre
                    .per_class
                    .get(&class.id)
                    .map(|v| v.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.clone()).collect())
                    .unwrap_or_default();
                if reasons.is_empty() {
                    format!(
                        "Impossibilité démontrée : la recherche exhaustive n'a trouvé aucun emploi du temps complet respectant les contraintes obligatoires. {} non placées dans la meilleure proposition.",
                        fmt_duration(unplaced_total)
                    )
                } else {
                    format!("Impossibilité démontrée : {}", reasons.join(" "))
                }
            }
            ClassStatus::TimeLimit => format!(
                "Limite de temps atteinte sans solution complète ({} non placées). Ce n'est pas une preuve d'impossibilité : augmentez la limite de temps ou assouplissez les paramètres.",
                fmt_duration(unplaced_total)
            ),
            ClassStatus::Cancelled => "Annulée.".to_string(),
            ClassStatus::NotSearched => "Classe non traitée.".to_string(),
        };
        class_results.push(ClassResult {
            class_id: class.id,
            class_name: class.name.clone(),
            status: o.status,
            unplaced: o.unplaced.clone(),
            unplaced_total,
            nodes: o.nodes,
            elapsed_ms: *ms,
            explanation,
        });
    }
    candidate.lessons.sort_by_key(|l| (l.class_id, l.day, l.start, l.id));

    // Vérification par le validateur indépendant.
    let report = validate(&candidate);
    let mut problems: Vec<Issue> = report.errors().cloned().collect();
    problems.extend(check_locked_preserved(project, &candidate));
    for cr in &class_results {
        if cr.status == ClassStatus::Complete && report.class(cr.class_id).map(|c| c.status) != Some(PlanningStatus::Complete) {
            problems.push(Issue::error(
                codes::ERREUR_INTERNE,
                format!("{} : la solution annoncée complète ne l'est pas selon le validateur.", cr.class_name),
            ));
        }
    }
    // Les erreurs déjà présentes hors périmètre (classes non régénérées) ne sont pas imputables au générateur.
    problems.retain(|i| i.class_ids.is_empty() || i.class_ids.iter().any(|c| searched.contains(c)));
    if !problems.is_empty() {
        return finish(
            Outcome::InternalError,
            "Erreur interne : proposition rejetée",
            format!(
                "Le validateur indépendant a rejeté la proposition ({} problème(s)). Elle n'est pas proposée. Premier problème : {}",
                problems.len(),
                problems[0].message
            ),
            class_results,
            problems,
            None,
            None,
            started,
            nodes,
        );
    }

    let any = |st: ClassStatus| class_results.iter().any(|c| c.status == st);
    let unplaced_total: Minutes = class_results.iter().map(|c| c.unplaced_total).sum();
    let placed_new = candidate.lessons.len() > kept;
    let proposal = Proposal { lessons: candidate.lessons.clone(), next_id: candidate.next_id };
    let names = |st: ClassStatus| -> String {
        class_results.iter().filter(|c| c.status == st).map(|c| c.class_name.clone()).collect::<Vec<_>>().join(", ")
    };

    if !any(ClassStatus::Infeasible) && !any(ClassStatus::TimeLimit) && !any(ClassStatus::NotSearched) {
        return finish(
            Outcome::Complete,
            "Solution complète valide",
            format!(
                "Tous les volumes sont placés pour {} classe(s) et le validateur indépendant confirme le respect des contraintes obligatoires. Acceptez la proposition pour remplacer le planning actuel.",
                class_results.len()
            ),
            class_results,
            pre_issues,
            Some(proposal),
            Some(report),
            started,
            nodes,
        );
    }
    if any(ClassStatus::TimeLimit) {
        return finish(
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
            pre_issues,
            if placed_new { Some(proposal) } else { None },
            if placed_new { Some(report) } else { None },
            started,
            nodes,
        );
    }
    if placed_new {
        return finish(
            Outcome::Partial,
            "Proposition partielle",
            format!(
                "Un emploi du temps complet est impossible pour : {} (impossibilité démontrée). La proposition laisse {} non placées sur le cycle.",
                names(ClassStatus::Infeasible),
                fmt_duration(unplaced_total)
            ),
            class_results,
            pre_issues,
            Some(proposal),
            Some(report),
            started,
            nodes,
        );
    }
    finish(
        Outcome::Infeasible,
        "Impossibilité démontrée",
        format!("Aucun emploi du temps complet n'existe pour : {}. Consultez les explications par classe.", names(ClassStatus::Infeasible)),
        class_results,
        pre_issues,
        None,
        None,
        started,
        nodes,
    )
}
