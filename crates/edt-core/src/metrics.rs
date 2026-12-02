//! Indicateurs de qualité d'un emploi du temps et score pondéré des préférences.
//!
//! Ces indicateurs servent à **mesurer** (banc d'essai, aperçu d'une proposition) et à
//! **optimiser** (phase d'amélioration du générateur). Les deux usages partagent les mêmes
//! fonctions de calcul par journée ([`day_stats`], [`class_day_score`]…), si bien que
//! l'optimisation améliore exactement le score affiché.
//!
//! # Définitions
//!
//! Tout est calculé séparément pour chaque semaine (paire, impaire) et chaque jour ouvert,
//! sur la grille (`grid_step`, 30 min par défaut).
//!
//! - **Trou** : période libre entre deux cours d'une même journée (d'une classe ou d'un
//!   professeur). Ne sont **pas** comptées comme trou :
//!   - la **pause déjeuner** : la plus longue plage libre de la fenêtre déjeuner, si elle
//!     atteint la durée minimale (celle des élèves pour une classe, celle de la règle des
//!     professeurs — 1h par défaut, même désactivée — pour un professeur) ;
//!   - les **créneaux fermés** (par exemple le mercredi après-midi).
//!
//!   Le nombre de trous compte les plages libres entre deux cours qui contiennent au moins
//!   une demi-heure comptée ; la durée additionne les minutes comptées.
//! - **Amplitude** : intervalle entre le début du premier cours et la fin du dernier cours
//!   de la journée. Une journée sans cours n'a pas d'amplitude (elle n'est pas comptée).
//! - **Journée étalée** : journée d'au plus 3h de cours dont l'amplitude atteint 4h ou plus ;
//!   l'étalement vaut amplitude − heures de cours.
//! - **Équilibre des journées** (classes) : écart, sur chaque semaine, entre la charge de
//!   chaque jour et une répartition proportionnelle aux créneaux ouverts du jour
//!   (le mercredi après-midi fermé compte donc pour une demi-journée).
//! - **Équilibre des semaines** : |charge paire − charge impaire| par classe ; le score ne
//!   compte que l'écart au-delà de la tolérance des paramètres.
//! - **Même matière le même jour** : séances au-delà de la première d'une matière, par
//!   classe, jour et semaine.
//! - **Fractionnement** : nombre de séances sur le cycle au-delà du minimum nécessaire pour
//!   le volume avec les durées autorisées sans heure de fin imposée (une séance
//!   hebdomadaire compte pour deux). Exemple : EPS 4h par semaine en séances de 1h au lieu
//!   de 2h.
//!
//! Le score pondéré est la somme des poids ([`PreferenceWeights`]) multipliés par ces
//! quantités (en demi-heures ou en séances). Plus il est bas, mieux c'est. Il ne dit rien
//! des contraintes obligatoires, vérifiées séparément par le validateur.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::time::Minutes;

/// Seuils de la journée « étalée ».
pub const LIGHT_DAY: Minutes = 180;
pub const LONG_SPAN: Minutes = 240;

/// Géométrie d'une journée (masques de bits au pas de la grille, bit = minute / pas).
#[derive(Clone, Copy, Debug)]
pub struct DayGeom {
    /// Créneaux ouverts.
    pub open: u128,
    /// Fenêtre déjeuner.
    pub window: u128,
}

/// Statistiques d'une journée (en créneaux de grille).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DayStats {
    pub busy: u32,
    pub span: u32,
    pub gap_slots: u32,
    pub gap_count: u32,
}

pub fn bits(from_slot: u32, to_slot: u32) -> u128 {
    if to_slot <= from_slot {
        return 0;
    }
    let width = to_slot - from_slot;
    let m = if width >= 128 { u128::MAX } else { (1u128 << width) - 1 };
    m << from_slot
}

/// Plus longue plage de bits à 1 (la première en cas d'égalité) : (début, longueur).
fn longest_run(mut m: u128) -> (u32, u32) {
    let mut best = (0, 0);
    while m != 0 {
        let start = m.trailing_zeros();
        let shifted = m >> start;
        let len = (!shifted).trailing_zeros().min(128 - start);
        if len > best.1 {
            best = (start, len);
        }
        m &= !bits(start, start + len);
    }
    best
}

