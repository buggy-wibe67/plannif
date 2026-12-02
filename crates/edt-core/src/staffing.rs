//! Répartition des services (parcours simplifié) : besoins par matière, création
//! automatique des professeurs et de leurs salles personnelles, répartition des
//! enseignements vers une plage de service (18h à 21h par défaut, paramètres de
//! planification de ce produit), recalcul en préservant les affectations fixées, et
//! changement du nombre de classes.
//!
//! # Hypothèses de calcul
//!
//! - Un enseignement (classe ou groupe, matière) est un **bloc** confié à un seul
//!   professeur ; son poids est son volume hebdomadaire moyen sur le cycle paire/impaire.
//! - Un professeur créé par ce parcours enseigne une seule matière ; la répartition se
//!   fait matière par matière, sans jamais réunir des matières différentes.
//! - Pour une matière de besoin total T, les nombres de professeurs k tels que
//!   k × 18h ≤ T ≤ k × 21h sont essayés du plus grand au plus petit (services les plus
//!   proches de 18h d'abord, sans créer de professeur inutile) ; pour chacun, une
//!   recherche exacte (avec budget) cherche une répartition **réelle** des blocs où
//!   chaque service est dans la plage et où les souhaits par niveau sont respectés.
//! - À défaut, une répartition utilisable est proposée sans jamais dépasser le maximum :
//!   les services incomplets sont signalés et expliqués. Aucune heure n'est inventée,
//!   aucun volume modifié, aucun enseignement supprimé.
//! - Les affectations fixées (et celles des cours verrouillés) ne sont jamais modifiées ;
//!   elles comptent dans le service de leur professeur.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::defaults::{class_name, new_project, NewProjectInput};
use crate::issues::codes;
use crate::model::*;
use crate::ops::{OpResult, Refusal};
use crate::time::{fmt_duration, Minutes};

/// Budget de nœuds de la recherche exacte, par nombre de professeurs essayé.
const NODE_BUDGET: u64 = 200_000;

// ---------------------------------------------------------------- données

/// Un enseignement à répartir.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub audience: Audience,
    pub subject_id: u32,
    pub weekly: Minutes,
    pub level: Level,
}

/// Professeur d'une proposition : existant ou à créer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum TeacherRef {
    Existing(u32),
    /// Indice dans `StaffingPlan::new_teachers`.
    New(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTeacher {
    pub subject_id: u32,
    pub name: String,
    pub short_name: String,
    pub room_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedAssignment {
    pub audience: Audience,
    pub subject_id: u32,
    pub weekly: Minutes,
    pub from: Option<u32>,
    pub to: TeacherRef,
}

/// Bilan d'une matière dans une proposition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectPlan {
    pub subject_id: u32,
    pub subject_name: String,
    /// Besoin total de la matière (somme des enseignements, par semaine en moyenne).
    pub need_weekly: Minutes,
    pub teachers: usize,
    /// Services proposés (par semaine), dans l'ordre des professeurs.
    pub loads: Vec<Minutes>,
    /// Tous les services sont dans la plage visée.
    pub in_range: bool,
    /// Pourquoi la plage n'est pas atteinte (si elle ne l'est pas).
    pub explanation: Option<String>,
}

/// Proposition de répartition (aperçu avant acceptation).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffingPlan {
    pub new_teachers: Vec<NewTeacher>,
    /// Affectations qui changent (ou sont créées).
    pub changes: Vec<PlannedAssignment>,
    pub subjects: Vec<SubjectPlan>,
    /// Cours déjà placés dont le professeur changerait.
    pub lessons_affected: usize,
    /// Enseignements laissés sans professeur (aucune solution sans dépasser le maximum).
    pub unassigned: Vec<Block>,
}

/// Options d'un calcul de répartition.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanOptions {
    /// Matières à répartir (`None` = toutes).
    #[serde(default)]
    pub subjects: Option<Vec<u32>>,
    /// Conserver toutes les affectations existantes (seuls les enseignements sans
    /// professeur sont répartis) ; sinon seules les affectations fixées sont conservées.
    #[serde(default)]
    pub keep_existing: bool,
    /// Créer des professeurs (et leurs salles) si nécessaire.
    #[serde(default = "yes")]
    pub allow_new_teachers: bool,
}

fn yes() -> bool {
    true
}

// ---------------------------------------------------------------- calcul

/// Enseignements d'une matière (classes entières et groupes), avec leur niveau.
pub fn blocks_of(p: &Project, subject_id: u32) -> Vec<Block> {
    p.teachings()
        .into_iter()
        .filter(|t| t.subject_id == subject_id)
        .filter_map(|t| {
            let level = p.audience_main_class(t.audience).and_then(|c| p.class(c)).map(|c| c.level)?;
            Some(Block { audience: t.audience, subject_id, weekly: p.teaching_weekly(t.audience, subject_id), level })
        })
        .collect()
}

/// Service hebdomadaire affecté d'un professeur (toutes ses affectations, chaque
/// enseignement compté une fois).
pub fn teacher_load(p: &Project, teacher_id: u32) -> Minutes {
    p.teachings()
        .into_iter()
        .filter(|t| p.teaching_teacher(t.audience, t.subject_id) == Some(teacher_id))
        .map(|t| p.teaching_weekly(t.audience, t.subject_id))
        .sum()
}

/// L'affectation de cet enseignement est-elle fixée (à la main, ou par des cours
/// verrouillés) ?
pub fn is_fixed(p: &Project, a: Audience, subject_id: u32) -> bool {
    let manual = match a {
        Audience::Class(c) => p.class(c).is_some_and(|c| c.fixed_assignments.contains(&subject_id)),
        Audience::Group(_) => false,
    };
    manual || p.lessons.iter().any(|l| l.locked && l.audience() == a && l.subject_id == subject_id)
}

#[derive(Clone, Debug)]
struct Bin {
    teacher: TeacherRef,
    load: Minutes,
    wishes: BTreeMap<Level, u32>,
    counts: BTreeMap<Level, u32>,
}

impl Bin {
    fn accepts(&self, b: &Block, max: Minutes) -> bool {
        if self.load + b.weekly > max {
            return false;
        }
        if self.wishes.is_empty() {
            return true;
        }
        match self.wishes.get(&b.level) {
            Some(&w) => self.counts.get(&b.level).copied().unwrap_or(0) < w,
            None => false,
        }
    }
    fn wishes_met(&self) -> bool {
        self.wishes.iter().all(|(l, &w)| self.counts.get(l).copied().unwrap_or(0) == w)
    }
}

