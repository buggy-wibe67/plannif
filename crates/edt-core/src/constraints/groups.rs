//! Groupes, effectifs et alignements (V2.3).

use std::collections::BTreeMap;

use super::{Constraint, ConstraintKind, Context};
use crate::issues::{codes, Issue, Severity};
use crate::model::*;
use crate::time::{day_name, fmt_duration, fmt_range};

/// Groupes bien formés et effectifs cohérents.
pub struct GroupIntegrity;

impl Constraint for GroupIntegrity {
    fn id(&self) -> &'static str {
        "groups"
    }
    fn label(&self) -> &'static str {
        "Groupes définis par des populations existantes, effectifs cohérents"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let p = ctx.project;
        for g in &p.groups {
            let unknown: Vec<u32> =
                g.population_ids.iter().copied().filter(|&k| p.population(k).is_none() && p.class(k).is_none()).collect();
            if g.population_ids.is_empty() || !unknown.is_empty() {
                out.push(Issue::error(
                    codes::GROUPE_INVALIDE,
                    if g.population_ids.is_empty() {
                        format!("Le groupe {} ne contient aucune population d'élèves.", g.name)
                    } else {
                        format!("Le groupe {} fait référence à {} population(s) inexistante(s).", g.name, unknown.len())
                    },
                ));
            }
        }
        for c in &p.classes {
            let pops: Vec<&Population> = p.populations.iter().filter(|x| x.class_id == c.id).collect();
            if pops.is_empty() {
                continue;
            }
            let sum: Option<u32> = pops.iter().map(|x| x.headcount).sum();
            if let (Some(n), Some(sum)) = (c.headcount, sum) {
                if n != sum {
                    out.push(
                        Issue::error(
                            codes::EFFECTIF_INCOHERENT,
                            format!(
                                "{} : l'effectif de la classe ({n}) diffère de la somme des effectifs de ses populations ({}) : {sum}.",
                                c.name,
                                pops.iter().map(|x| x.name.clone()).collect::<Vec<_>>().join(" + ")
                            ),
                        )
                        .class(c.id),
                    );
                }
            }
            if let Some(n) = c.headcount {
                let known: u32 = pops.iter().filter_map(|x| x.headcount).sum();
                if sum.is_none() && known > n {
                    out.push(
                        Issue::error(
                            codes::EFFECTIF_INCOHERENT,
                            format!(
                                "{} : les effectifs connus de ses populations ({known}) dépassent l'effectif de la classe ({n}).",
                                c.name
                            ),
                        )
                        .class(c.id),
                    );
                }
            }
        }
    }
}

/// Séances alignées : chaque séance alignée comprend exactement un cours de chaque
/// enseignement membre, avec la durée et l'occurrence de l'alignement ; pas plus de
/// séances que prévu.
pub struct Alignments;

impl Constraint for Alignments {
    fn id(&self) -> &'static str {
        "alignments"
    }
    fn label(&self) -> &'static str {
        "Séances alignées complètes (même jour, début, durée et semaines)"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let p = ctx.project;
        for a in &p.alignments {
            let classes: Vec<u32> = a.members.iter().flat_map(|m| p.audience_classes(m.audience)).collect();
            let instances = p.alignment_instances(a.id);
            for inst in &instances {
                let l0 = inst[0];
                let ids = inst.iter().map(|l| l.id);
                let at = format!("le {} {}", day_name(l0.day), fmt_range(l0.start, l0.end()));
                let mut problems = vec![];
                if l0.duration != a.duration || l0.weeks != a.weeks {
                    problems.push(format!(
                        "durée ou semaines différentes de l'alignement ({}, {})",
                        fmt_duration(a.duration),
                        a.weeks.label()
                    ));
                }
                let mut per: BTreeMap<TeachingRef, usize> = BTreeMap::new();
                for l in inst {
                    *per.entry(l.teaching()).or_default() += 1;
                }
                for (t, n) in &per {
                    if !a.members.contains(t) {
                        problems.push(format!(
                            "{} — {} ne fait pas partie de l'alignement",
                            p.subject(t.subject_id).map(|s| s.name.clone()).unwrap_or_default(),
                            p.audience_name(t.audience)
                        ));
                    } else if *n > 1 {
                        problems.push(format!("{} cours du même enseignement", n));
                    }
                }
                let missing: Vec<String> = a
                    .members
                    .iter()
                    .filter(|m| !per.contains_key(m))
                    .map(|m| {
                        format!("{} — {}", p.subject(m.subject_id).map(|s| s.name.clone()).unwrap_or_default(), p.audience_name(m.audience))
                    })
                    .collect();
                if !missing.is_empty() {
                    problems.push(format!("manque {}", missing.join(", ")));
                }
                if !problems.is_empty() {
                    out.push(
                        Issue::error(codes::ALIGNEMENT_ROMPU, format!("Alignement « {} » {at} : {}.", a.name, problems.join(" ; ")))
                            .classes(classes.iter().copied())
                            .lessons(ids)
                            .slot(l0.day, l0.start, l0.end(), None),
                    );
                }
            }
            let n = instances.len() as u32;
            if n > a.sessions {
                out.push(
                    Issue::error(
                        codes::ALIGNEMENT_DEPASSE,
                        format!("Alignement « {} » : {n} séances alignées placées pour {} prévue(s).", a.name, a.sessions),
                    )
                    .classes(classes.iter().copied())
                    .lessons(instances.iter().flatten().map(|l| l.id)),
                );
            } else if n < a.sessions {
                out.push(
                    Issue::new(
                        codes::ALIGNEMENT_INCOMPLET,
                        Severity::Incomplete,
                        format!("Alignement « {} » : {} séance(s) alignée(s) à placer ({n} sur {}).", a.name, a.sessions - n, a.sessions),
                    )
                    .classes(classes.iter().copied()),
                );
            }
        }
    }
}