/// Trous, amplitude et charge d'une journée dont les cours occupent `m`.
/// `lunch_min` : durée minimale de la pause (en créneaux) pour l'exclure des trous.
pub fn day_stats(m: u128, geom: &DayGeom, lunch_min: u32) -> DayStats {
    if m == 0 {
        return DayStats::default();
    }
    let first = m.trailing_zeros();
    let last = 127 - m.leading_zeros();
    let inner = bits(first, last + 1) & !m;
    let mut excluded = !geom.open;
    let (ls, ll) = longest_run(geom.window & !m);
    if ll > 0 && ll >= lunch_min {
        excluded |= bits(ls, ls + ll);
    }
    let counted = inner & !excluded;
    let mut gap_count = 0;
    let mut runs = inner;
    while runs != 0 {
        let s = runs.trailing_zeros();
        let len = (!(runs >> s)).trailing_zeros().min(128 - s);
        let run = bits(s, s + len);
        if run & counted != 0 {
            gap_count += 1;
        }
        runs &= !run;
    }
    DayStats { busy: m.count_ones(), span: last + 1 - first, gap_slots: counted.count_ones(), gap_count }
}

/// Étalement d'une journée peu chargée (en créneaux).
pub fn spread_slots(st: &DayStats, step: Minutes) -> u32 {
    if st.busy == 0 || st.busy * step > LIGHT_DAY || st.span * step < LONG_SPAN {
        0
    } else {
        st.span - st.busy
    }
}

/// Score d'une journée de classe : trous, étalement, répétitions d'une matière.
pub fn class_day_score(st: &DayStats, repeats: u32, step: Minutes, w: &PreferenceWeights) -> u64 {
    w.class_gaps as u64 * st.gap_slots as u64
        + w.spread_days as u64 * spread_slots(st, step) as u64
        + w.subject_spread as u64 * repeats as u64
}

/// Score d'une journée de professeur : trous et étalement.
pub fn teacher_day_score(st: &DayStats, step: Minutes, w: &PreferenceWeights) -> u64 {
    w.teacher_gaps as u64 * st.gap_slots as u64 + w.spread_days as u64 * spread_slots(st, step) as u64
}

/// Écart à la répartition équilibrée d'une semaine de classe, en créneaux.
/// `loads[d]` et `caps[d]` en créneaux.
pub fn balance_slots(loads: &[u32], caps: &[u32]) -> u32 {
    let total: u64 = loads.iter().map(|&x| x as u64).sum();
    let cap: u64 = caps.iter().map(|&x| x as u64).sum();
    if total == 0 || cap == 0 {
        return 0;
    }
    let dev: u64 = loads.iter().zip(caps).map(|(&l, &c)| (l as u64 * cap).abs_diff(total * c as u64)).sum();
    (dev / cap) as u32
}

/// Nombre minimal de séances pour un volume de cycle, avec les durées autorisées sans
/// heure de fin imposée (`None` si ce volume ne s'obtient pas avec ces seules durées).
pub fn min_sessions(subject: &Subject, cycle_minutes: Minutes, step: Minutes) -> Option<u32> {
    let step = step.max(1);
    let coins: Vec<usize> =
        subject.enabled_rules().filter(|r| r.allowed_ends.is_empty() && r.minutes > 0).map(|r| (r.minutes / step) as usize).collect();
    if coins.is_empty() || cycle_minutes == 0 || cycle_minutes % step != 0 {
        return None;
    }
    let n = (cycle_minutes / step) as usize;
    let mut best = vec![u32::MAX; n + 1];
    best[0] = 0;
    for i in 1..=n {
        for &c in &coins {
            if c <= i && best[i - c] != u32::MAX {
                best[i] = best[i].min(best[i - c] + 1);
            }
        }
    }
    (best[n] != u32::MAX).then_some(best[n])
}

/// Séances au-delà du minimum pour un volume de cycle donné (durées sans fin imposée).
pub fn extra_sessions(subject: &Subject, cycle_minutes: Minutes, sessions: u32, step: Minutes) -> u32 {
    min_sessions(subject, cycle_minutes, step).map(|m| sessions.saturating_sub(m)).unwrap_or(0)
}