/// Solveur exact par « motifs » : les blocs ne prennent que quelques valeurs (volume,
/// niveau) ; on cherche pour chaque professeur un motif (nombre de blocs de chaque sorte)
/// qui place son service dans [min, max] et respecte ses souhaits, jusqu'à couvrir tous
/// les blocs. Professeurs identiques : motifs en ordre non croissant (pas de symétrie) ;
/// états déjà réfutés mémorisés. Budget de nœuds : au-delà, aucune conclusion.
struct PatternSolver<'a> {
    keys: Vec<(Minutes, Level)>,
    bins: &'a [Bin],
    min: Minutes,
    max: Minutes,
    nodes: u64,
    failed: std::collections::HashSet<(usize, Vec<u32>, Vec<u32>)>,
}

impl PatternSolver<'_> {
    fn same(&self, a: usize, b: usize) -> bool {
        self.bins[a].load == self.bins[b].load && self.bins[a].wishes == self.bins[b].wishes && self.bins[a].counts == self.bins[b].counts
    }

    fn patterns(&self, j: usize, rem: &[u32], bound: Option<&Vec<u32>>) -> Vec<Vec<u32>> {
        let bin = &self.bins[j];
        let mut out = vec![];
        let mut cur = vec![0u32; self.keys.len()];
        fn rec(s: &PatternSolver, bin: &Bin, rem: &[u32], i: usize, load: Minutes, cur: &mut Vec<u32>, out: &mut Vec<Vec<u32>>) {
            if load > s.max {
                return;
            }
            if i == s.keys.len() {
                if load < s.min {
                    return;
                }
                if !bin.wishes.is_empty() {
                    for (l, &w) in &bin.wishes {
                        let n: u32 = s.keys.iter().zip(cur.iter()).filter(|(k, _)| k.1 == *l).map(|(_, &c)| c).sum::<u32>()
                            + bin.counts.get(l).copied().unwrap_or(0);
                        if n != w {
                            return;
                        }
                    }
                }
                out.push(cur.clone());
                return;
            }
            let (w, level) = s.keys[i];
            let allowed = bin.wishes.is_empty() || bin.wishes.contains_key(&level);
            let top = if allowed { rem[i] } else { 0 };
            for c in (0..=top).rev() {
                let add = w * c;
                if load + add > s.max {
                    continue;
                }
                cur[i] = c;
                rec(s, bin, rem, i + 1, load + add, cur, out);
            }
            cur[i] = 0;
        }
        rec(self, bin, rem, 0, bin.load, &mut cur, &mut out);
        if let Some(b) = bound {
            out.retain(|c| c <= b);
        }
        // Charge équilibrée : d'abord les motifs proches de la moyenne restante.
        let left: Minutes =
            rem.iter().zip(&self.keys).map(|(&c, k)| c * k.0).sum::<Minutes>() + self.bins[j..].iter().map(|b| b.load).sum::<Minutes>();
        let target = (left / (self.bins.len() - j).max(1) as Minutes).clamp(self.min, self.max);
        let load = |c: &Vec<u32>| bin.load + c.iter().zip(&self.keys).map(|(&n, k)| n * k.0).sum::<Minutes>();
        out.sort_by_key(|c| (load(c).abs_diff(target), std::cmp::Reverse(c.clone())));
        out
    }

    fn solve(&mut self, j: usize, rem: Vec<u32>, prev: Option<Vec<u32>>, acc: &mut Vec<Vec<u32>>) -> bool {
        self.nodes += 1;
        if self.nodes > NODE_BUDGET {
            return false;
        }
        if j == self.bins.len() {
            return rem.iter().all(|&c| c == 0);
        }
        let left: Minutes = rem.iter().zip(&self.keys).map(|(&c, k)| c * k.0).sum();
        let need: Minutes = self.bins[j..].iter().map(|b| self.min.saturating_sub(b.load)).sum();
        let room: Minutes = self.bins[j..].iter().map(|b| self.max.saturating_sub(b.load)).sum();
        if left < need || left > room {
            return false;
        }
        let bound = prev.filter(|_| j > 0 && self.same(j, j - 1));
        let key = (j, rem.clone(), bound.clone().unwrap_or_default());
        if self.failed.contains(&key) {
            return false;
        }
        for c in self.patterns(j, &rem, bound.as_ref()) {
            let next: Vec<u32> = rem.iter().zip(&c).map(|(r, x)| r - x).collect();
            acc.push(c.clone());
            if self.solve(j + 1, next, Some(c), acc) {
                return true;
            }
            acc.pop();
            if self.nodes > NODE_BUDGET {
                return false;
            }
        }
        self.failed.insert(key);
        false
    }
}

/// Répartition exacte de `free` entre `bins` (services dans [min, max], souhaits
/// exacts) : indice du professeur de chaque bloc, ou `None` (impossible, ou budget
/// épuisé si `*budget_hit`).
fn exact(free: &[Block], bins: &mut [Bin], min: Minutes, max: Minutes, budget_hit: &mut bool) -> Option<Vec<usize>> {
    // Sans souhait par niveau, seul le volume compte : les blocs de même volume sont
    // interchangeables (beaucoup moins d'états) ; sinon le niveau fait partie de la sorte.
    let by_level = bins.iter().any(|b| !b.wishes.is_empty());
    let sort_of = |b: &Block| -> (Minutes, Level) { (b.weekly, if by_level { b.level } else { Level::Sixieme }) };
    let mut keys: Vec<(Minutes, Level)> = free.iter().map(sort_of).collect();
    keys.sort_by_key(|k| (std::cmp::Reverse(k.0), k.1));
    keys.dedup();
    let rem: Vec<u32> = keys.iter().map(|k| free.iter().filter(|b| sort_of(b) == *k).count() as u32).collect();
    let mut solver = PatternSolver { keys: keys.clone(), bins, min, max, nodes: 0, failed: Default::default() };
    let mut acc = vec![];
    if !solver.solve(0, rem, None, &mut acc) {
        *budget_hit |= solver.nodes > NODE_BUDGET;
        return None;
    }
    // Blocs de chaque sorte distribués par niveau puis dans l'ordre des classes : un
    // professeur reçoit de préférence des classes consécutives d'un même niveau.
    let mut pools: Vec<Vec<usize>> = keys
        .iter()
        .map(|k| {
            let mut v: Vec<usize> = (0..free.len()).filter(|&i| sort_of(&free[i]) == *k).collect();
            v.sort_by_key(|&i| (free[i].level, i));
            v
        })
        .collect();
    let mut out = vec![usize::MAX; free.len()];
    for (j, c) in acc.iter().enumerate() {
        for (i, &n) in c.iter().enumerate() {
            for _ in 0..n {
                let b = pools[i].remove(0);
                out[b] = j;
                bins[j].load += free[b].weekly;
                *bins[j].counts.entry(free[b].level).or_default() += 1;
            }
        }
    }
    Some(out)
}