/// Volumes reçus par population (information) : une population dont le total dans une
/// matière (classe entière + groupes) diffère du volume prévu au niveau est signalée,
/// pour éviter de doubler ou d'oublier des heures lors d'un dédoublement. Ce n'est
/// qu'un avertissement (aucune pénalité) : une option peut légitimement le justifier.
pub struct PopulationVolumes;

impl Constraint for PopulationVolumes {
    fn id(&self) -> &'static str {
        "population_volumes"
    }
    fn label(&self) -> &'static str {
        "Volumes reçus par chaque population d'élèves"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Soft
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let p = ctx.project;
        if p.groups.is_empty() {
            return;
        }
        for c in &p.classes {
            for s in &p.subjects {
                // Seulement si un groupe enseigne cette matière à une population de la classe.
                let pops = p.class_pops(c.id);
                let grouped = p.groups.iter().any(|g| {
                    g.teachings.get(&s.id).is_some_and(|t| t.weekly > 0)
                        && p.audience_pops(Audience::Group(g.id)).iter().any(|x| pops.contains(x))
                });
                if !grouped {
                    continue;
                }
                let programme = s.volumes.get(&c.level).copied().unwrap_or(0);
                let mut by_total: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
                for &pop in &pops {
                    by_total.entry(crate::validate::pop_weekly(p, pop, s.id)).or_default().push(pop);
                }
                for (total, ps) in by_total {
                    if total != programme {
                        out.push(
                            Issue::new(
                                codes::POPULATION_VOLUME_ECART,
                                Severity::Warning,
                                format!(
                                    "{} : en {}, ces élèves reçoivent {} par semaine en moyenne (classe entière et groupes) pour {} prévues au niveau {}.",
                                    ctx.pops_label(&ps),
                                    s.name,
                                    fmt_duration(total),
                                    fmt_duration(programme),
                                    c.level.label()
                                ),
                            )
                            .class(c.id)
                            .subject(s.id),
                        );
                    }
                }
            }
        }
    }
}

/// Règles particulières des enseignements : chaque cours respecte les semaines,
/// l'organisation des séances (bloc continu), les créneaux autorisés et l'horaire fixé
/// de son enseignement ; pas plus de séances d'une durée que prévu.
pub struct TeachingRules;

impl Constraint for TeachingRules {
    fn id(&self) -> &'static str {
        "teaching_rules"
    }
    fn label(&self) -> &'static str {
        "Règles particulières des enseignements (semaines, durées, horaires)"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        let p = ctx.project;
        for r in &p.teaching_rules {
            let who = format!(
                "{} — {}",
                p.subject(r.teaching.subject_id).map(|s| s.name.clone()).unwrap_or_default(),
                p.audience_name(r.teaching.audience)
            );
            let classes = p.audience_classes(r.teaching.audience);
            let mine: Vec<&Lesson> = p.lessons.iter().filter(|l| l.teaching() == r.teaching).collect();
            for l in &mine {
                if let Some(e) = crate::teaching_rules::lesson_problem(p, l) {
                    out.push(
                        Issue::error(codes::ENSEIGNEMENT_REGLE, format!("{who} : {e}."))
                            .classes(classes.iter().copied())
                            .subject(r.teaching.subject_id)
                            .lessons([l.id])
                            .slot(l.day, l.start, l.end(), None),
                    );
                }
            }
            for (d, n) in crate::teaching_rules::expected_sessions(r) {
                let placed: Vec<&&Lesson> = mine.iter().filter(|l| l.duration == d).collect();
                if placed.len() > n {
                    out.push(
                        Issue::error(
                            codes::ENSEIGNEMENT_REGLE,
                            format!("{who} : {} séances de {} placées pour {n} prévue(s).", placed.len(), fmt_duration(d)),
                        )
                        .classes(classes.iter().copied())
                        .subject(r.teaching.subject_id)
                        .lessons(placed.iter().map(|l| l.id)),
                    );
                }
            }
        }
    }
}
