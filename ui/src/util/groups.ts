// Populations, groupes et publics (V2.3) : lecture du modèle pour l'affichage.
// Aucune règle métier ici : les conflits et volumes viennent du moteur (Rust).

import type { Audience, Group, Lesson, Project } from "../api/types";

/** Populations (clés) d'une classe : ses populations déclarées, ou la classe elle-même si elle n'est pas découpée. */
export function classPops(p: Project, classId: number): number[] {
  const v = (p.populations ?? []).filter((x) => x.class_id === classId).map((x) => x.id);
  return v.length > 0 ? v : [classId];
}

export function isDivided(p: Project, classId: number): boolean {
  return (p.populations ?? []).some((x) => x.class_id === classId);
}

/** Développe des clés : une classe découpée désigne toutes ses populations. */
export function expandPops(p: Project, keys: number[]): number[] {
  const out = new Set<number>();
  for (const k of keys) {
    if ((p.populations ?? []).some((x) => x.id === k)) out.add(k);
    else if (p.classes.some((c) => c.id === k)) classPops(p, k).forEach((x) => out.add(x));
  }
  return [...out].sort((a, b) => a - b);
}

export function groupPops(p: Project, g: Group): number[] {
  return expandPops(p, g.population_ids);
}

export function popClass(p: Project, key: number): number | undefined {
  const pop = (p.populations ?? []).find((x) => x.id === key);
  if (pop) return pop.class_id;
  return p.classes.some((c) => c.id === key) ? key : undefined;
}

export function popName(p: Project, key: number): string {
  return (p.populations ?? []).find((x) => x.id === key)?.name ?? p.classes.find((c) => c.id === key)?.name ?? `#${key}`;
}

export function popHeadcount(p: Project, key: number): number | null {
  const pop = (p.populations ?? []).find((x) => x.id === key);
  if (pop) return pop.headcount;
  return p.classes.find((c) => c.id === key)?.headcount ?? null;
}

/** Effectif d'un groupe : connu seulement si celui de chaque population l'est (aucune population comptée deux fois). */
export function groupHeadcount(p: Project, g: Group): number | null {
  const pops = groupPops(p, g);
  if (pops.length === 0) return null;
  let total = 0;
  for (const k of pops) {
    const n = popHeadcount(p, k);
    if (n === null) return null;
    total += n;
  }
  return total;
}

export function lessonPops(p: Project, l: Lesson): number[] {
  if (l.group_id) {
    const g = (p.groups ?? []).find((x) => x.id === l.group_id);
    return g ? groupPops(p, g) : [];
  }
  return classPops(p, l.class_id);
}

/** Classes d'origine d'un groupe, dans l'ordre des classes. */
export function groupClasses(p: Project, g: Group): number[] {
  const pops = groupPops(p, g);
  return p.classes.map((c) => c.id).filter((c) => pops.some((k) => popClass(p, k) === c));
}

export function lessonTouchesPops(p: Project, l: Lesson, pops: number[]): boolean {
  return lessonPops(p, l).some((k) => pops.includes(k));
}

/** Groupes ayant au moins un élève de la classe. */
export function groupsOfClass(p: Project, classId: number): Group[] {
  const pops = classPops(p, classId);
  return (p.groups ?? []).filter((g) => groupPops(p, g).some((k) => pops.includes(k)));
}

/** Professeur d'un cours (classe entière : affectation ; groupe : enseignement du groupe). */
export function lessonTeacher(p: Project, l: Lesson): number | undefined {
  if (l.group_id) {
    const g = (p.groups ?? []).find((x) => x.id === l.group_id);
    return g?.teachings[String(l.subject_id)]?.teacher_id ?? undefined;
  }
  return p.classes.find((c) => c.id === l.class_id)?.assignments[String(l.subject_id)];
}

export function audienceName(p: Project, a: Audience): string {
  if (a.kind === "group") return (p.groups ?? []).find((g) => g.id === a.id)?.name ?? `groupe #${a.id}`;
  return p.classes.find((c) => c.id === a.id)?.name ?? `#${a.id}`;
}

export function lessonAudienceName(p: Project, l: Lesson): string {
  return audienceName(p, l.group_id ? { kind: "group", id: l.group_id } : { kind: "class", id: l.class_id });
}

/** Groupes qui partagent des élèves avec `g` (populations communes, jamais déduit des noms). */
export function sharingGroups(p: Project, g: Group): Group[] {
  const mine = groupPops(p, g);
  return (p.groups ?? []).filter((o) => o.id !== g.id && groupPops(p, o).some((k) => mine.includes(k)));
}