/// Répartition de repli : jamais au-delà du maximum ; remplit d'abord les services
/// incomplets presque pleins. Un bloc qu'aucun professeur ne peut prendre reçoit un
/// nouveau professeur si c'est permis, sinon il reste sans professeur.
fn greedy(
    blocks: &[Block],
    bins: &mut Vec<Bin>,
    min: Minutes,
    max: Minutes,
    allow_new: bool,
    new_ref: &mut dyn FnMut() -> TeacherRef,
) -> Vec<Option<usize>> {
    let mut out = vec![];
    for b in blocks {
        let pick = (0..bins.len())
            .filter(|&k| bins[k].accepts(b, max))
            .max_by_key(|&k| (bins[k].load < min, if bins[k].load < min { bins[k].load } else { Minutes::MAX - bins[k].load }));
        let k = match pick {
            Some(k) => Some(k),
            None if allow_new && b.weekly <= max => {
                bins.push(Bin { teacher: new_ref(), load: 0, wishes: BTreeMap::new(), counts: BTreeMap::new() });
                Some(bins.len() - 1)
            }
            None => None,
        };
        if let Some(k) = k {
            bins[k].load += b.weekly;
            *bins[k].counts.entry(b.level).or_default() += 1;
        }
        out.push(k);
    }
    out
}

fn level_name(l: Level) -> &'static str {
    match l {
        Level::Sixieme => "sixième",
        Level::Cinquieme => "cinquième",
        Level::Quatrieme => "quatrième",
        Level::Troisieme => "troisième",
    }
}

/// Numéro suivant pour « Matière n ».
fn next_number(p: &Project, subject: &Subject, taken: &[String]) -> u32 {
    (1..)
        .find(|n| {
            let name = format!("{} {n}", subject.name);
            !p.teachers.iter().any(|t| t.name == name) && !taken.contains(&name)
        })
        .expect("numéro libre")
}

/// Calcule une proposition de répartition (rien n'est modifié).
pub fn plan_staffing(p: &Project, opts: &PlanOptions) -> StaffingPlan {
    let min = p.settings.staffing.min_weekly;
    let max = p.settings.staffing.max_weekly.max(min);
    let mut plan = StaffingPlan::default();
    let subjects: Vec<&Subject> = p.subjects.iter().filter(|s| opts.subjects.as_ref().is_none_or(|v| v.contains(&s.id))).collect();
    for subject in subjects {
        let blocks = blocks_of(p, subject.id);
        if blocks.is_empty() {
            continue;
        }
        let need: Minutes = blocks.iter().map(|b| b.weekly).sum();
        // Professeurs de la matière (ceux qui l'enseignent).
        let teachers: Vec<&Teacher> = p.teachers.iter().filter(|t| t.teaches(subject.id)).collect();
        // Blocs conservés et blocs à répartir.
        let keep = |b: &Block| -> bool {
            let current = p.teaching_teacher(b.audience, b.subject_id);
            is_fixed(p, b.audience, b.subject_id) || (opts.keep_existing && current.is_some_and(|t| p.teacher(t).is_some()))
        };
        let mut free: Vec<Block> = blocks.iter().copied().filter(|b| !keep(b)).collect();
        // Plus gros blocs d'abord, puis par niveau (classes d'un même niveau ensemble).
        free.sort_by_key(|b| (std::cmp::Reverse(b.weekly), b.level));
        let bins: Vec<Bin> = teachers
            .iter()
            .map(|t| {
                let kept: Vec<Block> = p
                    .teachings()
                    .into_iter()
                    .filter(|x| p.teaching_teacher(x.audience, x.subject_id) == Some(t.id))
                    .filter_map(|x| {
                        let b = blocks_of(p, x.subject_id).into_iter().find(|b| b.audience == x.audience)?;
                        // Ses autres matières, et ses blocs conservés de cette matière.
                        (x.subject_id != subject.id || keep(&b)).then_some(b)
                    })
                    .collect();
                let mut counts = BTreeMap::new();
                for b in kept.iter().filter(|b| b.subject_id == subject.id) {
                    *counts.entry(b.level).or_insert(0) += 1;
                }
                Bin {
                    teacher: TeacherRef::Existing(t.id),
                    load: kept.iter().map(|b| b.weekly).sum(),
                    wishes: t.level_wishes.clone(),
                    counts,
                }
            })
            .collect();
        let m = bins.len();
        let total: Minutes = free.iter().map(|b| b.weekly).sum::<Minutes>() + bins.iter().map(|b| b.load).sum::<Minutes>();
        let kmin = (total.div_ceil(max)).max(1) as usize;
        let kmax = ((total / min.max(1)) as usize).max(kmin);
        let mut names_taken: Vec<String> = plan.new_teachers.iter().map(|t| t.name.clone()).collect();
        let mut new_teacher = |plan: &mut StaffingPlan| -> TeacherRef {
            let n = next_number(p, subject, &names_taken);
            let name = format!("{} {n}", subject.name);
            names_taken.push(name.clone());
            plan.new_teachers.push(NewTeacher {
                subject_id: subject.id,
                name: name.clone(),
                short_name: format!("{}{n}", subject.short_name),
                room_name: format!("Salle {name}"),
            });
            TeacherRef::New(plan.new_teachers.len() - 1)
        };
        // Recherche exacte pour k professeurs, du plus grand au plus petit.
        let mut found: Option<(Vec<Bin>, Vec<usize>)> = None;
        let mut budget_hit = false;
        if !free.is_empty() || bins.iter().any(|b| b.load < min) {
            let ks: Vec<usize> = if opts.allow_new_teachers { (m.max(kmin)..=m.max(kmax)).rev().collect() } else { vec![m] };
            for k in ks {
                let mut trial = bins.clone();
                while trial.len() < k {
                    trial.push(Bin { teacher: TeacherRef::New(usize::MAX), load: 0, wishes: BTreeMap::new(), counts: BTreeMap::new() });
                }
                // Professeurs identiques consécutifs (symétrie du solveur).
                trial.sort_by_key(|b| (b.load, b.wishes.len()));
                if let Some(out) = exact(&free, &mut trial, min, max, &mut budget_hit) {
                    found = Some((trial, out));
                    break;
                }
            }
        } else {
            found = Some((bins.clone(), vec![]));
        }
        let (final_bins, choice): (Vec<Bin>, Vec<Option<usize>>) = match found {
            Some((mut b, out)) => {
                for x in b.iter_mut() {
                    if x.teacher == TeacherRef::New(usize::MAX) {
                        x.teacher = new_teacher(&mut plan);
                    }
                }
                (b, out.into_iter().map(Some).collect())
            }
            None => {
                let mut b = bins.clone();
                let k0 = if opts.allow_new_teachers { m.max(kmin) } else { m };
                while b.len() < k0 {
                    let t = new_teacher(&mut plan);
                    b.push(Bin { teacher: t, load: 0, wishes: BTreeMap::new(), counts: BTreeMap::new() });
                }
                let mut mk = || TeacherRef::New(usize::MAX);
                let out = greedy(&free, &mut b, min, max, opts.allow_new_teachers, &mut mk);
                for x in b.iter_mut() {
                    if x.teacher == TeacherRef::New(usize::MAX) {
                        x.teacher = new_teacher(&mut plan);
                    }
                }
                (b, out)
            }
        };
        for (blk, c) in free.iter().zip(&choice) {
            let from = p.teaching_teacher(blk.audience, blk.subject_id).filter(|t| p.teacher(*t).is_some());
            match c {
                Some(k) => {
                    let to = final_bins[*k].teacher;
                    if to != TeacherRef::Existing(from.unwrap_or(u32::MAX)) || from.is_none() {
                        if from.is_some() {
                            plan.lessons_affected +=
                                p.lessons.iter().filter(|l| l.audience() == blk.audience && l.subject_id == blk.subject_id).count();
                        }
                        plan.changes.push(PlannedAssignment {
                            audience: blk.audience,
                            subject_id: blk.subject_id,
                            weekly: blk.weekly,
                            from,
                            to,
                        });
                    }
                }
                None => plan.unassigned.push(*blk),
            }
        }
        let loads: Vec<Minutes> = final_bins.iter().map(|b| b.load).collect();
        let in_range = loads.iter().all(|&l| l >= min && l <= max) && choice.iter().all(|c| c.is_some());
        let explanation = (!in_range).then(|| {
            let mut e = explain(subject, &blocks, need, &final_bins, min, max, kmin, kmax, m);
            if budget_hit {
                e.push_str(" La recherche d'une répartition exacte a atteint sa limite : ce n'est pas une preuve qu'aucune n'existe ; ajustez à la main ou fixez quelques affectations puis recalculez.");
            }
            e
        });
        plan.subjects.push(SubjectPlan {
            subject_id: subject.id,
            subject_name: subject.name.clone(),
            need_weekly: need,
            teachers: final_bins.len(),
            loads,
            in_range,
            explanation,
        });
    }
    plan
}

