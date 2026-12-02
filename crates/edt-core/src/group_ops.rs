//! Opérations d'édition des populations, groupes, enseignements de groupe et alignements
//! (V2.3). Comme pour les cours, toute opération qui touche à l'emploi du temps passe par
//! le validateur : une nouvelle violation obligatoire entraîne un refus expliqué et le
//! projet reste inchangé.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::ops::{guarded, OpResult, Refusal};
use crate::time::{day_name, fmt_duration, fmt_range, fmt_time, Minutes};

fn not_found(what: &str) -> Refusal {
    Refusal::new(codes::INTROUVABLE, format!("{what} introuvable."))
}

fn check_headcount(n: Option<u32>) -> OpResult<()> {
    if n == Some(0) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "L'effectif doit être positif (laisser vide si inconnu)."));
    }
    Ok(())
}

fn unique_pop_name(project: &Project, class_id: u32, name: &str, except: &[u32]) -> OpResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom d'une population ne peut pas être vide."));
    }
    if project.populations.iter().any(|p| p.class_id == class_id && p.name == name && !except.contains(&p.id)) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Une population s'appelle déjà « {name} » dans cette classe.")));
    }
    Ok(name.to_string())
}

// ---------------------------------------------------------------- populations

/// Découpe une population (ou une classe non découpée, désignée par son identifiant) en
/// deux populations disjointes. Les groupes qui la contenaient contiennent désormais les
/// deux nouvelles populations (même ensemble d'élèves) ; aucun cours n'est modifié ni
/// supprimé. Les effectifs facultatifs doivent rester cohérents avec ceux qui sont connus.
pub fn split_population(project: &mut Project, key: u32, names: [String; 2], headcounts: [Option<u32>; 2]) -> OpResult<[u32; 2]> {
    check_headcount(headcounts[0])?;
    check_headcount(headcounts[1])?;
    let (class_id, parent, parent_count) = match project.population(key) {
        Some(p) => (p.class_id, Some(p.id), p.headcount),
        None => {
            let c = project.class(key).ok_or_else(|| not_found("Population"))?;
            if project.is_divided(c.id) {
                return Err(Refusal::new(
                    codes::SAISIE_INVALIDE,
                    format!("{} est déjà découpée : découpez l'une de ses populations.", c.name),
                ));
            }
            (c.id, None, c.headcount)
        }
    };
    if names[0].trim() == names[1].trim() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Les deux populations doivent avoir des noms différents."));
    }
    let except: Vec<u32> = parent.into_iter().collect();
    let n0 = unique_pop_name(project, class_id, &names[0], &except)?;
    let n1 = unique_pop_name(project, class_id, &names[1], &except)?;
    if let (Some(total), Some(a), Some(b)) = (parent_count, headcounts[0], headcounts[1]) {
        if a + b != total {
            return Err(Refusal::new(
                codes::EFFECTIF_INCOHERENT,
                format!("Effectifs incohérents : {a} + {b} ≠ {total} (effectif connu de l'ensemble découpé)."),
            ));
        }
    }
    guarded(project, |p| {
        let a = p.alloc_id();
        let b = p.alloc_id();
        let pos = match parent {
            Some(id) => p.populations.iter().position(|x| x.id == id).expect("vérifié"),
            None => p.populations.len(),
        };
        if let Some(id) = parent {
            p.populations.retain(|x| x.id != id);
            for g in p.groups.iter_mut() {
                if let Some(i) = g.population_ids.iter().position(|&k| k == id) {
                    g.population_ids.splice(i..=i, [a, b]);
                }
            }
        }
        p.populations.insert(pos.min(p.populations.len()), Population { id: b, class_id, name: n1, headcount: headcounts[1] });
        p.populations.insert(pos.min(p.populations.len()), Population { id: a, class_id, name: n0, headcount: headcounts[0] });
        Ok([a, b])
    })
}

/// Renomme une population et/ou fixe son effectif (`None` = inconnu).
pub fn update_population(project: &mut Project, id: u32, name: &str, headcount: Option<u32>) -> OpResult<()> {
    check_headcount(headcount)?;
    let class_id = project.population(id).ok_or_else(|| not_found("Population"))?.class_id;
    let name = unique_pop_name(project, class_id, name, &[id])?;
    guarded(project, |p| {
        let x = p.populations.iter_mut().find(|x| x.id == id).expect("vérifié");
        x.name = name;
        x.headcount = headcount;
        Ok(())
    })
}