/// Géométrie des jours ouverts (dans l'ordre des paramètres).
pub fn day_geoms(settings: &Settings) -> Vec<(u8, DayGeom)> {
    let step = settings.grid_step.max(1);
    let window = bits(settings.lunch.window_start / step, settings.lunch.window_end / step);
    settings
        .enabled_days()
        .map(|d| {
            let mut open = 0u128;
            let mut t = d.start;
            while t + step <= d.end {
                if d.slot_open(t, step) && t / step < 128 {
                    open |= 1u128 << (t / step);
                }
                t += step;
            }
            (d.day, DayGeom { open, window })
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapStats {
    /// Nombre de trous.
    pub count: u32,
    /// Durée totale des trous, en minutes.
    pub minutes: Minutes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmplitudeStats {
    /// Journées avec au moins un cours (comptées par semaine).
    pub days: u32,
    /// Amplitude totale, en minutes.
    pub total_minutes: Minutes,
    /// Amplitude moyenne d'une journée avec cours, en minutes.
    pub average_minutes: Minutes,
    /// Plus grande amplitude, en minutes.
    pub max_minutes: Minutes,
}

/// Détail du score pondéré.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreParts {
    pub class_gaps: u64,
    pub teacher_gaps: u64,
    pub spread_days: u64,
    pub day_balance: u64,
    pub subject_spread: u64,
    pub splits: u64,
    pub week_balance: u64,
    #[serde(default)]
    pub home_room: u64,
}

/// Le cours est-il placé hors de la salle attitrée de son professeur alors que
/// celle-ci convenait ? (Une salle imposée au cours n'est jamais pénalisée.)
pub fn is_home_room_miss(project: &Project, l: &Lesson) -> bool {
    !l.room_fixed && project.home_room_for_audience(l.audience(), l.subject_id).is_some_and(|h| l.room_id != Some(h))
}

/// Écart entre les semaines compté dans le score (créneaux au-delà de la tolérance).
pub fn week_excess_slots(even: u32, odd: u32, tolerance: Minutes, step: Minutes) -> u32 {
    (even.abs_diff(odd) * step).saturating_sub(tolerance) / step.max(1)
}

/// Indicateurs de qualité d'un planning.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityMetrics {
    /// Heures placées et restantes sur le cycle (classes), en minutes.
    pub placed_minutes: Minutes,
    pub remaining_minutes: Minutes,
    pub class_gaps: GapStats,
    pub teacher_gaps: GapStats,
    pub class_amplitude: AmplitudeStats,
    pub teacher_amplitude: AmplitudeStats,
    /// Journées étalées (classes et professeurs) et étalement total en minutes.
    pub spread_days: u32,
    pub spread_minutes: Minutes,
    /// Écart total à une répartition équilibrée entre les jours (classes), en minutes.
    pub day_imbalance_minutes: Minutes,
    /// Écart total paire / impaire (classes), en minutes.
    pub week_imbalance_minutes: Minutes,
    /// Séances supplémentaires d'une même matière le même jour.
    pub same_day_repeats: u32,
    /// Séances de plus que le minimum nécessaire (fractionnements).
    pub extra_sessions: u32,
    /// Séances placées hors de la salle attitrée (compatible) de leur professeur
    /// (mode avec salles ; salles imposées exclues).
    #[serde(default)]
    pub home_room_misses: u32,
    /// Score pondéré des préférences (plus bas = meilleur).
    pub score: u64,
    pub parts: ScoreParts,
}

fn amplitude(spans: &[Minutes]) -> AmplitudeStats {
    let days = spans.len() as u32;
    let total: Minutes = spans.iter().sum();
    AmplitudeStats {
        days,
        total_minutes: total,
        average_minutes: total.checked_div(days).unwrap_or(0),
        max_minutes: spans.iter().copied().max().unwrap_or(0),
    }
}

/// Calcule les indicateurs et le score pondéré d'un projet (poids du projet).
pub fn quality(project: &Project) -> QualityMetrics {
    quality_with(project, &project.settings.preferences.weights)
}

/// Score limité aux classes (mode « classes seules » : professeurs ignorés).
pub fn quality_classes(project: &Project) -> QualityMetrics {
    quality_impl(project, &project.settings.preferences.weights, false)
}

/// Calcule les indicateurs avec des poids donnés.
pub fn quality_with(project: &Project, w: &PreferenceWeights) -> QualityMetrics {
    quality_impl(project, w, true)
}

fn quality_impl(project: &Project, w: &PreferenceWeights, include_teachers: bool) -> QualityMetrics {
    let s = &project.settings;
    let step = s.grid_step.max(1);
    let geoms = day_geoms(s);
    let nd = geoms.len();
    let day_index = |d: u8| geoms.iter().position(|g| g.0 == d);
    let caps: Vec<u32> = geoms.iter().map(|g| g.1.open.count_ones()).collect();
    let class_lunch = (s.lunch.min_duration / step).max(1);
    let teacher_lunch = (s.teacher_lunch.min_duration / step).max(1);

    let mut m = QualityMetrics::default();
    let mut parts = ScoreParts::default();
    let mut class_spans = vec![];
    let mut teacher_spans = vec![];

    // Masques des professeurs : chaque cours compte une seule fois, même s'il réunit
    // des élèves de plusieurs classes.
    let mut tmask: BTreeMap<u32, [Vec<u128>; 2]> = BTreeMap::new();
    if include_teachers {
        for l in &project.lessons {
            let Some(di) = day_index(l.day) else { continue };
            let Some(t) = project.lesson_teacher(l).filter(|t| project.teacher(*t).is_some()) else { continue };
            let mask = bits(l.start / step, l.end() / step);
            for wk in Week::ALL {
                if l.weeks.includes(wk) {
                    tmask.entry(t).or_insert_with(|| [vec![0u128; nd], vec![0u128; nd]])[wk.index()][di] |= mask;
                }
            }
        }
    }
    // V2.3 : trous, amplitudes, répartition et équilibre sont calculés pour chaque
    // population élémentaire, sur les cours qu'elle suit réellement (classe entière et
    // groupes). Une classe non découpée est une population : résultat identique à la V2.2.
    let mut pop_lessons: BTreeMap<u32, Vec<&Lesson>> = BTreeMap::new();
    for l in &project.lessons {
        for pop in project.lesson_pops(l) {
            pop_lessons.entry(pop).or_default().push(l);
        }
    }
    for pop in project.all_pops() {
        let lessons: &[&Lesson] = pop_lessons.get(&pop).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut cmask = [vec![0u128; nd], vec![0u128; nd]];
        let mut subj: [Vec<BTreeMap<u32, u32>>; 2] = [vec![BTreeMap::new(); nd], vec![BTreeMap::new(); nd]];
        for l in lessons {
            let Some(di) = day_index(l.day) else { continue };
            let mask = bits(l.start / step, l.end() / step);
            for wk in Week::ALL {
                if l.weeks.includes(wk) {
                    cmask[wk.index()][di] |= mask;
                    *subj[wk.index()][di].entry(l.subject_id).or_default() += 1;
                }
            }
        }
        let mut week_load = [0u32; 2];
        for wi in 0..2 {
            let mut loads = vec![0u32; nd];
            for di in 0..nd {
                let st = day_stats(cmask[wi][di], &geoms[di].1, class_lunch);
                let repeats: u32 = subj[wi][di].values().map(|&n| n.saturating_sub(1)).sum();
                loads[di] = st.busy;
                if st.busy > 0 {
                    class_spans.push(st.span * step);
                }
                m.class_gaps.count += st.gap_count;
                m.class_gaps.minutes += st.gap_slots * step;
                let sp = spread_slots(&st, step);
                if sp > 0 {
                    m.spread_days += 1;
                    m.spread_minutes += sp * step;
                }
                m.same_day_repeats += repeats;
                parts.class_gaps += w.class_gaps as u64 * st.gap_slots as u64;
                parts.spread_days += w.spread_days as u64 * sp as u64;
                parts.subject_spread += w.subject_spread as u64 * repeats as u64;
            }
            week_load[wi] = loads.iter().sum();
            let dev = balance_slots(&loads, &caps);
            m.day_imbalance_minutes += dev * step;
            parts.day_balance += w.day_balance as u64 * dev as u64;
        }
        m.week_imbalance_minutes += week_load[0].abs_diff(week_load[1]) * step;
        parts.week_balance +=
            w.week_balance as u64 * week_excess_slots(week_load[0], week_load[1], s.preferences.week_balance_tolerance, step) as u64;
    }
    // Volumes et fractionnements, par enseignement (classe entière ou groupe).
    let mut by_teaching: BTreeMap<TeachingRef, Vec<&Lesson>> = BTreeMap::new();
    for l in &project.lessons {
        by_teaching.entry(l.teaching()).or_default().push(l);
    }
    let mut teachings = project.teachings();
    for t in by_teaching.keys() {
        if !teachings.contains(t) {
            teachings.push(*t);
        }
    }
    for t in teachings {
        let Some(subject) = project.subject(t.subject_id) else { continue };
        let expected = 2 * project.teaching_weekly(t.audience, t.subject_id);
        let mine: &[&Lesson] = by_teaching.get(&t).map(|v| v.as_slice()).unwrap_or(&[]);
        let placed: Minutes = mine.iter().map(|l| l.duration * l.weeks.multiplicity()).sum();
        m.placed_minutes += placed.min(expected);
        m.remaining_minutes += expected.saturating_sub(placed);
        let sessions: u32 = mine.iter().map(|l| l.weeks.multiplicity()).sum();
        let extra = extra_sessions(subject, placed, sessions, step);
        m.extra_sessions += extra;
        parts.splits += w.splits as u64 * extra as u64;
    }
    for masks in tmask.values() {
        for wk in masks {
            for (di, &mask) in wk.iter().enumerate() {
                let st = day_stats(mask, &geoms[di].1, teacher_lunch);
                if st.busy > 0 {
                    teacher_spans.push(st.span * step);
                }
                m.teacher_gaps.count += st.gap_count;
                m.teacher_gaps.minutes += st.gap_slots * step;
                let sp = spread_slots(&st, step);
                if sp > 0 {
                    m.spread_days += 1;
                    m.spread_minutes += sp * step;
                }
                parts.teacher_gaps += w.teacher_gaps as u64 * st.gap_slots as u64;
                parts.spread_days += w.spread_days as u64 * sp as u64;
            }
        }
    }
    if s.rooms.enabled {
        for l in &project.lessons {
            if is_home_room_miss(project, l) {
                m.home_room_misses += 1;
                parts.home_room += w.home_room as u64;
            }
        }
    }
    m.class_amplitude = amplitude(&class_spans);
    m.teacher_amplitude = amplitude(&teacher_spans);
    m.score = parts.class_gaps
        + parts.teacher_gaps
        + parts.spread_days
        + parts.day_balance
        + parts.subject_spread
        + parts.splits
        + parts.week_balance
        + parts.home_room;
    m.parts = parts;
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geom() -> DayGeom {
        // Journée 08h00–17h00 au pas de 30 min, fenêtre déjeuner 11h00–13h30.
        DayGeom { open: bits(16, 34), window: bits(22, 27) }
    }

    #[test]
    fn trou_simple_et_pause_exclue() {
        // 08h–10h, 11h–12h, 13h30–15h : trou 10h–11h (1h) ; 12h–13h30 = pause (90 min).
        let m = bits(16, 20) | bits(22, 24) | bits(27, 30);
        let st = day_stats(m, &geom(), 3);
        assert_eq!(st.gap_slots, 2);
        assert_eq!(st.gap_count, 1);
        assert_eq!(st.span, 14);
        assert_eq!(st.busy, 9);
    }

    #[test]
    fn creneaux_fermes_non_comptes() {
        let mut g = geom();
        g.open &= !bits(28, 30); // 14h–15h fermé
        let m = bits(16, 22) | bits(27, 28) | bits(30, 32);
        let st = day_stats(m, &g, 3);
        assert_eq!(st.gap_slots, 0, "la fermeture n'est pas un trou");
        assert_eq!(st.gap_count, 0);
    }

    #[test]
    fn journee_sans_cours_sans_amplitude() {
        assert_eq!(day_stats(0, &geom(), 3), DayStats::default());
    }

    #[test]
    fn etalement_et_equilibre() {
        // 1h le matin et 1h l'après-midi : 2h de cours sur 7h d'amplitude.
        let st = day_stats(bits(16, 18) | bits(28, 30), &geom(), 3);
        assert_eq!(spread_slots(&st, 30), st.span - 4);
        assert_eq!(balance_slots(&[4, 4, 2], &[8, 8, 4]), 0);
        assert_eq!(balance_slots(&[8, 0, 2], &[8, 8, 4]), 8);
    }
}