#[allow(clippy::too_many_arguments)]
fn explain(
    subject: &Subject,
    blocks: &[Block],
    need: Minutes,
    bins: &[Bin],
    min: Minutes,
    max: Minutes,
    _kmin: usize,
    kmax: usize,
    m: usize,
) -> String {
    let (fmin, fmax) = (fmt_duration(min), fmt_duration(max));
    let mut parts = vec![];
    if need < min {
        parts.push(format!(
            "{} : besoin total de {} par semaine, inférieur à un service de {} : un service reste incomplet ({} manquantes pour atteindre la cible).",
            subject.name,
            fmt_duration(need),
            fmin,
            fmt_duration(min - need)
        ));
    } else if ((need / min.max(1)) as usize) < (need.div_ceil(max.max(1)) as usize) {
        let kf = (need / min.max(1)) as usize;
        parts.push(format!(
            "{} : {} par semaine ne se partagent pas en services de {} à {} : avec {} professeur(s), plus de {} chacun ; avec {}, moins de {}.",
            subject.name,
            fmt_duration(need),
            fmin,
            fmax,
            kf,
            fmax,
            kf + 1,
            fmin
        ));
    } else {
        let mut sizes: Vec<Minutes> = blocks.iter().map(|b| b.weekly).collect();
        sizes.sort_unstable();
        sizes.dedup();
        parts.push(format!(
            "{} : {} par semaine en blocs de {} (un enseignement par classe reste à un seul professeur) : ces blocs ne se combinent pas pour donner {} à {} à chacun des {} professeur(s) envisagés.",
            subject.name,
            fmt_duration(need),
            sizes.iter().map(|&x| fmt_duration(x)).collect::<Vec<_>>().join(", "),
            fmin,
            fmax,
            kmax
        ));
    }
    if m > kmax && need >= min {
        parts.push(format!("{m} professeurs existent pour cette matière : au moins un service reste sous {fmin} (aucun professeur n'est supprimé automatiquement)."));
    }
    if bins.iter().any(|b| !b.wishes.is_empty() && !b.wishes_met()) {
        parts.push(
            "Des souhaits de répartition par niveau ne peuvent pas être satisfaits avec les classes disponibles et la plage de service."
                .to_string(),
        );
    }
    parts.join(" ")
}