/// Annule le découpage d'une classe (ses populations sont fusionnées). Refusé si un
/// groupe ne contient qu'une partie de la classe : il faudrait inventer sa composition.
pub fn undivide_class(project: &mut Project, class_id: u32) -> OpResult<()> {
    let class = project.class(class_id).cloned().ok_or_else(|| not_found("Classe"))?;
    let pops: Vec<u32> = project.populations.iter().filter(|p| p.class_id == class_id).map(|p| p.id).collect();
    if pops.is_empty() {
        return Ok(());
    }
    let partial: Vec<String> = project
        .groups
        .iter()
        .filter(|g| {
            let mine: Vec<u32> = project.expand_pops(&g.population_ids).into_iter().filter(|k| pops.contains(k)).collect();
            !mine.is_empty() && mine.len() < pops.len()
        })
        .map(|g| g.name.clone())
        .collect();
    if !partial.is_empty() {
        return Err(Refusal::new(
            codes::SAISIE_INVALIDE,
            format!(
                "{} ne peut pas être réunie : les groupes {} ne contiennent qu'une partie de ses élèves. Modifiez ou supprimez ces groupes d'abord.",
                class.name,
                partial.join(", ")
            ),
        ));
    }
    guarded(project, |p| {
        for g in p.groups.iter_mut() {
            if g.population_ids.iter().any(|k| pops.contains(k)) {
                g.population_ids.retain(|k| !pops.contains(k));
                g.population_ids.push(class_id);
            }
        }
        p.populations.retain(|x| x.class_id != class_id);
        Ok(())
    })
}

// ---------------------------------------------------------------- groupes

/// Données d'un groupe saisies dans l'interface (les enseignements sont modifiés à part).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupDraft {
    #[serde(default)]
    pub id: u32,
    pub name: String,
    pub short_name: String,
    /// Clés de population (population ou classe non découpée).
    pub population_ids: Vec<u32>,
}

fn check_group(project: &Project, d: &GroupDraft) -> OpResult<Vec<u32>> {
    let name = d.name.trim();
    let short = d.short_name.trim();
    if name.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le nom du groupe ne peut pas être vide."));
    }
    if short.is_empty() || short.chars().count() > 8 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Le libellé court du groupe doit comporter de 1 à 8 caractères."));
    }
    if project.groups.iter().any(|g| g.id != d.id && g.name == name) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Un groupe s'appelle déjà « {name} ».")));
    }
    if project.classes.iter().any(|c| c.name == name) {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("« {name} » est déjà le nom d'une classe.")));
    }
    if d.population_ids.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Choisissez au moins une population d'élèves."));
    }
    if let Some(k) = d.population_ids.iter().find(|&&k| project.population(k).is_none() && project.class(k).is_none()) {
        return Err(Refusal::new(codes::INTROUVABLE, format!("Population #{k} introuvable.")));
    }
    // Normalisation : une classe désigne toutes ses populations ; une classe dont toutes
    // les populations sont choisies reste désignée par ses populations (référence stable).
    Ok(project.expand_pops(&d.population_ids))
}

/// Crée (id = 0) ou modifie un groupe : nom, libellé court, populations. Les références
/// (cours, enseignements, alignements) utilisent l'identifiant et survivent aux
/// renommages. Une nouvelle composition qui crée des conflits avec les cours placés est
/// refusée avec l'explication.
pub fn upsert_group(project: &mut Project, d: &GroupDraft) -> OpResult<u32> {
    let pops = check_group(project, d)?;
    let exists = d.id != 0 && project.group(d.id).is_some();
    guarded(project, |p| {
        let id = if exists {
            let g = p.groups.iter_mut().find(|g| g.id == d.id).expect("vérifié");
            g.name = d.name.trim().to_string();
            g.short_name = d.short_name.trim().to_string();
            g.population_ids = pops;
            d.id
        } else {
            let id = p.alloc_id();
            p.groups.push(Group {
                id,
                name: d.name.trim().to_string(),
                short_name: d.short_name.trim().to_string(),
                population_ids: pops,
                teachings: BTreeMap::new(),
            });
            id
        };
        p.normalize_group_lessons();
        Ok(id)
    })
}

