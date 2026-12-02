//! Phase d'amélioration d'une solution **complète** (recherche locale).
//!
//! Point de départ : une solution complète valide d'une composante (classes résolues
//! ensemble). Les cours générés (jamais les cours verrouillés ni ceux des autres classes)
//! sont déplacés ou échangés tant que le score pondéré des préférences
//! ([`crate::metrics`]) diminue, par recuit simulé à graine fixe :
//!
//! - **déplacement** d'une séance vers un autre créneau autorisé (même durée ; une séance
//!   d'une seule semaine peut passer de paire à impaire et inversement : le volume du
//!   cycle est inchangé) ;
//! - **échange** de deux séances de même durée et même occurrence d'un même public ;
//! - **fusion** de deux séances d'un même enseignement.
//!
//! V2.3 : les cours d'une séance alignée forment un **bloc** déplacé d'un seul tenant
//! (jamais échangé ni fusionné) ; l'alignement est donc toujours conservé. Trous,
//! répartition et équilibre sont évalués par population élémentaire, les fractionnements
//! par enseignement, comme dans [`crate::metrics`].
//!
//! Chaque mouvement est d'abord vérifié contre les contraintes obligatoires (créneaux
//! ouverts, fins imposées, chevauchements, pause déjeuner, disponibilités et
//! chevauchements des professeurs, pause des professeurs si activée) : l'état courant
//! reste toujours une solution complète valide. La **meilleure** solution rencontrée est
//! conservée ; elle n'est jamais moins bonne que la solution de départ. Le résultat est
//! ensuite revérifié par le validateur indépendant dans [`crate::generator`].
//!
//! Le score calculé ici est exactement celui de [`crate::metrics::quality`] restreint aux
//! classes de la composante et à leurs professeurs (mêmes fonctions par journée).

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::generator::GenerationControl;
use crate::metrics::{balance_slots, bits, class_day_score, day_geoms, day_stats, teacher_day_score, week_excess_slots, DayGeom};
use crate::model::*;
use crate::time::Minutes;

/// Cours proposé par la recherche (avant création de l'objet `Lesson`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlacedLesson {
    /// Classe de rattachement (première classe du public).
    pub class_id: u32,
    pub group_id: Option<u32>,
    pub subject_id: u32,
    pub day: u8,
    pub start: Minutes,
    pub duration: Minutes,
    pub weeks: WeekPattern,
    pub room_id: Option<u32>,
    /// Cours existant replacé (identité conservée).
    pub origin: Option<u32>,
    pub align_id: Option<u32>,
}

/// Raison de fin de l'amélioration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptStop {
    /// Budget d'itérations épuisé (fin normale, reproductible).
    Budget,
    /// Limite de temps atteinte avant la fin du budget.
    TimeLimit,
    /// Génération annulée.
    Cancelled,
    /// Rien à améliorer (score nul ou aucune séance déplaçable).
    Nothing,
}