/// Applique une proposition : crée les professeurs (une salle personnelle chacun, salle
/// attitrée) et les affectations. Les affectations fixées ne sont jamais touchées.
pub fn apply_plan(p: &mut Project, plan: &StaffingPlan) -> OpResult<Vec<u32>> {
    let mut created = vec![];
    for nt in &plan.new_teachers {
        let rid = p.alloc_id();
        p.rooms.push(Room {
            id: rid,
            name: nt.room_name.clone(),
            short_name: nt.short_name.clone(),
            kind: RoomKind::Ordinary,
            capacity: None,
            active: true,
            unavailable_even: vec![],
            unavailable_odd: vec![],
        });
        let tid = p.alloc_id();
        p.teachers.push(Teacher {
            id: tid,
            name: nt.name.clone(),
            short_name: nt.short_name.clone(),
            subject_ids: vec![nt.subject_id],
            service_target: Some(p.settings.staffing.min_weekly),
            unavailable_even: vec![],
            unavailable_odd: vec![],
            home_room: Some(rid),
            level_wishes: BTreeMap::new(),
        });
        created.push(tid);
    }
    for c in &plan.changes {
        if is_fixed(p, c.audience, c.subject_id) {
            continue;
        }
        let tid = match c.to {
            TeacherRef::Existing(t) => t,
            TeacherRef::New(i) => *created.get(i).ok_or_else(|| Refusal::new(codes::ERREUR_INTERNE, "Proposition incohérente."))?,
        };
        match c.audience {
            Audience::Class(cid) => {
                p.classes
                    .iter_mut()
                    .find(|x| x.id == cid)
                    .ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?
                    .assignments
                    .insert(c.subject_id, tid);
            }
            Audience::Group(g) => {
                if let Some(t) = p.groups.iter_mut().find(|x| x.id == g).and_then(|x| x.teachings.get_mut(&c.subject_id)) {
                    t.teacher_id = Some(tid);
                }
            }
        }
    }
    Ok(created)
}

/// Calcule et applique la répartition (une seule opération).
pub fn recompute(p: &mut Project, opts: &PlanOptions) -> OpResult<StaffingPlan> {
    let plan = plan_staffing(p, opts);
    apply_plan(p, &plan)?;
    Ok(plan)
}

// ---------------------------------------------------------------- bilan

/// Une affectation d'un professeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeacherTeaching {
    pub audience: Audience,
    pub audience_name: String,
    pub subject_id: u32,
    pub weekly: Minutes,
    pub fixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStatus {
    /// Sous l'objectif (service incomplet : alerte de préparation).
    Under,
    Ok,
    /// Au-delà du maximum.
    Over,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeacherStaffing {
    pub teacher_id: u32,
    pub name: String,
    pub subjects: Vec<u32>,
    pub room_id: Option<u32>,
    pub room_name: Option<String>,
    pub teachings: Vec<TeacherTeaching>,
    /// Résumé par niveau (« 2 classes de 6e + 2 classes de 4e »).
    pub summary: String,
    /// Service affecté (par semaine, moyenne sur le cycle).
    pub assigned_weekly: Minutes,
    /// Heures réellement placées (moyenne par semaine sur le cycle).
    pub placed_weekly: Minutes,
    pub target: Minutes,
    pub max: Minutes,
    /// Écart à l'objectif (service − objectif).
    pub gap: i64,
    pub status: ServiceStatus,
    pub wishes: BTreeMap<Level, u32>,
    /// Message prêt à afficher si le service est incomplet ou surchargé.
    pub alert: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectStaffing {
    pub subject_id: u32,
    pub name: String,
    /// Besoin total de la matière (par semaine en moyenne).
    pub need_weekly: Minutes,
    pub assigned_weekly: Minutes,
    /// Enseignements sans professeur.
    pub unassigned: Vec<TeacherTeaching>,
    pub teacher_ids: Vec<u32>,
}

/// Bilan de la répartition (écran « Professeurs et répartition »).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffingReport {
    pub min_weekly: Minutes,
    pub max_weekly: Minutes,
    pub classes: usize,
    pub teachers: Vec<TeacherStaffing>,
    pub subjects: Vec<SubjectStaffing>,
    pub teachings_total: usize,
    pub teachings_assigned: usize,
    pub under: usize,
    pub over: usize,
}

fn summary_of(p: &Project, teachings: &[TeacherTeaching]) -> String {
    let mut by_level: BTreeMap<Level, u32> = BTreeMap::new();
    let mut groups = 0;
    for t in teachings {
        match t.audience {
            Audience::Class(c) => {
                if let Some(c) = p.class(c) {
                    *by_level.entry(c.level).or_default() += 1;
                }
            }
            Audience::Group(_) => groups += 1,
        }
    }
    let mut parts: Vec<String> =
        by_level.iter().map(|(l, n)| format!("{n} classe{} de {}", if *n > 1 { "s" } else { "" }, l.label())).collect();
    if groups > 0 {
        parts.push(format!("{groups} groupe{}", if groups > 1 { "s" } else { "" }));
    }
    parts.join(" + ")
}

pub fn staffing_report(p: &Project) -> StaffingReport {
    let min = p.settings.staffing.min_weekly;
    let max = p.settings.staffing.max_weekly.max(min);
    let teachings = p.teachings();
    let mut teachers = vec![];
    for t in &p.teachers {
        let mine: Vec<TeacherTeaching> = teachings
            .iter()
            .filter(|x| p.teaching_teacher(x.audience, x.subject_id) == Some(t.id))
            .map(|x| TeacherTeaching {
                audience: x.audience,
                audience_name: p.audience_name(x.audience),
                subject_id: x.subject_id,
                weekly: p.teaching_weekly(x.audience, x.subject_id),
                fixed: is_fixed(p, x.audience, x.subject_id),
            })
            .collect();
        let assigned: Minutes = mine.iter().map(|x| x.weekly).sum();
        let placed_cycle: Minutes =
            p.lessons.iter().filter(|l| p.lesson_teacher(l) == Some(t.id)).map(|l| l.duration * l.weeks.multiplicity()).sum();
        let status = if assigned > max {
            ServiceStatus::Over
        } else if assigned < min {
            ServiceStatus::Under
        } else {
            ServiceStatus::Ok
        };
        let alert = match status {
            ServiceStatus::Under => Some(format!(
                "{} affectées, {} manquantes pour atteindre la cible de {}.",
                fmt_duration(assigned),
                fmt_duration(min - assigned),
                fmt_duration(min)
            )),
            ServiceStatus::Over => Some(format!(
                "{} affectées : {} au-delà du maximum de {}.",
                fmt_duration(assigned),
                fmt_duration(assigned - max),
                fmt_duration(max)
            )),
            ServiceStatus::Ok => None,
        };
        teachers.push(TeacherStaffing {
            teacher_id: t.id,
            name: t.name.clone(),
            subjects: t.subject_ids.clone(),
            room_id: t.home_room,
            room_name: t.home_room.and_then(|r| p.room(r)).map(|r| r.name.clone()),
            summary: summary_of(p, &mine),
            teachings: mine,
            assigned_weekly: assigned,
            placed_weekly: placed_cycle / 2,
            target: min,
            max,
            gap: assigned as i64 - min as i64,
            status,
            wishes: t.level_wishes.clone(),
            alert,
        });
    }
    let subjects: Vec<SubjectStaffing> = p
        .subjects
        .iter()
        .filter_map(|s| {
            let blocks = blocks_of(p, s.id);
            if blocks.is_empty() {
                return None;
            }
            let unassigned: Vec<TeacherTeaching> = blocks
                .iter()
                .filter(|b| p.teaching_teacher(b.audience, s.id).and_then(|t| p.teacher(t)).is_none())
                .map(|b| TeacherTeaching {
                    audience: b.audience,
                    audience_name: p.audience_name(b.audience),
                    subject_id: s.id,
                    weekly: b.weekly,
                    fixed: false,
                })
                .collect();
            let need: Minutes = blocks.iter().map(|b| b.weekly).sum();
            Some(SubjectStaffing {
                subject_id: s.id,
                name: s.name.clone(),
                need_weekly: need,
                assigned_weekly: need - unassigned.iter().map(|u| u.weekly).sum::<Minutes>(),
                unassigned,
                teacher_ids: p.teachers.iter().filter(|t| t.teaches(s.id)).map(|t| t.id).collect(),
            })
        })
        .collect();
    let total = teachings.len();
    let assigned = teachings.iter().filter(|t| p.teaching_teacher(t.audience, t.subject_id).and_then(|x| p.teacher(x)).is_some()).count();
    StaffingReport {
        min_weekly: min,
        max_weekly: max,
        classes: p.classes.len(),
        under: teachers.iter().filter(|t| t.status == ServiceStatus::Under).count(),
        over: teachers.iter().filter(|t| t.status == ServiceStatus::Over).count(),
        teachers,
        subjects,
        teachings_total: total,
        teachings_assigned: assigned,
    }
}

// ---------------------------------------------------------------- création simplifiée

/// Hypothèse du parcours simplifié : le bloc de sciences de 6e (3h) est réparti en
/// 1h30 de SVT et 1h30 de physique-chimie (modifiable ensuite dans « Matières »). Le
/// bloc commun n'est plus enseigné : il n'est pas compté en plus.
pub const SCIENCE_SPLIT_6E: (Minutes, Minutes) = (90, 90);

/// Applique la répartition des sciences de 6e.
fn split_sciences_6e(p: &mut Project) {
    let find = |p: &Project, s: &str| p.subjects.iter().position(|x| x.short_name == s);
    if let (Some(sci), Some(svt), Some(pc)) = (find(p, "SCI"), find(p, "SVT"), find(p, "PC")) {
        if p.subjects[sci].volumes.remove(&Level::Sixieme).is_some() {
            p.subjects[svt].volumes.insert(Level::Sixieme, SCIENCE_SPLIT_6E.0);
            p.subjects[pc].volumes.insert(Level::Sixieme, SCIENCE_SPLIT_6E.1);
        }
        if p.subjects[sci].volumes.is_empty() {
            p.subjects.remove(sci);
        }
    }
}

/// Récapitulatif avant création.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupPreview {
    pub class_names: Vec<String>,
    pub teachers: Vec<NewTeacher>,
    pub subjects: Vec<SubjectPlan>,
    pub rooms: usize,
    pub min_weekly: Minutes,
    pub max_weekly: Minutes,
    /// Hypothèses affichées (sciences de 6e, horaires par défaut…).
    pub assumptions: Vec<String>,
}