/// Ce qu'implique la suppression d'un groupe (explication avant confirmation).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupUsage {
    pub teachings: Vec<u32>,
    pub lessons: Vec<u32>,
    pub locked_lessons: usize,
    pub alignments: Vec<u32>,
}

pub fn group_usage(project: &Project, id: u32) -> GroupUsage {
    let Some(g) = project.group(id) else { return GroupUsage::default() };
    let lessons: Vec<&Lesson> = project.lessons.iter().filter(|l| l.group_id == Some(id)).collect();
    GroupUsage {
        teachings: g.teachings.keys().copied().collect(),
        lessons: lessons.iter().map(|l| l.id).collect(),
        locked_lessons: lessons.iter().filter(|l| l.locked).count(),
        alignments: project
            .alignments
            .iter()
            .filter(|a| a.members.iter().any(|m| m.audience == Audience::Group(id)))
            .map(|a| a.id)
            .collect(),
    }
}

/// Supprime un groupe. S'il a des enseignements, des cours ou des alignements, la
/// suppression est d'abord expliquée (`CONFIRMATION_REQUISE`) ; confirmée, elle retire ses
/// cours, ses enseignements et sa participation aux alignements. Refusée si des cours
/// verrouillés en dépendent.
pub fn delete_group(project: &mut Project, id: u32, confirm: bool) -> OpResult<GroupUsage> {
    let g = project.group(id).cloned().ok_or_else(|| not_found("Groupe"))?;
    let usage = group_usage(project, id);
    if usage.locked_lessons > 0 {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            format!("{} a {} cours verrouillé(s) : déverrouillez-les avant de supprimer le groupe.", g.name, usage.locked_lessons),
        ));
    }
    let used = !usage.teachings.is_empty() || !usage.lessons.is_empty() || !usage.alignments.is_empty();
    if used && !confirm {
        let subjects: Vec<String> = usage
            .teachings
            .iter()
            .filter_map(|&s| project.subject(s))
            .map(|s| format!("{} ({})", s.name, fmt_duration(g.teachings[&s.id].weekly)))
            .collect();
        let aligns: Vec<String> = usage.alignments.iter().filter_map(|&a| project.alignment(a)).map(|a| a.name.clone()).collect();
        let mut r = Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!(
                "Supprimer le groupe {} retire ses enseignements ({}), ses {} cours placés{}. Les cours des classes entières ne sont pas touchés. Confirmez la suppression.",
                g.name,
                if subjects.is_empty() { "aucun".to_string() } else { subjects.join(", ") },
                usage.lessons.len(),
                if aligns.is_empty() { String::new() } else { format!(" et sa participation aux alignements {}", aligns.join(", ")) }
            ),
        );
        r.issues =
            vec![Issue::new(codes::CONFIRMATION_REQUISE, Severity::Warning, "Cours concernés").lessons(usage.lessons.iter().copied())];
        return Err(r);
    }
    project.lessons.retain(|l| l.group_id != Some(id));
    remove_alignment_members(project, |m| m.audience == Audience::Group(id));
    project.teaching_rules.retain(|r| r.teaching.audience != Audience::Group(id));
    project.groups.retain(|x| x.id != id);
    Ok(usage)
}

/// Retire des membres d'alignements ; un alignement réduit à moins de deux membres est
/// supprimé (ses cours restants deviennent des cours ordinaires).
pub(crate) fn remove_alignment_members(project: &mut Project, drop: impl Fn(&TeachingRef) -> bool) {
    let mut removed = vec![];
    for a in project.alignments.iter_mut() {
        a.members.retain(|m| !drop(m));
        if a.members.len() < 2 {
            removed.push(a.id);
        }
    }
    project.alignments.retain(|a| !removed.contains(&a.id));
    for l in project.lessons.iter_mut() {
        if l.align_id.is_some_and(|a| removed.contains(&a)) || (l.align_id.is_some() && drop(&l.teaching())) {
            l.align_id = None;
        }
    }
}