impl OptStop {
    /// Raison la plus significative entre deux composantes.
    pub fn max_with(self, other: OptStop) -> OptStop {
        let rank = |s: OptStop| match s {
            OptStop::Nothing => 0,
            OptStop::Budget => 1,
            OptStop::TimeLimit => 2,
            OptStop::Cancelled => 3,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

pub(crate) struct OptOutput {
    pub placed: Vec<PlacedLesson>,
    pub initial: u64,
    pub best: u64,
    pub iterations: u64,
    pub improvements: u64,
    pub stop: OptStop,
}

struct Mv {
    active: bool,
    /// Populations élémentaires (indices) du public du cours.
    pops: std::rc::Rc<Vec<usize>>,
    /// Enseignement (indice) : fractionnements.
    teaching: usize,
    /// Public (indice) : échanges.
    audience: usize,
    /// Règle particulière de l'enseignement (créneaux, horaire fixé, semaines).
    rule: Option<std::rc::Rc<TeachingRule>>,
    /// Bloc de séance alignée (déplacé d'un seul tenant).
    bundle: Option<usize>,
    subj: usize,
    teacher: Option<usize>,
    /// Salle (indice) et salles compatibles (mode avec salles, ou salle imposée seule).
    room: Option<usize>,
    rooms: std::rc::Rc<Vec<usize>>,
    /// Cours existant replacé (identité conservée) ; position verrouillée : non déplaçable.
    origin: Option<u32>,
    pos_fixed: bool,
    /// Salle attitrée (compatible) du professeur : préférence pénalisée si non obtenue.
    home: Option<usize>,
    dur: u32,
    di: usize,
    start: u32,
    weeks: WeekPattern,
}

#[derive(Clone, Copy)]
struct Lunch {
    window: u128,
    min_slots: u32,
}

impl Lunch {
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

fn wk(p: WeekPattern) -> &'static [usize] {
    match p {
        WeekPattern::Both => &[0, 1],
        WeekPattern::Even => &[0],
        WeekPattern::Odd => &[1],
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    /// Journée d'une population élémentaire (population, semaine, jour).
    ClassDay(usize, usize, usize),
    TeacherDay(usize, usize, usize),
    ClassWeek(usize, usize),
    /// Fractionnements d'un enseignement (public, matière) sur le cycle.
    ClassSubject(usize),
    /// Équilibre paire / impaire d'une population.
    ClassBalance(usize),
    /// Séance hors de la salle attitrée de son professeur.
    HomeRoom(usize),
}

struct State<'a> {
    w: &'a PreferenceWeights,
    step: Minutes,
    nd: usize,
    ns: usize,
    geoms: Vec<DayGeom>,
    caps: Vec<u32>,
    week_tolerance: Minutes,
    class_lunch_min: u32,
    teacher_lunch_min: u32,
    lunch: Lunch,
    tlunch: Option<Lunch>,
    with_teachers: bool,
    track_teachers: bool,
    rooms_on: bool,
    rocc: Vec<[Vec<u128>; 2]>,
    ravail: Vec<[Vec<u128>; 2]>,
    cocc: Vec<[Vec<u128>; 2]>,
    tocc: Vec<[Vec<u128>; 2]>,
    tavail: Vec<[Vec<u128>; 2]>,
    subj: Vec<u8>,
    /// Séances sur le cycle par enseignement et minimum nécessaire.
    sess: Vec<u32>,
    min_sess: Vec<Option<u32>>,
    lessons: Vec<Mv>,
    cache: HashMap<Key, u64>,
    total: u64,
}

impl State<'_> {
    fn sidx(&self, c: usize, w: usize, d: usize, s: usize) -> usize {
        ((c * 2 + w) * self.nd + d) * self.ns + s
    }

    fn eval(&self, k: Key) -> u64 {
        match k {
            Key::ClassDay(c, w, d) => {
                let st = day_stats(self.cocc[c][w][d], &self.geoms[d], self.class_lunch_min);
                let base = self.sidx(c, w, d, 0);
                let repeats: u32 = self.subj[base..base + self.ns].iter().map(|&n| (n as u32).saturating_sub(1)).sum();
                class_day_score(&st, repeats, self.step, self.w)
            }
            Key::TeacherDay(t, w, d) => {
                let st = day_stats(self.tocc[t][w][d], &self.geoms[d], self.teacher_lunch_min);
                teacher_day_score(&st, self.step, self.w)
            }
            Key::ClassWeek(c, w) => {
                let loads: Vec<u32> = (0..self.nd).map(|d| self.cocc[c][w][d].count_ones()).collect();
                self.w.day_balance as u64 * balance_slots(&loads, &self.caps) as u64
            }
            Key::ClassBalance(c) => {
                let load = |w: usize| -> u32 { (0..self.nd).map(|d| self.cocc[c][w][d].count_ones()).sum() };
                self.w.week_balance as u64 * week_excess_slots(load(0), load(1), self.week_tolerance, self.step) as u64
            }
            Key::HomeRoom(i) => {
                let l = &self.lessons[i];
                if l.active && l.home.is_some() && l.room != l.home {
                    self.w.home_room as u64
                } else {
                    0
                }
            }
            Key::ClassSubject(t) => match self.min_sess[t] {
                Some(min) => self.w.splits as u64 * self.sess[t].saturating_sub(min) as u64,
                None => 0,
            },
        }
    }

    fn keys_of(&self, i: usize, out: &mut Vec<Key>) {
        let l = &self.lessons[i];
        if !l.active {
            return;
        }
        out.push(Key::ClassSubject(l.teaching));
        if l.home.is_some() {
            out.push(Key::HomeRoom(i));
        }
        for &p in l.pops.iter() {
            out.push(Key::ClassBalance(p));
        }
        for &w in wk(l.weeks) {
            for &p in l.pops.iter() {
                out.push(Key::ClassDay(p, w, l.di));
                out.push(Key::ClassWeek(p, w));
            }
            if self.track_teachers {
                if let Some(t) = l.teacher {
                    out.push(Key::TeacherDay(t, w, l.di));
                }
            }
        }
    }

    fn mask(&self, i: usize) -> u128 {
        let l = &self.lessons[i];
        bits(l.start, l.start + l.dur)
    }

    fn put(&mut self, i: usize, on: bool) {
        if !self.lessons[i].active {
            return;
        }
        let m = self.mask(i);
        let (pops, s, t, d, weeks, k) = {
            let l = &self.lessons[i];
            (l.pops.clone(), l.subj, l.teacher, l.di, l.weeks, l.teaching)
        };
        if on {
            self.sess[k] += weeks.multiplicity();
        } else {
            self.sess[k] -= weeks.multiplicity();
        }
        if let Some(r) = self.lessons[i].room {
            for &w in wk(weeks) {
                if on {
                    self.rocc[r][w][d] |= m;
                } else {
                    self.rocc[r][w][d] &= !m;
                }
            }
        }
        for &w in wk(weeks) {
            for &c in pops.iter() {
                let si = self.sidx(c, w, d, s);
                if on {
                    self.cocc[c][w][d] |= m;
                    self.subj[si] += 1;
                } else {
                    self.cocc[c][w][d] &= !m;
                    self.subj[si] -= 1;
                }
            }
            if let Some(t) = t {
                if on {
                    self.tocc[t][w][d] |= m;
                } else {
                    self.tocc[t][w][d] &= !m;
                }
            }
        }
    }

    /// La séance `i` (retirée) peut-elle être placée à sa position actuelle ? En mode avec
    /// salles, choisit aussi sa salle (l'actuelle si elle reste libre).
    fn fits(&mut self, i: usize) -> bool {
        if !self.fits_position(i) {
            return false;
        }
        if !self.rooms_on || (self.lessons[i].rooms.is_empty() && self.lessons[i].room.is_none()) {
            return true;
        }
        let (weeks, di, m) = (self.lessons[i].weeks, self.lessons[i].di, self.mask(i));
        let free = |st: &State, r: usize| wk(weeks).iter().all(|&w| st.rocc[r][w][di] & m == 0 && m & !st.ravail[r][w][di] == 0);
        // Salle attitrée d'abord si libre, puis la salle actuelle, puis la première libre.
        let home = self.lessons[i].home.filter(|r| free(self, *r));
        let cur = self.lessons[i].room.filter(|r| self.lessons[i].rooms.contains(r) && free(self, *r));
        let pick = home.or(cur).or_else(|| self.lessons[i].rooms.iter().copied().find(|&r| free(self, r)));
        match pick {
            Some(r) => {
                self.lessons[i].room = Some(r);
                true
            }
            None => false,
        }
    }

    fn fits_position(&self, i: usize) -> bool {
        let l = &self.lessons[i];
        let m = self.mask(i);
        for &w in wk(l.weeks) {
            for &c in l.pops.iter() {
                let cm = self.cocc[c][w][l.di];
                if cm & m != 0 || !self.lunch.ok(cm | m) {
                    return false;
                }
            }
            if self.with_teachers {
                if let Some(t) = l.teacher {
                    let tm = self.tocc[t][w][l.di];
                    if tm & m != 0 || m & !self.tavail[t][w][l.di] != 0 {
                        return false;
                    }
                    if let Some(tl) = &self.tlunch {
                        if !tl.ok(tm | m) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Paramètres de l'amélioration d'une composante.
pub(crate) struct OptRequest<'a> {
    pub project: &'a Project,
    pub comp: &'a [u32],
    /// Cours conservés (verrouillés et autres classes).
    pub fixed: &'a [&'a Lesson],
    pub placed: Vec<PlacedLesson>,
    pub with_teachers: bool,
    pub deadline: Instant,
    pub ctrl: &'a GenerationControl,
    pub seed: u64,
    /// Itérations par séance déplaçable.
    pub effort: u64,
}

/// Améliore une solution complète d'une composante.
pub(crate) fn optimize(req: OptRequest) -> OptOutput {
    let p = req.project;
    let s = &p.settings;
    let w = &s.preferences.weights;
    let step = s.grid_step.max(1);
    let days = day_geoms(s);
    let nd = days.len();
    let day_index = |d: u8| days.iter().position(|g| g.0 == d);
    let geoms: Vec<DayGeom> = days.iter().map(|g| g.1).collect();
    let caps: Vec<u32> = geoms.iter().map(|g| g.open.count_ones()).collect();
    // Populations de la composante (V2.3 ; une classe non découpée = une population).
    let pop_ids: Vec<u32> = req.comp.iter().flat_map(|&c| p.class_pops(c)).collect();
    let pop_idx: HashMap<u32, usize> = pop_ids.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let pops_of = |a: Audience| -> Vec<usize> { p.audience_pops(a).iter().filter_map(|k| pop_idx.get(k).copied()).collect() };
    let subj_idx: HashMap<u32, usize> = p.subjects.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let ns = p.subjects.len().max(1);
    let np = pop_ids.len();
    let unchanged = |stop| OptOutput { initial: 0, best: 0, iterations: 0, improvements: 0, stop, placed: req.placed.clone() };
    // Professeurs suivis : ceux des enseignements de la composante (mode avec professeurs).
    let teacher_ids: Vec<u32> = if req.with_teachers {
        let mut v = vec![];
        for t in p.teachings_of_classes(req.comp) {
            if let Some(tid) = p.teaching_teacher(t.audience, t.subject_id).filter(|tid| p.teacher(*tid).is_some()) {
                if !v.contains(&tid) {
                    v.push(tid);
                }
            }
        }
        v
    } else {
        vec![]
    };
    let tidx: HashMap<u32, usize> = teacher_ids.iter().enumerate().map(|(i, &t)| (t, i)).collect();
    // Enseignements suivis (fractionnements) et publics (échanges).
    let mut teachings: Vec<TeachingRef> = vec![];
    let mut audiences: Vec<Audience> = vec![];
    let teaching_of = |t: TeachingRef, teachings: &mut Vec<TeachingRef>| -> usize {
        match teachings.iter().position(|x| *x == t) {
            Some(i) => i,
            None => {
                teachings.push(t);
                teachings.len() - 1
            }
        }
    };
    let empty = || [vec![0u128; nd], vec![0u128; nd]];
    let rooms_on = s.rooms.enabled || req.placed.iter().any(|x| x.origin.and_then(|o| p.lesson(o)).is_some_and(|l| l.room_fixed));
    let room_ids: Vec<u32> = if rooms_on { p.rooms.iter().filter(|r| r.active).map(|r| r.id).collect() } else { vec![] };
    let mut room_lists: HashMap<(Audience, usize), std::rc::Rc<Vec<usize>>> = HashMap::new();
    let window = bits(s.lunch.window_start / step, s.lunch.window_end / step);
    let mut st = State {
        w,
        step,
        nd,
        ns,
        caps,
        week_tolerance: s.preferences.week_balance_tolerance,
        class_lunch_min: (s.lunch.min_duration / step).max(1),
        teacher_lunch_min: (s.teacher_lunch.min_duration / step).max(1),
        lunch: Lunch { window, min_slots: (s.lunch.min_duration / step).max(1) },
        tlunch: (req.with_teachers && s.teacher_lunch.enabled)
            .then(|| Lunch { window, min_slots: (s.teacher_lunch.min_duration / step).max(1) }),
        with_teachers: req.with_teachers,
        track_teachers: req.with_teachers,
        rooms_on,
        rocc: room_ids.iter().map(|_| empty()).collect(),
        ravail: room_ids
            .iter()
            .map(|&rid| {
                let r = p.room(rid).expect("salle");
                let mut a = empty();
                for wv in Week::ALL {
                    for (di, (day, g)) in days.iter().enumerate() {
                        let mut m = g.open;
                        for sp in r.unavailable(wv).iter().filter(|sp| sp.day == *day) {
                            m &= !(1u128 << (sp.start / step));
                        }
                        a[wv.index()][di] = m;
                    }
                }
                a
            })
            .collect(),
        cocc: (0..np).map(|_| empty()).collect(),
        tocc: teacher_ids.iter().map(|_| empty()).collect(),
        tavail: teacher_ids
            .iter()
            .map(|&tid| {
                let t = p.teacher(tid).expect("professeur");
                let mut a = empty();
                for wv in Week::ALL {
                    for (di, (day, g)) in days.iter().enumerate() {
                        let mut m = g.open;
                        for sp in t.unavailable(wv).iter().filter(|sp| sp.day == *day) {
                            m &= !(1u128 << (sp.start / step));
                        }
                        a[wv.index()][di] = m;
                    }
                }
                a
            })
            .collect(),
        geoms,
        subj: vec![0; np * 2 * nd * ns],
        sess: vec![],
        min_sess: vec![],
        lessons: vec![],
        cache: HashMap::new(),
        total: 0,
    };
    // Cours conservés : populations de la composante, professeurs suivis, salles.
    let mut fixed_minutes: HashMap<usize, Minutes> = HashMap::new();
    let mut fixed_sess: HashMap<usize, u32> = HashMap::new();
    for l in req.fixed {
        let Some(di) = day_index(l.day) else { continue };
        let m = bits(l.start / step, l.end() / step);
        let pops = pops_of(l.audience());
        let sx = subj_idx.get(&l.subject_id).copied();
        let ti = p.lesson_teacher(l).and_then(|t| tidx.get(&t).copied());
        if !pops.is_empty() {
            let k = teaching_of(l.teaching(), &mut teachings);
            *fixed_sess.entry(k).or_default() += l.weeks.multiplicity();
            *fixed_minutes.entry(k).or_default() += l.duration * l.weeks.multiplicity();
        }
        for &wv in wk(l.weeks) {
            if let Some(sx) = sx {
                for &c in &pops {
                    st.cocc[c][wv][di] |= m;
                    let k = st.sidx(c, wv, di, sx);
                    st.subj[k] += 1;
                }
            }
            if let Some(t) = ti {
                st.tocc[t][wv][di] |= m;
            }
            if let Some(r) = l.room_id.and_then(|r| room_ids.iter().position(|&x| x == r)) {
                st.rocc[r][wv][di] |= m;
            }
        }
    }
    // Positions autorisées pour chaque (matière, durée autorisée).
    let mut cands: HashMap<(usize, u32), Vec<(usize, u32)>> = HashMap::new();
    for (sx, subject) in p.subjects.iter().enumerate() {
        for r in subject.enabled_rules() {
            let dur = r.minutes / step;
            if dur == 0 {
                continue;
            }
            let mut v = vec![];
            for (dj, g) in st.geoms.iter().enumerate() {
                let mut t = 0u32;
                while t + dur <= 128 && (t + dur) * step <= 24 * 60 {
                    let m = bits(t, t + dur);
                    if g.open & m == m && r.allows_end((t + dur) * step) {
                        v.push((dj, t));
                    }
                    t += 1;
                }
            }
            cands.insert((sx, dur), v);
        }
    }
    // Durées des matières (une fusion ne peut créer qu'une durée autorisée de la matière).
    let subject_durs: std::collections::HashSet<(usize, u32)> = cands.keys().copied().collect();
    // Durées propres à des enseignements (règles particulières) : positions ouvertes,
    // filtrées ensuite par la règle de chaque cours.
    for r in &p.teaching_rules {
        let Some(&sx) = subj_idx.get(&r.teaching.subject_id) else { continue };
        for &d in &r.sessions {
            let dur = d / step;
            if dur == 0 || cands.contains_key(&(sx, dur)) {
                continue;
            }
            let rule = p.subjects[sx].rule(d);
            let mut v = vec![];
            for (dj, g) in st.geoms.iter().enumerate() {
                let mut t = 0u32;
                while t + dur <= 128 && (t + dur) * step <= 24 * 60 {
                    let m = bits(t, t + dur);
                    if g.open & m == m && rule.is_none_or(|x| x.allows_end((t + dur) * step)) {
                        v.push((dj, t));
                    }
                    t += 1;
                }
            }
            cands.insert((sx, dur), v);
        }
    }
    let rules: HashMap<TeachingRef, std::rc::Rc<TeachingRule>> =
        p.teaching_rules.iter().map(|r| (r.teaching, std::rc::Rc::new(r.clone()))).collect();
    let cand_set: std::collections::HashSet<(usize, u32, usize, u32)> =
        cands.iter().flat_map(|(&(sx, dur), v)| v.iter().map(move |&(d, t)| (sx, dur, d, t))).collect();
    // Blocs de séances alignées : (alignement, jour, début, durée, occurrence).
    let mut bundle_keys: Vec<(u32, u8, Minutes, Minutes, WeekPattern)> = vec![];
    for pl in &req.placed {
        let a = pl.audience();
        let (Some(di), Some(&sx)) = (day_index(pl.day), subj_idx.get(&pl.subject_id)) else {
            // Jour fermé ou matière inconnue : rien n'est modifié.
            return unchanged(OptStop::Nothing);
        };
        let pops = pops_of(a);
        if pops.is_empty() {
            return unchanged(OptStop::Nothing);
        }
        let teacher = p.teaching_teacher(a, pl.subject_id).and_then(|t| tidx.get(&t).copied());
        let rooms = if !s.rooms.enabled {
            std::rc::Rc::new(vec![])
        } else {
            room_lists
                .entry((a, sx))
                .or_insert_with(|| {
                    let subject = p.subject(pl.subject_id).expect("matière");
                    let mut v: Vec<&Room> = p.fitting_rooms(a, pl.subject_id);
                    v.sort_by_key(|r| {
                        (subject.room_kinds.is_empty() && r.kind != RoomKind::Ordinary, r.capacity.unwrap_or(u32::MAX), r.id)
                    });
                    std::rc::Rc::new(v.iter().filter_map(|r| room_ids.iter().position(|&x| x == r.id)).collect())
                })
                .clone()
        };
        let room = pl.room_id.and_then(|r| room_ids.iter().position(|&x| x == r));
        let orig = pl.origin.and_then(|o| p.lesson(o));
        // Salle imposée : seule cette salle ; position verrouillée : non déplaçable.
        let rooms = if orig.is_some_and(|l| l.room_fixed) { std::rc::Rc::new(room.into_iter().collect()) } else { rooms };
        let pos_fixed = orig.is_some_and(|l| l.locked);
        let home = if s.rooms.enabled && !orig.is_some_and(|l| l.room_fixed) {
            p.home_room_for_audience(a, pl.subject_id).and_then(|h| room_ids.iter().position(|&x| x == h)).filter(|h| rooms.contains(h))
        } else {
            None
        };
        let bundle = pl.align_id.map(|aid| {
            let key = (aid, pl.day, pl.start, pl.duration, pl.weeks);
            match bundle_keys.iter().position(|k| *k == key) {
                Some(b) => b,
                None => {
                    bundle_keys.push(key);
                    bundle_keys.len() - 1
                }
            }
        });
        let audience = match audiences.iter().position(|x| *x == a) {
            Some(i) => i,
            None => {
                audiences.push(a);
                audiences.len() - 1
            }
        };
        st.lessons.push(Mv {
            origin: pl.origin,
            pos_fixed,
            home,
            active: true,
            pops: std::rc::Rc::new(pops),
            teaching: teaching_of(TeachingRef { audience: a, subject_id: pl.subject_id }, &mut teachings),
            audience,
            bundle,
            rule: rules.get(&TeachingRef { audience: a, subject_id: pl.subject_id }).cloned(),
            subj: sx,
            teacher,
            room,
            rooms,
            dur: pl.duration / step,
            di,
            start: pl.start / step,
            weeks: pl.weeks,
        });
    }
    let nt = teachings.len();
    st.sess = (0..nt).map(|k| fixed_sess.get(&k).copied().unwrap_or(0)).collect();
    st.min_sess = vec![None; nt];
    for i in 0..st.lessons.len() {
        st.put(i, true);
    }
    // Un bloc est fixe si l'un de ses cours l'est.
    let mut bundles: Vec<Vec<usize>> = vec![vec![]; bundle_keys.len()];
    for (i, l) in st.lessons.iter().enumerate() {
        if let Some(b) = l.bundle {
            bundles[b].push(i);
        }
    }
    for b in &bundles {
        if b.iter().any(|&i| st.lessons[i].pos_fixed) {
            for &i in b {
                st.lessons[i].pos_fixed = true;
            }
        }
    }
    // Minimum de séances par enseignement (volume placé constant pendant l'amélioration).
    for (k, t) in teachings.iter().enumerate() {
        let Some(subject) = p.subject(t.subject_id) else { continue };
        let placed: Minutes = fixed_minutes.get(&k).copied().unwrap_or(0)
            + st.lessons.iter().filter(|l| l.teaching == k).map(|l| l.dur * step * l.weeks.multiplicity()).sum::<Minutes>();
        if placed > 0 {
            st.min_sess[k] = crate::metrics::min_sessions(subject, placed, step);
        }
    }
    // Score initial (toutes les clés de la composante).
    let mut all_keys = vec![];
    for c in 0..np {
        all_keys.push(Key::ClassBalance(c));
        for wv in 0..2 {
            all_keys.push(Key::ClassWeek(c, wv));
            for d in 0..nd {
                all_keys.push(Key::ClassDay(c, wv, d));
            }
        }
    }
    for k in 0..nt {
        all_keys.push(Key::ClassSubject(k));
    }
    for (i, l) in st.lessons.iter().enumerate() {
        if l.home.is_some() {
            all_keys.push(Key::HomeRoom(i));
        }
    }
    if st.track_teachers {
        for t in 0..teacher_ids.len() {
            for wv in 0..2 {
                for d in 0..nd {
                    all_keys.push(Key::TeacherDay(t, wv, d));
                }
            }
        }
    }
    for k in all_keys {
        let v = st.eval(k);
        st.cache.insert(k, v);
        st.total += v;
    }
    let initial = st.total;
    // Séances d'un même public (échanges) et d'un même enseignement (fusions), hors blocs.
    let mut by_audience: Vec<Vec<usize>> = vec![vec![]; audiences.len()];
    let mut by_teaching: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, l) in st.lessons.iter().enumerate() {
        if l.bundle.is_none() {
            by_audience[l.audience].push(i);
            by_teaching.entry(l.teaching).or_default().push(i);
        }
    }
    type Pos = (bool, usize, u32, u32, WeekPattern);
    let snapshot = |st: &State| -> Vec<Pos> { st.lessons.iter().map(|l| (l.active, l.di, l.start, l.dur, l.weeks)).collect() };
    let restore = |st: &mut State, k: usize, pos: Pos| {
        let l = &mut st.lessons[k];
        (l.active, l.di, l.start, l.dur, l.weeks) = pos;
    };
    let pos_of = |st: &State, k: usize| -> Pos {
        let l = &st.lessons[k];
        (l.active, l.di, l.start, l.dur, l.weeks)
    };
    // Une position respecte-t-elle la règle particulière du cours ?
    let rule_ok = |st: &State, k: usize, pos: Pos| -> bool {
        match &st.lessons[k].rule {
            None => true,
            Some(r) => r.position_ok(days[pos.1].0, pos.2 * step, pos.3 * step) && r.pattern().is_none_or(|w| w == pos.4),
        }
    };
    let mut best_pos = snapshot(&st);
    let rooms_of = |st: &State| -> Vec<Option<usize>> { st.lessons.iter().map(|l| l.room).collect() };
    let mut best_rooms = rooms_of(&st);
    let mut best = st.total;
    let n = st.lessons.len();
    let budget = req.effort.saturating_mul(n as u64);
    let mut rng = Rng(req.seed | 1);
    let mut iterations = 0u64;
    let mut improvements = 0u64;
    let stop = if n == 0 || initial == 0 {
        OptStop::Nothing
    } else {
        let t0 = (w.class_gaps.max(w.teacher_gaps).max(w.subject_spread).max(1)) as f64 * 1.5;
        let t1 = 0.05f64;
        let mut keys: Vec<Key> = Vec::with_capacity(24);
        // Le refroidissement suit l'avancement du budget d'itérations ; si la limite de
        // temps est plus contraignante, il suit le temps écoulé (la meilleure solution
        // reste conservée dans tous les cas).
        let started = Instant::now();
        let window = req.deadline.saturating_duration_since(started).as_secs_f64().max(1e-3);
        let mut time_frac = 0.0f64;
        loop {
            if iterations >= budget {
                break OptStop::Budget;
            }
            if iterations & 1023 == 0 {
                if req.ctrl.is_cancelled() {
                    break OptStop::Cancelled;
                }
                let now = Instant::now();
                if now >= req.deadline {
                    break OptStop::TimeLimit;
                }
                time_frac = now.duration_since(started).as_secs_f64() / window;
                req.ctrl.progress.nodes.fetch_add(1024, Ordering::Relaxed);
            }
            iterations += 1;
            let frac = (iterations as f64 / budget as f64).max(time_frac).min(1.0);
            let temp = t0 * (t1 / t0).powf(frac);
            let i = rng.below(n);
            if !st.lessons[i].active || st.lessons[i].pos_fixed {
                continue;
            }
            // Bloc aligné : déplacement de tous ses cours, ensemble.
            if let Some(b) = st.lessons[i].bundle {
                let members = bundles[b].clone();
                let (sx, dur, weeks) = (st.lessons[i].subj, st.lessons[i].dur, st.lessons[i].weeks);
                let Some(list) = cands.get(&(sx, dur)).filter(|l| !l.is_empty()) else {
                    continue;
                };
                let (d, s0) = list[rng.below(list.len())];
                if (d, s0) == (st.lessons[i].di, st.lessons[i].start)
                    || !members.iter().all(|&k| cand_set.contains(&(st.lessons[k].subj, dur, d, s0)))
                    || !members.iter().all(|&k| rule_ok(&st, k, (true, d, s0, dur, weeks)))
                {
                    continue;
                }
                keys.clear();
                for &k in &members {
                    st.keys_of(k, &mut keys);
                }
                let old: Vec<(Pos, Option<usize>)> = members.iter().map(|&k| (pos_of(&st, k), st.lessons[k].room)).collect();
                for &k in &members {
                    st.put(k, false);
                }
                let mut placed_ok: Vec<usize> = vec![];
                let mut ok = true;
                for &k in &members {
                    restore(&mut st, k, (true, d, s0, dur, weeks));
                    if st.fits(k) {
                        st.put(k, true);
                        placed_ok.push(k);
                    } else {
                        ok = false;
                        break;
                    }
                }
                let rollback = |st: &mut State, placed_ok: &[usize]| {
                    for &k in placed_ok {
                        st.put(k, false);
                    }
                    for (&k, (pos, room)) in members.iter().zip(&old) {
                        restore(st, k, *pos);
                        st.lessons[k].room = *room;
                        st.put(k, true);
                    }
                };
                if !ok {
                    rollback(&mut st, &placed_ok);
                    continue;
                }
                for &k in &members {
                    st.keys_of(k, &mut keys);
                }
                keys.sort_by_key(key_order);
                keys.dedup();
                let mut old_sum = 0u64;
                let mut new_vals: Vec<u64> = Vec::with_capacity(keys.len());
                for k in &keys {
                    old_sum += st.cache[k];
                    new_vals.push(st.eval(*k));
                }
                let delta = new_vals.iter().sum::<u64>() as i64 - old_sum as i64;
                if delta <= 0 || rng.unit() < (-(delta as f64) / temp).exp() {
                    for (k, v) in keys.iter().zip(new_vals) {
                        st.cache.insert(*k, v);
                    }
                    st.total = (st.total as i64 + delta) as u64;
                    if st.total < best {
                        best = st.total;
                        best_pos = snapshot(&st);
                        best_rooms = rooms_of(&st);
                        improvements += 1;
                    }
                } else {
                    rollback(&mut st, &placed_ok);
                }
                continue;
            }
            // Mouvement : 60 % déplacement, 30 % échange, 10 % fusion de deux séances.
            let kind = rng.below(10);
            let (aud, tk, sx, dur, weeks) = {
                let l = &st.lessons[i];
                (l.audience, l.teaching, l.subj, l.dur, l.weeks)
            };
            let partner = if kind < 6 {
                None
            } else if kind < 9 {
                let list = &by_audience[aud];
                let j = list[rng.below(list.len())];
                let b = &st.lessons[j];
                (j != i && b.active && !b.pos_fixed && b.dur == dur && b.weeks == weeks && b.subj != sx).then_some(j)
            } else {
                let list = &by_teaching[&tk];
                let j = list[rng.below(list.len())];
                let b = &st.lessons[j];
                (j != i
                    && b.active
                    && !b.pos_fixed
                    && b.origin.is_none()
                    && st.lessons[i].origin.is_none()
                    && b.weeks == weeks
                    && st.lessons[i].rule.is_none()
                    && b.rule.is_none()
                    && subject_durs.contains(&(sx, dur + b.dur)))
                .then_some(j)
            };
            let merge = kind >= 9;
            if kind >= 6 && partner.is_none() {
                continue;
            }
            keys.clear();
            st.keys_of(i, &mut keys);
            let old_i = pos_of(&st, i);
            let old_j = partner.map(|j| pos_of(&st, j));
            if let Some(j) = partner {
                st.keys_of(j, &mut keys);
            }
            // Nouvelle position de i (et de j pour un échange).
            let new_i: Pos = match (partner, merge) {
                (Some(_), false) => {
                    let pj = old_j.expect("partenaire");
                    (true, pj.1, pj.2, dur, weeks)
                }
                (Some(j), true) => {
                    let nd2 = dur + st.lessons[j].dur;
                    let list = &cands[&(sx, nd2)];
                    if list.is_empty() {
                        continue;
                    }
                    let (d, s0) = list[rng.below(list.len())];
                    (true, d, s0, nd2, weeks)
                }
                (None, _) => {
                    // Une séance d'une seule semaine peut changer de semaine (paire ↔
                    // impaire) : le volume du cycle est inchangé.
                    let Some(list) = cands.get(&(sx, dur)).filter(|l| !l.is_empty()) else {
                        continue;
                    };
                    let (d, s0) = list[rng.below(list.len())];
                    let flip = weeks != WeekPattern::Both && rng.below(4) == 0;
                    let nw = match (flip, weeks) {
                        (true, WeekPattern::Even) => WeekPattern::Odd,
                        (true, WeekPattern::Odd) => WeekPattern::Even,
                        _ => weeks,
                    };
                    if (d, s0, nw) == (old_i.1, old_i.2, old_i.4) {
                        continue;
                    }
                    (true, d, s0, dur, nw)
                }
            };
            // Règles particulières (créneaux autorisés, horaire fixé, semaines).
            if !rule_ok(&st, i, new_i) || partner.is_some_and(|j| !merge && !rule_ok(&st, j, (true, old_i.1, old_i.2, old_i.3, old_i.4))) {
                continue;
            }
            // Retrait, repositionnement, vérification des contraintes obligatoires.
            st.put(i, false);
            if let Some(j) = partner {
                st.put(j, false);
            }
            restore(&mut st, i, new_i);
            let (room_i, room_j) = (st.lessons[i].room, partner.map(|j| st.lessons[j].room));
            let mut ok = st.fits(i);
            if ok {
                st.put(i, true);
                if let Some(j) = partner {
                    if merge {
                        st.lessons[j].active = false;
                    } else {
                        restore(&mut st, j, (true, old_i.1, old_i.2, old_i.3, old_i.4));
                        ok = st.fits(j);
                        if ok {
                            st.put(j, true);
                        } else {
                            st.put(i, false);
                        }
                    }
                }
            }
            let undo = |st: &mut State| {
                restore(st, i, old_i);
                st.lessons[i].room = room_i;
                st.put(i, true);
                if let (Some(j), Some(pj)) = (partner, old_j) {
                    restore(st, j, pj);
                    st.lessons[j].room = room_j.flatten();
                    st.put(j, true);
                }
            };
            if !ok {
                undo(&mut st);
                continue;
            }
            st.keys_of(i, &mut keys);
            if let Some(j) = partner {
                st.keys_of(j, &mut keys);
            }
            keys.sort_by_key(key_order);
            keys.dedup();
            let mut old_sum = 0u64;
            let mut new_vals: Vec<u64> = Vec::with_capacity(keys.len());
            for k in &keys {
                old_sum += st.cache[k];
                new_vals.push(st.eval(*k));
            }
            let new_sum: u64 = new_vals.iter().sum();
            let delta = new_sum as i64 - old_sum as i64;
            let accept = delta <= 0 || rng.unit() < (-(delta as f64) / temp).exp();
            if accept {
                for (k, v) in keys.iter().zip(new_vals) {
                    st.cache.insert(*k, v);
                }
                st.total = (st.total as i64 + delta) as u64;
                if st.total < best {
                    best = st.total;
                    best_pos = snapshot(&st);
                    best_rooms = rooms_of(&st);
                    improvements += 1;
                }
            } else {
                st.put(i, false);
                if let Some(j) = partner {
                    st.put(j, false);
                }
                undo(&mut st);
            }
        }
    };
    let placed = req
        .placed
        .iter()
        .zip(best_pos)
        .zip(best_rooms)
        .filter(|((_, pos), _)| pos.0)
        .map(|((l, (_, di, start, dur, weeks)), room)| PlacedLesson {
            day: days[di].0,
            start: start * step,
            duration: dur * step,
            weeks,
            room_id: room.map(|r| room_ids[r]),
            ..l.clone()
        })
        .collect();
    OptOutput { placed, initial, best, iterations, improvements, stop }
}

fn key_order(k: &Key) -> (u8, usize, usize, usize) {
    match *k {
        Key::ClassDay(a, b, c) => (0, a, b, c),
        Key::TeacherDay(a, b, c) => (1, a, b, c),
        Key::ClassWeek(a, b) => (2, a, b, 0),
        Key::ClassSubject(a) => (3, a, 0, 0),
        Key::ClassBalance(a) => (4, a, 0, 0),
        Key::HomeRoom(a) => (5, a, 0, 0),
    }
}

impl PlacedLesson {
    pub(crate) fn audience(&self) -> Audience {
        match self.group_id {
            Some(g) => Audience::Group(g),
            None => Audience::Class(self.class_id),
        }
    }
}