/// Projet complet du parcours simplifié : classes, professeurs par matière avec leur
/// salle personnelle (salle attitrée), première répartition. Horaires et paramètres par
/// défaut ; mode avec salles activé (les salles personnelles sont ordinaires, sans
/// capacité connue ; aucune salle spécialisée n'est exigée).
pub fn simple_project(id: String, name: &str, school_year: &str, counts: [u32; 4]) -> OpResult<(Project, StaffingPlan)> {
    if name.trim().is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Indiquez le nom du projet."));
    }
    if counts.iter().any(|&n| n > 30) || counts.iter().all(|&n| n == 0) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Indiquez entre 1 et 30 classes par niveau (au moins une classe)."));
    }
    let mut p = new_project(
        id,
        &NewProjectInput {
            name: name.trim().into(),
            school_year: school_year.into(),
            class_counts: counts,
            wednesday_afternoon_off: false,
        },
    );
    split_sciences_6e(&mut p);
    p.settings.rooms.enabled = true;
    let plan = recompute(&mut p, &PlanOptions { subjects: None, keep_existing: false, allow_new_teachers: true })?;
    Ok((p, plan))
}

pub fn simple_preview(name: &str, school_year: &str, counts: [u32; 4]) -> OpResult<SetupPreview> {
    let (p, plan) = simple_project("aperçu".into(), if name.trim().is_empty() { "Aperçu" } else { name }, school_year, counts)?;
    let s = &p.settings;
    let mut assumptions = vec![
        format!(
            "Services visés : {} à {} par professeur (paramètres de planification de ce parcours, modifiables), heures comptées en moyenne sur le cycle paire / impaire.",
            fmt_duration(s.staffing.min_weekly),
            fmt_duration(s.staffing.max_weekly)
        ),
        "Un professeur par matière ; chaque enseignement d'une classe est confié à un seul professeur ; noms et salles modifiables ensuite.".into(),
        "Une salle personnelle par professeur (salle attitrée, sans capacité connue) : elle est utilisée par défaut, mais n'est jamais imposée. Les laboratoires, gymnases et autres installations restent à déclarer dans les réglages avancés.".into(),
        "Horaires par défaut : lundi à vendredi, 8h–17h, pause déjeuner d'au moins 1h30 entre 11h et 13h30 (modifiables dans les réglages avancés).".into(),
    ];
    if counts[0] > 0 {
        assumptions.insert(
            1,
            format!(
                "Sciences en 6e : {} de SVT + {} de physique-chimie (hypothèse modifiable dans « Matières ») ; le bloc commun de 3h n'est pas compté en plus.",
                fmt_duration(SCIENCE_SPLIT_6E.0),
                fmt_duration(SCIENCE_SPLIT_6E.1)
            ),
        );
    }
    Ok(SetupPreview {
        class_names: p.classes.iter().map(|c| c.name.clone()).collect(),
        teachers: plan.new_teachers.clone(),
        subjects: plan.subjects.clone(),
        rooms: p.rooms.len(),
        min_weekly: s.staffing.min_weekly,
        max_weekly: s.staffing.max_weekly,
        assumptions,
    })
}