/// Crée, modifie (`Some`) ou retire (`None`) l'enseignement d'une matière à un groupe.
/// Retirer un enseignement qui a des cours exige une confirmation (les cours sont
/// supprimés) ; un volume inférieur aux cours placés est refusé (dépassement).
pub fn set_group_teaching(
    project: &mut Project,
    group_id: u32,
    subject_id: u32,
    teaching: Option<GroupTeaching>,
    confirm: bool,
) -> OpResult<()> {
    let g = project.group(group_id).cloned().ok_or_else(|| not_found("Groupe"))?;
    let subject = project.subject(subject_id).cloned().ok_or_else(|| not_found("Matière"))?;
    let step = project.settings.grid_step;
    if let Some(t) = &teaching {
        if t.weekly == 0 || (2 * t.weekly) % step != 0 {
            return Err(Refusal::new(
                codes::SAISIE_INVALIDE,
                format!("Le volume doit être positif et son double (cycle) un multiple de {}.", fmt_duration(step)),
            ));
        }
        if let Some(tid) = t.teacher_id {
            if project.teacher(tid).is_none() {
                return Err(not_found("Professeur"));
            }
        }
        if let Some(r) = t.allowed_rooms.iter().find(|&&r| project.room(r).is_none()) {
            return Err(Refusal::new(codes::INTROUVABLE, format!("Salle #{r} introuvable.")));
        }
        let current_teacher = g.teachings.get(&subject_id).and_then(|x| x.teacher_id);
        if current_teacher != t.teacher_id
            && project.lessons.iter().any(|l| l.locked && l.group_id == Some(group_id) && l.subject_id == subject_id)
        {
            return Err(Refusal::new(
                codes::COURS_VERROUILLE,
                format!("{} : des cours verrouillés de {} conservent leur professeur. Déverrouillez-les d'abord.", g.name, subject.name),
            ));
        }
    }
    let lessons: Vec<u32> =
        project.lessons.iter().filter(|l| l.group_id == Some(group_id) && l.subject_id == subject_id).map(|l| l.id).collect();
    if teaching.is_none() && !lessons.is_empty() && !confirm {
        return Err(Refusal::new(
            codes::CONFIRMATION_REQUISE,
            format!(
                "Retirer l'enseignement de {} au groupe {} supprime ses {} cours placés. Confirmez.",
                subject.name,
                g.name,
                lessons.len()
            ),
        ));
    }
    guarded(project, |p| {
        let gm = p.groups.iter_mut().find(|x| x.id == group_id).expect("vérifié");
        match teaching {
            Some(mut t) => {
                t.allowed_rooms.sort_unstable();
                t.allowed_rooms.dedup();
                gm.teachings.insert(subject_id, t);
            }
            None => {
                gm.teachings.remove(&subject_id);
                p.lessons.retain(|l| !lessons.contains(&l.id));
                let t = TeachingRef { audience: Audience::Group(group_id), subject_id };
                p.teaching_rules.retain(|r| r.teaching != t);
                remove_alignment_members(p, |m| *m == t);
            }
        }
        Ok(())
    })
}

/// Répartition explicite d'une matière entre la classe entière et des groupes : le volume
/// de la classe entière devient `class_weekly` (surcharge) et chaque groupe reçoit son
/// volume (et son professeur). Remplace au lieu d'ajouter : c'est le moyen d'éviter de
/// doubler accidentellement les heures. Refusé si des cours déjà placés dépassent les
/// nouveaux volumes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitPart {
    pub group_id: u32,
    pub weekly: Minutes,
    #[serde(default)]
    pub teacher_id: Option<u32>,
}

pub fn split_teaching(project: &mut Project, class_id: u32, subject_id: u32, class_weekly: Minutes, parts: &[SplitPart]) -> OpResult<()> {
    let class = project.class(class_id).cloned().ok_or_else(|| not_found("Classe"))?;
    project.subject(subject_id).ok_or_else(|| not_found("Matière"))?;
    let pops = project.class_pops(class_id);
    for part in parts {
        let g = project.group(part.group_id).ok_or_else(|| not_found("Groupe"))?;
        if !project.audience_pops(Audience::Group(g.id)).iter().any(|k| pops.contains(k)) {
            return Err(Refusal::new(codes::SAISIE_INVALIDE, format!("Le groupe {} ne contient aucun élève de {}.", g.name, class.name)));
        }
    }
    let step = project.settings.grid_step;
    if (2 * class_weekly) % step != 0 {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Volume de la classe entière non aligné sur la grille."));
    }
    let mut candidate = project.clone();
    crate::ops::set_class_override(&mut candidate, class_id, subject_id, Some(class_weekly))?;
    for part in parts {
        let current = candidate.group(part.group_id).and_then(|g| g.teachings.get(&subject_id)).cloned();
        let t = GroupTeaching {
            weekly: part.weekly,
            teacher_id: part.teacher_id,
            allowed_rooms: current.map(|c| c.allowed_rooms).unwrap_or_default(),
        };
        set_group_teaching(&mut candidate, part.group_id, subject_id, Some(t), false)?;
    }
    let candidate_errors = crate::validate::hard_issues(&candidate);
    let before: Vec<String> = crate::validate::hard_issues(project).iter().map(|i| i.key()).collect();
    if let Some(e) = candidate_errors.iter().find(|i| i.severity == Severity::Error && !before.contains(&i.key())) {
        return Err(Refusal::new(&e.code, format!("Répartition refusée : {}", e.message)));
    }
    *project = candidate;
    Ok(())
}

/// Assistant : découpe une classe en deux groupes complémentaires (deux populations,
/// un groupe pour chacune). Aucun cours n'est supprimé ; les volumes ne changent pas
/// tant qu'aucune répartition n'est faite.
pub fn split_class_in_two(
    project: &mut Project,
    class_id: u32,
    names: [String; 2],
    short_names: [String; 2],
    headcounts: [Option<u32>; 2],
) -> OpResult<[u32; 2]> {
    let class = project.class(class_id).cloned().ok_or_else(|| not_found("Classe"))?;
    let mut candidate = project.clone();
    let pops = split_population(&mut candidate, class_id, names.clone(), headcounts)
        .map_err(|e| Refusal { message: format!("{} : {}", class.name, e.message), ..e })?;
    let mut ids = [0u32; 2];
    for i in 0..2 {
        ids[i] = upsert_group(
            &mut candidate,
            &GroupDraft { id: 0, name: names[i].clone(), short_name: short_names[i].clone(), population_ids: vec![pops[i]] },
        )?;
    }
    *project = candidate;
    Ok(ids)
}

// ---------------------------------------------------------------- alignements