// ---------------------------------------------------------------- ajustements

/// Ajoute un professeur pour une matière (« Matière n ») avec sa salle personnelle.
pub fn add_subject_teacher(p: &mut Project, subject_id: u32) -> OpResult<u32> {
    let subject = p.subject(subject_id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Matière introuvable."))?;
    let n = next_number(p, &subject, &[]);
    let name = format!("{} {n}", subject.name);
    let plan = StaffingPlan {
        new_teachers: vec![NewTeacher {
            subject_id,
            name: name.clone(),
            short_name: format!("{}{n}", subject.short_name),
            room_name: format!("Salle {name}"),
        }],
        ..Default::default()
    };
    Ok(apply_plan(p, &plan)?[0])
}

/// Renomme un professeur et sa salle personnelle (sans toucher aux références).
pub fn rename_teacher_and_room(p: &mut Project, teacher_id: u32, name: &str, room_name: Option<&str>) -> OpResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom du professeur ne peut pas être vide."));
    }
    if p.teachers.iter().any(|t| t.id != teacher_id && t.name == name) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Un professeur s'appelle déjà « {name} ».")));
    }
    let t =
        p.teachers.iter_mut().find(|t| t.id == teacher_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Professeur introuvable."))?;
    t.name = name.to_string();
    let room = t.home_room;
    if let (Some(rid), Some(rn)) = (room, room_name) {
        let rn = rn.trim();
        if rn.is_empty() {
            return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom de la salle ne peut pas être vide."));
        }
        if p.rooms.iter().any(|r| r.id != rid && r.name == rn) {
            return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Une salle s'appelle déjà « {rn} ».")));
        }
        if let Some(r) = p.rooms.iter_mut().find(|r| r.id == rid) {
            r.name = rn.to_string();
        }
    }
    Ok(())
}

/// Fixe (ou libère) l'affectation d'un enseignement de classe.
pub fn set_assignment_fixed(p: &mut Project, class_id: u32, subject_id: u32, fixed: bool) -> OpResult<()> {
    let c = p.classes.iter_mut().find(|c| c.id == class_id).ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Classe introuvable."))?;
    c.fixed_assignments.retain(|&s| s != subject_id);
    if fixed {
        c.fixed_assignments.push(subject_id);
        c.fixed_assignments.sort_unstable();
    }
    Ok(())
}

/// Souhait de répartition d'un professeur (nombre de classes par niveau ; vide = aucun).
/// Refusé avec l'explication s'il est incompatible avec les classes disponibles ou la
/// plage de service.
pub fn set_level_wishes(p: &mut Project, teacher_id: u32, wishes: BTreeMap<Level, u32>) -> OpResult<()> {
    let t = p.teacher(teacher_id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Professeur introuvable."))?;
    let wishes: BTreeMap<Level, u32> = wishes.into_iter().filter(|(_, n)| *n > 0).collect();
    let Some(&sid) = t.subject_ids.first() else {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("{} n'a pas de matière.", t.name)));
    };
    let blocks = blocks_of(p, sid);
    let mut hours = 0;
    for (&level, &n) in &wishes {
        let available: Vec<&Block> = blocks.iter().filter(|b| b.level == level && matches!(b.audience, Audience::Class(_))).collect();
        // Les souhaits des autres professeurs de la matière pour ce niveau.
        let others: u32 =
            p.teachers.iter().filter(|x| x.id != teacher_id && x.teaches(sid)).filter_map(|x| x.level_wishes.get(&level)).sum();
        if n + others > available.len() as u32 {
            return Err(Refusal::new(
                codes::SAISIE_INVALIDE,
                format!(
                    "{} : {} classe(s) de {} demandée(s), mais il n'y a que {} classe(s) de {} en {}{}.",
                    t.name,
                    n,
                    level_name(level),
                    available.len(),
                    level_name(level),
                    p.subject(sid).map(|s| s.name.clone()).unwrap_or_default(),
                    if others > 0 { format!(", dont {others} déjà demandée(s) par d'autres professeurs") } else { String::new() }
                ),
            ));
        }
        hours += n * available.first().map(|b| b.weekly).unwrap_or(0);
    }
    let max = p.settings.staffing.max_weekly;
    if hours > max {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!(
                "{} : ces classes représentent {} par semaine, au-delà du maximum de {}.",
                t.name,
                fmt_duration(hours),
                fmt_duration(max)
            ),
        ));
    }
    p.teachers.iter_mut().find(|x| x.id == teacher_id).expect("vérifié").level_wishes = wishes;
    Ok(())
}

/// Suppression d'un professeur avec réattribution de ses enseignements : à un autre
/// professeur (`to`), ou par le calcul automatique (`None`). Les cours ne sont jamais
/// supprimés ; refusée si des cours verrouillés en dépendent.
pub fn delete_teacher_reassign(p: &mut Project, teacher_id: u32, to: Option<u32>) -> OpResult<StaffingPlan> {
    let t = p.teacher(teacher_id).cloned().ok_or_else(|| Refusal::new(codes::INTROUVABLE, "Professeur introuvable."))?;
    if p.lessons.iter().any(|l| l.locked && p.lesson_teacher(l) == Some(teacher_id)) {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            format!("Des cours verrouillés sont assurés par {} : déverrouillez-les avant de supprimer ce professeur.", t.name),
        ));
    }
    if let Some(x) = to {
        if x == teacher_id || p.teacher(x).is_none() {
            return Err(Refusal::new(codes::INTROUVABLE, "Professeur de remplacement introuvable."));
        }
    }
    let mut candidate = p.clone();
    // Retire le professeur ; ses enseignements deviennent sans professeur (non fixés).
    for c in candidate.classes.iter_mut() {
        let subjects: Vec<u32> = c.assignments.iter().filter(|(_, &v)| v == teacher_id).map(|(&s, _)| s).collect();
        for s in subjects {
            c.fixed_assignments.retain(|&x| x != s);
            match to {
                Some(x) => {
                    c.assignments.insert(s, x);
                }
                None => {
                    c.assignments.remove(&s);
                }
            }
        }
    }
    for g in candidate.groups.iter_mut() {
        for gt in g.teachings.values_mut() {
            if gt.teacher_id == Some(teacher_id) {
                gt.teacher_id = to;
            }
        }
    }
    candidate.teachers.retain(|x| x.id != teacher_id);
    let plan = if to.is_none() {
        recompute(&mut candidate, &PlanOptions { subjects: Some(t.subject_ids.clone()), keep_existing: true, allow_new_teachers: true })?
    } else {
        StaffingPlan::default()
    };
    *p = candidate;
    Ok(plan)
}