/// Contradictions d'un alignement (explications précises) : publics qui se recoupent,
/// même professeur, durée non autorisée ou sans position possible, volume insuffisant,
/// membres inconnus.
pub fn alignment_problems(project: &Project, a: &Alignment) -> Vec<String> {
    let mut out = vec![];
    let label = |m: &TeachingRef| {
        format!(
            "{} — {}",
            project.subject(m.subject_id).map(|s| s.name.clone()).unwrap_or_else(|| "?".into()),
            project.audience_name(m.audience)
        )
    };
    if a.members.len() < 2 {
        out.push("un alignement doit réunir au moins deux enseignements".into());
    }
    if a.members.len() > MAX_ALIGNED {
        out.push(format!("au plus {MAX_ALIGNED} enseignements par alignement"));
    }
    if a.sessions == 0 || a.duration == 0 {
        out.push("nombre de séances et durée doivent être positifs".into());
    }
    let step = project.settings.grid_step.max(1);
    if a.duration % step != 0 {
        out.push(format!("la durée doit être un multiple de {}", fmt_duration(step)));
    }
    for (i, m) in a.members.iter().enumerate() {
        let exists = match m.audience {
            Audience::Class(c) => project.class(c).is_some(),
            Audience::Group(g) => project.group(g).is_some(),
        };
        let Some(subject) = project.subject(m.subject_id).filter(|_| exists) else {
            out.push("un enseignement de l'alignement n'existe plus".into());
            continue;
        };
        if a.members[..i].contains(m) {
            out.push(format!("{} figure deux fois", label(m)));
        }
        let pops = project.audience_pops(m.audience);
        for o in &a.members[..i] {
            let shared: Vec<u32> = project.audience_pops(o.audience).into_iter().filter(|k| pops.contains(k)).collect();
            if !shared.is_empty() {
                out.push(format!(
                    "{} et {} ont des élèves en commun ({}) : ils ne peuvent pas avoir cours en même temps",
                    label(o),
                    label(m),
                    shared.iter().map(|&k| project.pop_name(k)).collect::<Vec<_>>().join(", ")
                ));
            }
            if let (Some(t1), Some(t2)) =
                (project.teaching_teacher(o.audience, o.subject_id), project.teaching_teacher(m.audience, m.subject_id))
            {
                if t1 == t2 {
                    out.push(format!(
                        "{} et {} sont assurés par le même professeur ({}) : il ne peut pas faire deux séances en même temps",
                        label(o),
                        label(m),
                        project.teacher(t1).map(|t| t.name.clone()).unwrap_or_default()
                    ));
                }
            }
        }
        match subject.rule(a.duration) {
            None => out.push(format!("une séance de {} n'est pas autorisée en {}", fmt_duration(a.duration), subject.name)),
            Some(rule) => {
                let possible = project.settings.enabled_days().any(|d| {
                    let mut t = d.start;
                    while t + a.duration <= d.end {
                        if (t..t + a.duration).step_by(step as usize).all(|x| d.slot_open(x, step)) && rule.allows_end(t + a.duration) {
                            return true;
                        }
                        t += step;
                    }
                    false
                });
                if !possible {
                    out.push(format!(
                        "aucune position ouverte ne permet une séance de {} de {} (heures de fin imposées)",
                        fmt_duration(a.duration),
                        subject.name
                    ));
                }
            }
        }
        let weekly = project.teaching_weekly(m.audience, m.subject_id);
        let used = project.aligned_minutes(*m) - project.alignment(a.id).map(|x| x.cycle_minutes()).unwrap_or(0) + a.cycle_minutes();
        if used > 2 * weekly {
            out.push(format!(
                "{} : {} alignées sur le cycle pour un volume de {} (cycle)",
                label(m),
                fmt_duration(used),
                fmt_duration(2 * weekly)
            ));
        }
    }
    // Mode avec salles : les cours d'une séance alignée ont lieu en même temps et exigent
    // des salles distinctes. Condition nécessaire (Hall) : tout sous-ensemble de k cours
    // doit disposer d'au moins k salles possibles différentes.
    if project.settings.rooms.enabled && a.members.len() <= MAX_ALIGNED {
        let sets: Vec<Vec<u32>> =
            a.members.iter().map(|m| project.fitting_rooms(m.audience, m.subject_id).iter().map(|r| r.id).collect()).collect();
        let n = sets.len();
        for mask in 1u32..(1 << n) {
            let k = mask.count_ones() as usize;
            if k < 2 {
                continue;
            }
            let mut union: Vec<u32> = (0..n).filter(|i| mask & (1 << i) != 0).flat_map(|i| sets[i].clone()).collect();
            union.sort_unstable();
            union.dedup();
            if union.len() < k && !sets.iter().enumerate().any(|(i, v)| mask & (1 << i) != 0 && v.is_empty()) {
                let who: Vec<String> = (0..n).filter(|i| mask & (1 << i) != 0).map(|i| label(&a.members[i])).collect();
                let rooms: Vec<String> = union.iter().filter_map(|&r| project.room(r)).map(|r| r.name.clone()).collect();
                out.push(format!(
                    "{} cours simultanés ({}) ne disposent que de {} salle(s) possible(s) ({}) : il faut une salle distincte par cours",
                    k,
                    who.join(", "),
                    union.len(),
                    if rooms.is_empty() { "aucune".to_string() } else { rooms.join(", ") }
                ));
                break;
            }
        }
    }
    out
}

/// Nombre maximal d'enseignements dans un alignement.
pub const MAX_ALIGNED: usize = 8;

/// Crée (id = 0) ou modifie un alignement. Refusé, avec l'explication, s'il est
/// contradictoire ou si les séances alignées déjà placées ne le respectent plus.
pub fn upsert_alignment(project: &mut Project, mut a: Alignment) -> OpResult<u32> {
    a.name = a.name.trim().to_string();
    if a.name.is_empty() {
        return Err(Refusal::new(codes::SAISIE_INVALIDE, "Donnez un nom à l'alignement."));
    }
    let problems = alignment_problems(project, &a);
    if !problems.is_empty() {
        return Err(Refusal::new(codes::ALIGNEMENT_CONTRADICTOIRE, format!("Alignement contradictoire : {}.", problems.join(" ; "))));
    }
    guarded(project, |p| {
        if a.id != 0 && p.alignment(a.id).is_some() {
            let id = a.id;
            *p.alignments.iter_mut().find(|x| x.id == id).expect("vérifié") = a;
            Ok(id)
        } else {
            a.id = p.alloc_id();
            let id = a.id;
            p.alignments.push(a);
            Ok(id)
        }
    })
}

/// Supprime un alignement : ses séances restent en place comme cours ordinaires.
pub fn delete_alignment(project: &mut Project, id: u32) -> OpResult<usize> {
    project.alignment(id).ok_or_else(|| not_found("Alignement"))?;
    let mut n = 0;
    for l in project.lessons.iter_mut().filter(|l| l.align_id == Some(id)) {
        l.align_id = None;
        n += 1;
    }
    project.alignments.retain(|a| a.id != id);
    Ok(n)
}

/// Place une séance alignée complète (un cours par enseignement membre) au jour et à
/// l'heure donnés, avec la salle choisie pour chaque cours (`rooms[i]` pour le membre i,
/// absente = sans salle), de façon atomique : refusée avec l'explication si l'un des
/// cours viole une contrainte (élèves, professeurs, salles, durée, déjeuner, volume…) ;
/// dans ce cas aucun cours n'est créé.
pub fn add_aligned_session(
    project: &mut Project,
    align_id: u32,
    day: u8,
    start: Minutes,
    locked: bool,
    rooms: &[Option<u32>],
) -> OpResult<Vec<u32>> {
    let a = project.alignment(align_id).cloned().ok_or_else(|| not_found("Alignement"))?;
    let problems = alignment_problems(project, &a);
    if !problems.is_empty() {
        return Err(Refusal::new(codes::ALIGNEMENT_CONTRADICTOIRE, format!("Alignement contradictoire : {}.", problems.join(" ; "))));
    }
    if let Some(r) = rooms.iter().flatten().find(|&&r| project.room(r).is_none()) {
        return Err(Refusal::new(codes::INTROUVABLE, format!("Salle #{r} introuvable.")));
    }
    guarded(project, |p| {
        let mut ids = vec![];
        for (i, m) in a.members.iter().enumerate() {
            let id = p.alloc_id();
            let class_id = p.audience_main_class(m.audience).ok_or_else(|| not_found("Classe"))?;
            p.lessons.push(Lesson {
                id,
                class_id,
                group_id: match m.audience {
                    Audience::Group(g) => Some(g),
                    Audience::Class(_) => None,
                },
                align_id: Some(align_id),
                subject_id: m.subject_id,
                day,
                start,
                duration: a.duration,
                weeks: a.weeks,
                locked,
                room_id: rooms.get(i).copied().flatten(),
                room_fixed: false,
            });
            ids.push(id);
        }
        Ok(ids)
    })
}

/// Un cours d'une séance alignée envisagée (aperçu avant validation).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlignedPreviewMember {
    pub audience: Audience,
    pub audience_name: String,
    /// Classes d'origine.
    pub class_names: Vec<String>,
    pub subject_id: u32,
    pub subject_name: String,
    pub teacher_name: Option<String>,
    /// Salles et raisons d'un refus à cette position (règles du moteur).
    pub room_options: Vec<crate::rooms::RoomOption>,
}

/// Aperçu d'une séance alignée à une position donnée : cours, professeurs, salles
/// possibles, durée, semaines, et résultat de l'essai (`refusal` = explication si la
/// séance serait refusée avec ces salles).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlignedPreview {
    pub align_id: u32,
    pub name: String,
    pub duration: Minutes,
    pub weeks: WeekPattern,
    pub day: u8,
    pub start: Minutes,
    pub placed: u32,
    pub sessions: u32,
    pub members: Vec<AlignedPreviewMember>,
    pub refusal: Option<String>,
}