// ---------------------------------------------------------------- nombre de classes

/// Conséquences d'un changement du nombre de classes (aperçu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassCountPreview {
    pub added: Vec<String>,
    /// Classes retirées (les dernières de chaque niveau) et leurs cours.
    pub removed: Vec<RemovedClass>,
    /// Besoin hebdomadaire par matière : avant, après.
    pub needs: Vec<(String, Minutes, Minutes)>,
    /// Répartition proposée pour les nouveaux enseignements (affectations existantes
    /// conservées).
    pub plan: StaffingPlan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedClass {
    pub class_id: u32,
    pub name: String,
    pub lessons: usize,
    pub locked_lessons: usize,
}

fn resize_classes(p: &mut Project, counts: [u32; 4]) -> (Vec<String>, Vec<RemovedClass>) {
    let mut added = vec![];
    let mut removed = vec![];
    for (i, level) in Level::ALL.iter().enumerate() {
        let current: Vec<u32> = p.classes.iter().filter(|c| c.level == *level).map(|c| c.id).collect();
        let target = counts[i] as usize;
        if target > current.len() {
            for _ in current.len()..target {
                let name = crate::defaults::next_class_name(p, *level);
                let _ = crate::ops::add_class(p, *level, Some(&name));
                added.push(name);
            }
        } else {
            for &cid in current.iter().rev().take(current.len() - target) {
                let name = p.class(cid).map(|c| c.name.clone()).unwrap_or_default();
                let ls: Vec<&Lesson> = p.lessons.iter().filter(|l| p.lesson_classes(l).contains(&cid)).collect();
                removed.push(RemovedClass {
                    class_id: cid,
                    name,
                    lessons: ls.len(),
                    locked_lessons: ls.iter().filter(|l| l.locked).count(),
                });
            }
            for r in &removed {
                let _ = crate::ops::delete_class(p, r.class_id, true);
            }
        }
    }
    (added, removed)
}

pub fn class_count_preview(p: &Project, counts: [u32; 4]) -> ClassCountPreview {
    let mut q = p.clone();
    let before: BTreeMap<u32, Minutes> = p.subjects.iter().map(|s| (s.id, blocks_of(p, s.id).iter().map(|b| b.weekly).sum())).collect();
    let (added, removed) = resize_classes(&mut q, counts);
    let needs = q
        .subjects
        .iter()
        .map(|s| (s.name.clone(), before.get(&s.id).copied().unwrap_or(0), blocks_of(&q, s.id).iter().map(|b| b.weekly).sum()))
        .filter(|(_, a, b)| a != b)
        .collect();
    let plan = plan_staffing(&q, &PlanOptions { subjects: None, keep_existing: true, allow_new_teachers: true });
    ClassCountPreview { added, removed, needs, plan }
}

/// Change le nombre de classes par niveau sans recréer le projet : ajoute les classes
/// manquantes (noms suivants), retire les dernières classes d'un niveau (confirmation
/// si elles ont des cours ; refus si des cours verrouillés en dépendent), puis répartit
/// les nouveaux enseignements en conservant toutes les affectations existantes. Aucun
/// professeur n'est supprimé ; les emplois du temps existants ne sont pas modifiés.
pub fn apply_class_counts(p: &mut Project, counts: [u32; 4], confirm: bool) -> OpResult<ClassCountPreview> {
    let preview = class_count_preview(p, counts);
    if let Some(r) = preview.removed.iter().find(|r| r.locked_lessons > 0) {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            format!("{} a {} cours verrouillé(s) : déverrouillez-les avant de retirer cette classe.", r.name, r.locked_lessons),
        ));
    }
    let lessons: usize = preview.removed.iter().map(|r| r.lessons).sum();
    if lessons > 0 && !confirm {
        return Err(Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!(
                "Retirer {} supprime {lessons} cours placés de ces classes (les autres emplois du temps ne changent pas). Confirmez.",
                preview.removed.iter().map(|r| r.name.clone()).collect::<Vec<_>>().join(", ")
            ),
        ));
    }
    resize_classes(p, counts);
    let plan = plan_staffing(p, &PlanOptions { subjects: None, keep_existing: true, allow_new_teachers: true });
    apply_plan(p, &plan)?;
    Ok(ClassCountPreview { plan, ..preview })
}

/// Nom de la n-ième classe d'un niveau (réexport pratique pour l'interface).
pub fn class_label(level: Level, index: u32) -> String {
    class_name(level, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(n: usize, w: Minutes, l: Level) -> Vec<Block> {
        (0..n).map(|i| Block { audience: Audience::Class(i as u32), subject_id: 1, weekly: w, level: l }).collect()
    }

    fn bins(k: usize) -> Vec<Bin> {
        (0..k).map(|i| Bin { teacher: TeacherRef::Existing(i as u32), load: 0, wishes: BTreeMap::new(), counts: BTreeMap::new() }).collect()
    }

    #[test]
    fn preuve_rapide_quand_les_blocs_ne_se_combinent_pas() {
        // 90 blocs de 2h30 : seul 8 blocs (20h) tiennent dans 18h–21h ; 90 n'est pas un
        // multiple de 8 : impossible, démontré sans épuiser le budget.
        let mut free = blocks(30, 150, Level::Cinquieme);
        free.extend(blocks(30, 150, Level::Quatrieme));
        free.extend(blocks(30, 150, Level::Troisieme));
        for k in [11, 12] {
            let mut b = bins(k);
            let mut hit = false;
            assert!(exact(&free, &mut b, 1080, 1260, &mut hit).is_none());
            assert!(!hit, "k = {k} : budget épuisé au lieu d'une preuve");
        }
    }
}