pub fn preview_aligned_session(
    project: &Project,
    align_id: u32,
    day: u8,
    start: Minutes,
    rooms: &[Option<u32>],
) -> OpResult<AlignedPreview> {
    let a = project.alignment(align_id).cloned().ok_or_else(|| not_found("Alignement"))?;
    let members = a
        .members
        .iter()
        .map(|m| {
            let class_id = project.audience_main_class(m.audience).unwrap_or(0);
            let draft = crate::ops::LessonDraft {
                class_id,
                subject_id: m.subject_id,
                day,
                start,
                duration: a.duration,
                weeks: a.weeks,
                locked: false,
                room_id: None,
                room_fixed: false,
                group_id: match m.audience {
                    Audience::Group(g) => Some(g),
                    Audience::Class(_) => None,
                },
            };
            AlignedPreviewMember {
                audience: m.audience,
                audience_name: project.audience_name(m.audience),
                class_names: project
                    .audience_classes(m.audience)
                    .iter()
                    .filter_map(|&c| project.class(c))
                    .map(|c| c.name.clone())
                    .collect(),
                subject_id: m.subject_id,
                subject_name: project.subject(m.subject_id).map(|s| s.name.clone()).unwrap_or_default(),
                teacher_name: project.teaching_teacher(m.audience, m.subject_id).and_then(|t| project.teacher(t)).map(|t| t.name.clone()),
                room_options: if project.rooms.is_empty() { vec![] } else { crate::rooms::room_options(project, &draft, None) },
            }
        })
        .collect();
    // Essai sur une copie : exactement la commande qui sera exécutée.
    let mut trial = project.clone();
    let refusal = add_aligned_session(&mut trial, align_id, day, start, false, rooms).err().map(|r| r.message);
    Ok(AlignedPreview {
        align_id,
        name: a.name.clone(),
        duration: a.duration,
        weeks: a.weeks,
        day,
        start,
        placed: project.alignment_instances(align_id).len() as u32,
        sessions: a.sessions,
        members,
        refusal,
    })
}

/// Salles autorisées d'un enseignement de groupe (vide = pas de restriction). Une
/// restriction qui rendrait des cours placés invalides est refusée avec l'explication.
pub fn set_group_allowed_rooms(project: &mut Project, group_id: u32, subject_id: u32, mut rooms: Vec<u32>) -> OpResult<()> {
    let g = project.group(group_id).cloned().ok_or_else(|| not_found("Groupe"))?;
    let t = g
        .teachings
        .get(&subject_id)
        .cloned()
        .ok_or_else(|| Refusal::new(codes::INTROUVABLE, format!("{} n'a pas d'enseignement de cette matière.", g.name)))?;
    if let Some(r) = rooms.iter().find(|&&r| project.room(r).is_none()) {
        return Err(Refusal::new(codes::INTROUVABLE, format!("Salle #{r} introuvable.")));
    }
    rooms.sort_unstable();
    rooms.dedup();
    guarded(project, |p| {
        let gm = p.groups.iter_mut().find(|x| x.id == group_id).expect("vérifié");
        gm.teachings.insert(subject_id, GroupTeaching { allowed_rooms: rooms, ..t });
        Ok(())
    })
}

/// Déplace tous les cours d'une séance alignée ensemble (atomique) ou refuse avec
/// l'explication : aucun cours n'est déplacé seul.
pub fn move_aligned(project: &mut Project, lesson_id: u32, day: u8, start: Minutes) -> OpResult<Vec<u32>> {
    let l = project.lesson(lesson_id).cloned().ok_or_else(|| not_found("Cours"))?;
    let group: Vec<Lesson> = project.aligned_with(&l).into_iter().cloned().collect();
    if let Some(x) = group.iter().find(|x| x.locked) {
        return Err(Refusal::new(
            codes::COURS_VERROUILLE,
            format!(
                "La séance alignée du {} à {} contient un cours verrouillé : déverrouillez la séance avant de la déplacer.",
                day_name(x.day),
                fmt_time(x.start)
            ),
        ));
    }
    let ids: Vec<u32> = group.iter().map(|x| x.id).collect();
    guarded(project, |p| {
        for x in p.lessons.iter_mut().filter(|x| ids.contains(&x.id)) {
            x.day = day;
            x.start = start;
        }
        Ok(ids.clone())
    })
    .map_err(|mut r| {
        r.message = format!(
            "Séance alignée non déplacée ({} → {} {}) : {}",
            fmt_range(l.start, l.end()),
            day_name(day),
            fmt_time(start),
            r.message
        );
        r
    })
}
