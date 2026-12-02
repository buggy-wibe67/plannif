// Groupes (V2.3) : populations élémentaires des classes, groupes (une ou plusieurs
// classes), enseignements des groupes, répartition classe entière / groupes,
// alignements de séances et heures reçues par population.
// Les règles (conflits, volumes, contradictions) sont vérifiées par le moteur.

import { Fragment, useEffect, useMemo, useState } from "react";
import { BackendError } from "../api/backend";
import { api } from "../api/client";
import type { Alignment, Audience, Group, GroupDraft, Project, StateView, TeachingRef, WeekPattern } from "../api/types";
import { useStore } from "../store";
import { AllowedRoomsPicker } from "../components/AllowedRoomsPicker";
import { DAY_NAMES, fmtDuration, fmtTime, parseDuration, timeOptions, weekPatternLabel } from "../util/time";
import {
  audienceName,
  classPops,
  groupClasses,
  groupHeadcount,
  groupPops,
  groupsOfClass,
  isDivided,
  popHeadcount,
  popName,
  sharingGroups,
} from "../util/groups";

const num = (v: string): number | null => (v.trim() === "" ? null : Number(v));

/** Exécute une commande ; si le moteur demande une confirmation, affiche son explication puis relance. */
function useConfirmed() {
  const { run, confirm, notify, setState } = useStore();
  return async (f: (confirmed: boolean) => Promise<StateView>, label: string, success: string) => {
    try {
      setState(await f(false));
      notify("success", success);
      return true;
    } catch (e) {
      if (e instanceof BackendError && e.code === "CONFIRMATION_REQUISE") {
        if (await confirm(e.message, label, true)) return run(() => f(true), success);
      } else if (e instanceof BackendError) notify("error", e.message, e.issues);
      return false;
    }
  };
}

function PopulationsCard({ project }: { project: Project }) {
  const { run } = useStore();
  const [splitting, setSplitting] = useState<{ key: number; names: [string, string]; counts: [string, string] } | null>(null);
  const startSplit = (key: number) => {
    const base = popName(project, key);
    setSplitting({ key, names: [`${base}-1`, `${base}-2`], counts: ["", ""] });
  };
  return (
    <section className="card">
      <h2>Populations des classes</h2>
      <p className="muted small">
        Une population est une partie <strong>disjointe</strong> d'une classe (aucun nom d'élève). Une classe non découpée forme une seule population.
        Effectifs facultatifs : vide = inconnu (jamais compté comme 0) ; les effectifs connus doivent être cohérents avec celui de la classe.
      </p>
      <table className="table compact">
        <thead>
          <tr>
            <th>Classe</th>
            <th>Effectif</th>
            <th>Populations (nom, effectif)</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {project.classes.map((c) => {
            const pops = classPops(project, c.id);
            const divided = isDivided(project, c.id);
            return (
              <tr key={c.id}>
                <td>
                  <strong>{c.name}</strong>
                </td>
                <td>{c.headcount ?? <span className="muted">inconnu</span>}</td>
                <td>
                  {!divided ? (
                    <span className="muted">non découpée</span>
                  ) : (
                    <div className="pop-list">
                      {pops.map((k) => {
                        const pop = (project.populations ?? []).find((x) => x.id === k)!;
                        return (
                          <span key={k} className="pop-chip">
                            <input
                              aria-label={`Nom de ${pop.name}`}
                              defaultValue={pop.name}
                              size={8}
                              onBlur={(e) => e.target.value !== pop.name && run(() => api.updatePopulation(k, e.target.value, pop.headcount))}
                            />
                            <input
                              aria-label={`Effectif de ${pop.name}`}
                              type="number"
                              min={1}
                              placeholder="?"
                              style={{ width: "4em" }}
                              defaultValue={pop.headcount ?? ""}
                              onBlur={(e) => num(e.target.value) !== pop.headcount && run(() => api.updatePopulation(k, pop.name, num(e.target.value)))}
                            />
                            <button className="link small" onClick={() => startSplit(k)} title="Découper cette population en deux">
                              découper
                            </button>
                          </span>
                        );
                      })}
                    </div>
                  )}
                </td>
                <td>
                  {!divided ? (
                    <button className="btn small" onClick={() => startSplit(c.id)}>
                      Découper…
                    </button>
                  ) : (
                    <button className="btn small" onClick={() => run(() => api.undivideClass(c.id), `${c.name} : populations réunies.`)}>
                      Réunir
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {splitting && (
        <div className="inline-form">
          <strong>Découper {popName(project, splitting.key)} en deux populations disjointes</strong>
          {[0, 1].map((i) => (
            <label key={i}>
              Population {i + 1}
              <input
                aria-label={`Nom de la population ${i + 1}`}
                value={splitting.names[i]}
                onChange={(e) => {
                  const names = [...splitting.names] as [string, string];
                  names[i] = e.target.value;
                  setSplitting({ ...splitting, names });
                }}
              />
              <input
                aria-label={`Effectif de la population ${i + 1}`}
                type="number"
                min={1}
                placeholder="effectif ?"
                value={splitting.counts[i]}
                onChange={(e) => {
                  const counts = [...splitting.counts] as [string, string];
                  counts[i] = e.target.value;
                  setSplitting({ ...splitting, counts });
                }}
              />
            </label>
          ))}
          <p className="muted small">Les groupes qui contenaient cette population contiendront les deux nouvelles. Aucun cours n'est supprimé.</p>
          <div className="actions">
            <button className="btn" onClick={() => setSplitting(null)}>
              Annuler
            </button>
            <button
              className="btn primary"
              onClick={async () => {
                if (await run(() => api.splitPopulation(splitting.key, splitting.names, [num(splitting.counts[0]), num(splitting.counts[1])]), "Population découpée."))
                  setSplitting(null);
              }}
            >
              Découper
            </button>
          </div>
        </div>
      )}
    </section>
  );
}

function SplitAssistant({ project }: { project: Project }) {
  const { run } = useStore();
  const candidates = project.classes.filter((c) => !isDivided(project, c.id));
  const [classId, setClassId] = useState<number | null>(candidates[0]?.id ?? null);
  const cls = project.classes.find((c) => c.id === classId);
  const [names, setNames] = useState<[string, string]>(["", ""]);
  const [shorts, setShorts] = useState<[string, string]>(["", ""]);
  const [counts, setCounts] = useState<[string, string]>(["", ""]);
  useEffect(() => {
    if (!cls) return;
    setNames([`${cls.name} gr1`, `${cls.name} gr2`]);
    setShorts([`${cls.name}g1`, `${cls.name}g2`]);
    setCounts(["", ""]);
  }, [cls?.id, cls?.name]);
  if (candidates.length === 0) return null;
  return (
    <section className="card">
      <h2>Assistant : dédoubler une classe</h2>
      <p className="muted small">
        Crée deux populations complémentaires et un groupe pour chacune. Les cours existants de la classe entière restent en place ; répartissez
        ensuite les matières concernées (« Répartir une matière ») pour ne pas doubler les volumes.
      </p>
      <div className="form-grid">
        <label>
          Classe
          <select aria-label="Classe à dédoubler" value={classId ?? ""} onChange={(e) => setClassId(Number(e.target.value))}>
            {candidates.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
                {c.headcount !== null ? ` (${c.headcount} élèves)` : ""}
              </option>
            ))}
          </select>
        </label>
        {[0, 1].map((i) => (
          <label key={i}>
            Groupe {i + 1}
            <input
              aria-label={`Nom du groupe ${i + 1}`}
              value={names[i]}
              onChange={(e) => setNames((n) => (i === 0 ? [e.target.value, n[1]] : [n[0], e.target.value]))}
            />
            <input
              aria-label={`Libellé court du groupe ${i + 1}`}
              value={shorts[i]}
              size={8}
              onChange={(e) => setShorts((n) => (i === 0 ? [e.target.value, n[1]] : [n[0], e.target.value]))}
            />
            <input
              aria-label={`Effectif du groupe ${i + 1}`}
              type="number"
              min={1}
              placeholder="effectif ?"
              value={counts[i]}
              onChange={(e) => setCounts((n) => (i === 0 ? [e.target.value, n[1]] : [n[0], e.target.value]))}
            />
          </label>
        ))}
      </div>
      <button
        className="btn primary"
        disabled={!cls}
        onClick={() => cls && run(() => api.splitClassInTwo(cls.id, names, shorts, [num(counts[0]), num(counts[1])]), `${cls.name} dédoublée en deux groupes.`)}
      >
        Dédoubler
      </button>
    </section>
  );
}

function GroupForm({ project, group, onDone }: { project: Project; group: Group | null; onDone: () => void }) {
  const { run } = useStore();
  const [draft, setDraft] = useState<GroupDraft>(
    group ? { id: group.id, name: group.name, short_name: group.short_name, population_ids: groupPops(project, group) } : { id: 0, name: "", short_name: "", population_ids: [] },
  );
  const toggle = (keys: number[], on: boolean) =>
    setDraft((d) => ({ ...d, population_ids: on ? [...new Set([...d.population_ids, ...keys])] : d.population_ids.filter((k) => !keys.includes(k)) }));
  return (
    <div className="inline-form">
      <strong>{group ? `Modifier ${group.name}` : "Nouveau groupe"}</strong>
      <div className="form-grid">
        <label>
          Nom
          <input aria-label="Nom du groupe" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
        </label>
        <label>
          Libellé court
          <input aria-label="Libellé court" value={draft.short_name} size={8} onChange={(e) => setDraft({ ...draft, short_name: e.target.value })} />
        </label>
      </div>
      <fieldset className="pop-picker">
        <legend>Élèves du groupe (populations, d'une ou plusieurs classes)</legend>
        {project.classes.map((c) => {
          const pops = classPops(project, c.id);
          const all = pops.every((k) => draft.population_ids.includes(k));
          return (
            <div key={c.id} className="pop-row">
              <label className="check">
                <input type="checkbox" aria-label={`${c.name} entière`} checked={all} onChange={(e) => toggle(pops, e.target.checked)} />
                <strong>{c.name}</strong> {isDivided(project, c.id) ? "entière" : ""}
              </label>
              {isDivided(project, c.id) &&
                pops.map((k) => (
                  <label key={k} className="check">
                    <input type="checkbox" aria-label={popName(project, k)} checked={draft.population_ids.includes(k)} onChange={(e) => toggle([k], e.target.checked)} />
                    {popName(project, k)}
                    {popHeadcount(project, k) !== null ? ` (${popHeadcount(project, k)})` : ""}
                  </label>
                ))}
            </div>
          );
        })}
      </fieldset>
      <div className="actions">
        <button className="btn" onClick={onDone}>
          Annuler
        </button>
        <button
          className="btn primary"
          onClick={async () => {
            if (await run(() => api.upsertGroup(draft), group ? "Groupe modifié." : "Groupe créé.")) onDone();
          }}
        >
          Enregistrer
        </button>
      </div>
    </div>
  );
}

function TeachingsEditor({ project, group }: { project: Project; group: Group }) {
  const { run } = useStore();
  const confirmed = useConfirmed();
  const [subjectId, setSubjectId] = useState<number>(project.subjects[0]?.id ?? 0);
  const [weekly, setWeekly] = useState("1h");
  const [roomsFor, setRoomsFor] = useState<number | null>(null);
  const entries = Object.entries(group.teachings).map(([sid, t]) => ({ sid: Number(sid), t }));
  const roomSummary = (ids: number[]) =>
    ids.length === 0 ? "toutes les salles compatibles" : ids.map((id) => project.rooms.find((r) => r.id === id)?.short_name ?? "?").join(", ");
  const teacherSelect = (sid: number, value: number | null, onChange: (v: number | null) => void, label: string) => {
    const list = [...project.teachers].sort((a, b) => Number(b.subject_ids.includes(sid)) - Number(a.subject_ids.includes(sid)));
    return (
      <select aria-label={label} value={value ?? ""} onChange={(e) => onChange(e.target.value === "" ? null : Number(e.target.value))}>
        <option value="">— sans professeur —</option>
        {list.map((t) => (
          <option key={t.id} value={t.id}>
            {t.name}
            {t.subject_ids.includes(sid) ? "" : " (autre matière)"}
          </option>
        ))}
      </select>
    );
  };
  return (
    <div className="teachings">
      <table className="table compact">
        <thead>
          <tr>
            <th>Matière</th>
            <th>Volume / semaine (moyenne)</th>
            <th>Professeur</th>
            {project.rooms.length > 0 && <th>Salles autorisées</th>}
            <th></th>
          </tr>
        </thead>
        <tbody>
          {entries.map(({ sid, t }) => {
            const s = project.subjects.find((x) => x.id === sid);
            return (
              <Fragment key={sid}>
              <tr>
                <td>{s?.name ?? "?"}</td>
                <td>
                  <input
                    aria-label={`Volume ${s?.short_name} ${group.name}`}
                    defaultValue={fmtDuration(t.weekly)}
                    size={6}
                    onBlur={(e) => {
                      const m = parseDuration(e.target.value);
                      if (m !== null && m !== t.weekly) run(() => api.setGroupTeaching(group.id, sid, { ...t, weekly: m }), "Volume modifié.");
                    }}
                  />
                </td>
                <td>{teacherSelect(sid, t.teacher_id, (v) => run(() => api.setGroupTeaching(group.id, sid, { ...t, teacher_id: v }), "Professeur affecté."), `Professeur ${s?.short_name} ${group.name}`)}</td>
                {project.rooms.length > 0 && (
                  <td>
                    <span className="small">{roomSummary(t.allowed_rooms)}</span>{" "}
                    <button className="link" onClick={() => setRoomsFor(roomsFor === sid ? null : sid)}>
                      {roomsFor === sid ? "fermer" : "modifier"}
                    </button>
                  </td>
                )}
                <td>
                  <button
                    className="link danger"
                    onClick={() => confirmed((c) => api.setGroupTeaching(group.id, sid, null, c), "Retirer et supprimer ses cours", "Enseignement retiré.")}
                  >
                    retirer
                  </button>
                </td>
              </tr>
              {roomsFor === sid && (
                <tr>
                  <td colSpan={5}>
                    <AllowedRoomsPicker
                      project={project}
                      audience={{ kind: "group", id: group.id }}
                      subjectId={sid}
                      current={t.allowed_rooms}
                      label={`Salles ${s?.short_name} ${group.name}`}
                      onChange={(rooms) => run(() => api.setGroupAllowedRooms(group.id, sid, rooms), rooms.length === 0 ? "Aucune restriction de salle." : "Salles autorisées enregistrées.")}
                    />
                    <p className="muted small">
                      Les types de salles exigés par la matière, la capacité face à l'effectif du groupe et les disponibilités restent vérifiés pour chaque
                      cours ; une restriction contredite par un cours déjà placé est refusée avec l'explication.
                    </p>
                  </td>
                </tr>
              )}
              </Fragment>
            );
          })}
        </tbody>
      </table>
      <div className="inline-row">
        <select aria-label={`Matière à ajouter à ${group.name}`} value={subjectId} onChange={(e) => setSubjectId(Number(e.target.value))}>
          {project.subjects
            .filter((s) => !group.teachings[String(s.id)])
            .map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
        </select>
        <input aria-label={`Volume à ajouter à ${group.name}`} value={weekly} size={6} onChange={(e) => setWeekly(e.target.value)} />
        <button
          className="btn small"
          onClick={() => {
            const m = parseDuration(weekly);
            if (m !== null) run(() => api.setGroupTeaching(group.id, subjectId, { weekly: m, teacher_id: null, allowed_rooms: [] }), "Enseignement ajouté.");
          }}
        >
          Ajouter l'enseignement
        </button>
      </div>
      <p className="muted small">
        Volume reçu en moyenne par chaque élève du groupe. Un cours commun à plusieurs classes compte une seule fois pour le professeur et la salle.
        Pour transformer un enseignement de classe en enseignements de groupes sans doubler les heures, utilisez « Répartir une matière ».
      </p>
    </div>
  );
}

function GroupsCard({ project }: { project: Project }) {
  const confirmed = useConfirmed();
  const [editing, setEditing] = useState<Group | "new" | null>(null);
  const [open, setOpen] = useState<number | null>(null);
  const groups = project.groups ?? [];
  const short = (sid: number) => project.subjects.find((s) => s.id === sid)?.short_name ?? "?";
  return (
    <section className="card">
      <h2>Groupes</h2>
      <p className="muted small">
        Un groupe réunit des populations d'une ou de plusieurs classes. Deux groupes <strong>partagent des élèves</strong> s'ils ont une population
        commune — jamais d'après leurs noms. La composition d'un groupe n'impose aucun horaire commun : pour des séances simultanées, créez un
        alignement.
      </p>
      {groups.length === 0 ? (
        <p className="muted">Aucun groupe.</p>
      ) : (
        <table className="table compact">
          <thead>
            <tr>
              <th>Groupe</th>
              <th>Élèves</th>
              <th>Classes d'origine</th>
              <th>Effectif</th>
              <th>Partage des élèves avec</th>
              <th>Enseignements</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {groups.map((g) => {
              const n = groupHeadcount(project, g);
              const shares = sharingGroups(project, g);
              return (
                <tr key={g.id} className={open === g.id ? "selected" : ""}>
                  <td>
                    <strong>{g.name}</strong> <span className="muted small">({g.short_name})</span>
                  </td>
                  <td>{groupPops(project, g).map((k) => popName(project, k)).join(", ")}</td>
                  <td>{groupClasses(project, g).map((c) => project.classes.find((x) => x.id === c)?.name).join(", ")}</td>
                  <td>{n ?? <span className="muted">inconnu</span>}</td>
                  <td>{shares.length === 0 ? <span className="muted">aucun</span> : shares.map((x) => x.name).join(", ")}</td>
                  <td>
                    {Object.entries(g.teachings)
                      .map(([sid, t]) => `${short(Number(sid))} ${fmtDuration(t.weekly)}`)
                      .join(" · ") || <span className="muted">aucun</span>}
                  </td>
                  <td className="nowrap">
                    <button className="link" onClick={() => setOpen(open === g.id ? null : g.id)}>
                      enseignements
                    </button>{" "}
                    <button className="link" onClick={() => setEditing(g)}>
                      modifier
                    </button>{" "}
                    <button className="link danger" onClick={() => confirmed((c) => api.deleteGroup(g.id, c), "Supprimer le groupe", "Groupe supprimé.")}>
                      supprimer
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {open !== null && groups.find((g) => g.id === open) && (
        <div className="inline-form">
          <strong>Enseignements de {groups.find((g) => g.id === open)!.name}</strong>
          <TeachingsEditor project={project} group={groups.find((g) => g.id === open)!} />
        </div>
      )}
      {editing ? (
        <GroupForm key={editing === "new" ? "new" : editing.id} project={project} group={editing === "new" ? null : editing} onDone={() => setEditing(null)} />
      ) : (
        <button className="btn" onClick={() => setEditing("new")}>
          Nouveau groupe
        </button>
      )}
    </section>
  );
}

function SplitTeachingCard({ project }: { project: Project }) {
  const { run } = useStore();
  const [classId, setClassId] = useState<number>(project.classes[0]?.id ?? 0);
  const [subjectId, setSubjectId] = useState<number>(project.subjects[0]?.id ?? 0);
  const [classWeekly, setClassWeekly] = useState("0h");
  const [parts, setParts] = useState<Record<number, { on: boolean; weekly: string; teacher: number | null }>>({});
  const cls = project.classes.find((c) => c.id === classId);
  const subject = project.subjects.find((s) => s.id === subjectId);
  const groups = useMemo(() => (cls ? groupsOfClass(project, cls.id) : []), [project, cls]);
  // Point de départ : le volume actuel de la classe entière.
  useEffect(() => {
    if (!cls || !subject) return;
    setClassWeekly(fmtDuration(cls.overrides[String(subject.id)] ?? subject.volumes[cls.level] ?? 0));
    setParts({});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [classId, subjectId]);
  if (!cls || !subject) return null;
  const programme = subject.volumes[cls.level] ?? 0;
  const current = cls.overrides[String(subject.id)] ?? programme;
  const partOf = (g: Group) => parts[g.id] ?? { on: false, weekly: "1h", teacher: g.teachings[String(subject.id)]?.teacher_id ?? null };
  const cw = parseDuration(classWeekly) ?? 0;
  // Aperçu arithmétique : heures reçues par chaque population de la classe.
  const preview = classPops(project, cls.id).map((k) => {
    let total = cw;
    for (const g of groups) {
      const p = partOf(g);
      if (p.on && groupPops(project, g).includes(k)) total += parseDuration(p.weekly) ?? 0;
      else if (!p.on && groupPops(project, g).includes(k)) total += g.teachings[String(subject.id)]?.weekly ?? 0;
    }
    return { k, total };
  });
  return (
    <section className="card">
      <h2>Répartir une matière entre classe entière et groupes</h2>
      <p className="muted small">
        Remplacement explicite : le volume de la classe entière est remplacé par la valeur saisie et chaque groupe coché reçoit son volume. Exemple :
        1h en classe entière + 30 min en moyenne par semaine en groupe = 1h30 par élève.
      </p>
      <div className="form-grid">
        <label>
          Classe
          <select aria-label="Classe à répartir" value={classId} onChange={(e) => setClassId(Number(e.target.value))}>
            {project.classes.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Matière
          <select aria-label="Matière à répartir" value={subjectId} onChange={(e) => setSubjectId(Number(e.target.value))}>
            {project.subjects.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Classe entière (par semaine)
          <input aria-label="Volume classe entière" value={classWeekly} size={6} onChange={(e) => setClassWeekly(e.target.value)} />
        </label>
      </div>
      <p className="small">
        Prévu au niveau {cls.level} : {fmtDuration(programme)} · actuellement en classe entière : {fmtDuration(current)}
      </p>
      {groups.length === 0 ? (
        <p className="muted small">Aucun groupe ne contient d'élèves de {cls.name}.</p>
      ) : (
        <table className="table compact">
          <tbody>
            {groups.map((g) => {
              const p = partOf(g);
              const set = (v: Partial<typeof p>) => setParts({ ...parts, [g.id]: { ...p, ...v } });
              return (
                <tr key={g.id}>
                  <td>
                    <label className="check">
                      <input type="checkbox" aria-label={`Répartir vers ${g.name}`} checked={p.on} onChange={(e) => set({ on: e.target.checked })} />
                      {g.name}
                    </label>
                  </td>
                  <td>
                    <input aria-label={`Volume ${g.name}`} value={p.weekly} size={6} disabled={!p.on} onChange={(e) => set({ weekly: e.target.value })} />
                  </td>
                  <td>
                    <select aria-label={`Professeur ${g.name}`} value={p.teacher ?? ""} disabled={!p.on} onChange={(e) => set({ teacher: e.target.value === "" ? null : Number(e.target.value) })}>
                      <option value="">— sans professeur —</option>
                      {project.teachers
                        .filter((t) => t.subject_ids.includes(subject.id))
                        .map((t) => (
                          <option key={t.id} value={t.id}>
                            {t.name}
                          </option>
                        ))}
                    </select>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      <p className="small">
        Heures reçues par élève après répartition :{" "}
        {preview.map(({ k, total }) => (
          <span key={k} className={total === programme ? "ok-text" : "warn-text"}>
            {popName(project, k)} {fmtDuration(total)}{" "}
          </span>
        ))}
      </p>
      <button
        className="btn primary"
        onClick={() =>
          run(
            () =>
              api.splitTeaching(
                cls.id,
                subject.id,
                cw,
                groups.filter((g) => partOf(g).on).map((g) => ({ group_id: g.id, weekly: parseDuration(partOf(g).weekly) ?? 0, teacher_id: partOf(g).teacher })),
              ),
            `${subject.name} répartie pour ${cls.name}.`,
          )
        }
      >
        Appliquer la répartition
      </button>
    </section>
  );
}

const EMPTY_ALIGNMENT: Alignment = { id: 0, name: "", members: [], duration: 60, weeks: "both", sessions: 1 };

function AlignmentForm({ project, initial, onDone }: { project: Project; initial: Alignment; onDone: () => void }) {
  const { run } = useStore();
  const [a, setA] = useState<Alignment>(initial);
  const [problems, setProblems] = useState<string[]>([]);
  useEffect(() => {
    if (a.members.length === 0) return setProblems([]);
    api.alignmentProblems(a).then(setProblems).catch(() => setProblems([]));
  }, [a]);
  const audiences: Audience[] = [
    ...(project.groups ?? []).map((g) => ({ kind: "group" as const, id: g.id })),
    ...project.classes.map((c) => ({ kind: "class" as const, id: c.id })),
  ];
  const key = (x: Audience) => `${x.kind}-${x.id}`;
  const setMember = (i: number, m: TeachingRef) => setA({ ...a, members: a.members.map((x, k) => (k === i ? m : x)) });
  return (
    <div className="inline-form">
      <strong>{a.id ? `Modifier ${initial.name}` : "Nouvel alignement"}</strong>
      <div className="form-grid">
        <label>
          Nom
          <input aria-label="Nom de l'alignement" value={a.name} onChange={(e) => setA({ ...a, name: e.target.value })} />
        </label>
        <label>
          Durée
          <select aria-label="Durée de l'alignement" value={a.duration} onChange={(e) => setA({ ...a, duration: Number(e.target.value) })}>
            {[30, 60, 90, 120, 180].map((m) => (
              <option key={m} value={m}>
                {fmtDuration(m)}
              </option>
            ))}
          </select>
        </label>
        <label>
          Semaines
          <select aria-label="Semaines de l'alignement" value={a.weeks} onChange={(e) => setA({ ...a, weeks: e.target.value as WeekPattern })}>
            {(["both", "even", "odd"] as WeekPattern[]).map((w) => (
              <option key={w} value={w}>
                {weekPatternLabel(w)}
              </option>
            ))}
          </select>
        </label>
        <label>
          Séances sur le cycle
          <input aria-label="Nombre de séances" type="number" min={1} value={a.sessions} onChange={(e) => setA({ ...a, sessions: Math.max(1, Number(e.target.value)) })} />
        </label>
      </div>
      <table className="table compact">
        <tbody>
          {a.members.map((m, i) => (
            <tr key={i}>
              <td>
                <select
                  aria-label={`Public ${i + 1}`}
                  value={key(m.audience)}
                  onChange={(e) => setMember(i, { ...m, audience: audiences.find((x) => key(x) === e.target.value)! })}
                >
                  {audiences.map((x) => (
                    <option key={key(x)} value={key(x)}>
                      {x.kind === "class" ? "Classe " : ""}
                      {audienceName(project, x)}
                    </option>
                  ))}
                </select>
              </td>
              <td>
                <select aria-label={`Matière ${i + 1}`} value={m.subject_id} onChange={(e) => setMember(i, { ...m, subject_id: Number(e.target.value) })}>
                  {project.subjects.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name}
                    </option>
                  ))}
                </select>
              </td>
              <td>
                <button className="link danger" onClick={() => setA({ ...a, members: a.members.filter((_, k) => k !== i) })}>
                  retirer
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <button
        className="btn small"
        onClick={() => audiences[0] && setA({ ...a, members: [...a.members, { audience: audiences[0], subject_id: project.subjects[0]?.id ?? 0 }] })}
      >
        Ajouter un enseignement
      </button>
      {problems.length > 0 && (
        <ul className="issue-list">
          {problems.map((p, i) => (
            <li key={i} className="issue issue-error">
              <span className="issue-code">Contradiction</span>
              <span>{p}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="actions">
        <button className="btn" onClick={onDone}>
          Annuler
        </button>
        <button
          className="btn primary"
          onClick={async () => {
            if (await run(() => api.upsertAlignment(a), a.id ? "Alignement modifié." : "Alignement créé.")) onDone();
          }}
        >
          Enregistrer
        </button>
      </div>
    </div>
  );
}

function AlignmentsCard({ project }: { project: Project }) {
  const { run } = useStore();
  const [editing, setEditing] = useState<Alignment | null>(null);
  const [placing, setPlacing] = useState<{ id: number; day: number; start: number } | null>(null);
  const list = project.alignments ?? [];
  const days = project.settings.days.filter((d) => d.enabled);
  const label = (m: TeachingRef) => `${project.subjects.find((s) => s.id === m.subject_id)?.short_name ?? "?"} — ${audienceName(project, m.audience)}`;
  const placed = (id: number) => new Set(project.lessons.filter((l) => l.align_id === id).map((l) => `${l.day}-${l.start}-${l.duration}-${l.weeks}`)).size;
  return (
    <section className="card">
      <h2>Alignements (séances simultanées)</h2>
      <p className="muted small">
        Des séances alignées ont le même jour, la même heure de début, la même durée et les mêmes semaines (dédoublement, barrette de langues).
        Elles sont placées, déplacées, verrouillées et supprimées ensemble. Les publics doivent être disjoints et les professeurs différents : toute
        contradiction est expliquée.
      </p>
      {list.length === 0 ? (
        <p className="muted">Aucun alignement.</p>
      ) : (
        <table className="table compact">
          <thead>
            <tr>
              <th>Alignement</th>
              <th>Enseignements</th>
              <th>Séances</th>
              <th>Placées</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {list.map((a) => (
              <tr key={a.id}>
                <td>
                  <strong>{a.name}</strong>
                </td>
                <td>{a.members.map(label).join(" ∥ ")}</td>
                <td>
                  {a.sessions} × {fmtDuration(a.duration)}, {weekPatternLabel(a.weeks)}
                </td>
                <td>
                  {placed(a.id)} / {a.sessions}
                </td>
                <td className="nowrap">
                  <button className="link" onClick={() => setPlacing({ id: a.id, day: days[0]?.day ?? 0, start: 8 * 60 })}>
                    placer une séance
                  </button>{" "}
                  <button className="link" onClick={() => setEditing(a)}>
                    modifier
                  </button>{" "}
                  <button className="link danger" onClick={() => run(() => api.deleteAlignment(a.id), "Alignement supprimé ; ses séances restent en place.")}>
                    supprimer
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {placing && (
        <div className="inline-row">
          <span>Séance alignée :</span>
          <select aria-label="Jour de la séance alignée" value={placing.day} onChange={(e) => setPlacing({ ...placing, day: Number(e.target.value) })}>
            {days.map((d) => (
              <option key={d.day} value={d.day}>
                {DAY_NAMES[d.day]}
              </option>
            ))}
          </select>
          <select aria-label="Début de la séance alignée" value={placing.start} onChange={(e) => setPlacing({ ...placing, start: Number(e.target.value) })}>
            {timeOptions(6 * 60, 20 * 60, project.settings.grid_step).map((t) => (
              <option key={t} value={t}>
                {fmtTime(t)}
              </option>
            ))}
          </select>
          <button
            className="btn small primary"
            onClick={async () => {
              if (await run(() => api.addAlignedSession(placing.id, placing.day, placing.start), "Séance alignée placée.")) setPlacing(null);
            }}
          >
            Placer
          </button>
          <button className="btn small" onClick={() => setPlacing(null)}>
            Annuler
          </button>
        </div>
      )}
      {editing ? (
        <AlignmentForm key={editing.id || "new"} project={project} initial={editing} onDone={() => setEditing(null)} />
      ) : (
        <button className="btn" onClick={() => setEditing(EMPTY_ALIGNMENT)}>
          Nouvel alignement
        </button>
      )}
    </section>
  );
}

function PopulationHours({ state }: { state: StateView }) {
  const project = state.project;
  const pops = state.report.populations ?? [];
  const classes = project.classes.filter((c) => isDivided(project, c.id) || groupsOfClass(project, c.id).length > 0);
  if (classes.length === 0) return null;
  return (
    <section className="card">
      <h2>Heures reçues par population</h2>
      <p className="muted small">
        Par élève et par semaine (moyenne) : classe entière + groupes qui contiennent la population. Deux cours parallèles de groupes différents ne
        s'additionnent pas. En orange : différent du volume prévu au niveau.
      </p>
      {classes.map((c) => {
        const mine = pops.filter((p) => p.class_id === c.id);
        const subjects = project.subjects.filter((s) => mine.some((p) => p.subjects.some((x) => x.subject_id === s.id)));
        return (
          <table key={c.id} className="table compact">
            <thead>
              <tr>
                <th>{c.name}</th>
                {mine.map((p) => (
                  <th key={p.pop}>{p.name}</th>
                ))}
                <th>Prévu</th>
              </tr>
            </thead>
            <tbody>
              {subjects.map((s) => {
                const programme = s.volumes[c.level] ?? 0;
                return (
                  <tr key={s.id}>
                    <td>{s.name}</td>
                    {mine.map((p) => {
                      const v = p.subjects.find((x) => x.subject_id === s.id);
                      const w = v?.weekly_expected ?? 0;
                      return (
                        <td key={p.pop} className={w === programme ? "" : "warn-text"} title={v ? `placé : ${fmtDuration(v.cycle_placed)} sur le cycle` : undefined}>
                          {fmtDuration(w)}
                        </td>
                      );
                    })}
                    <td className="muted">{fmtDuration(programme)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        );
      })}
    </section>
  );
}

export function GroupsScreen() {
  const { state } = useStore();
  if (!state) return null;
  const project = state.project;
  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Groupes</h1>
      </header>
      <section className="card info">
        <p className="small">
          <strong>Modèle sans données nominatives.</strong> Chaque classe peut être découpée en populations élémentaires disjointes (par exemple 6A-1 et
          6A-2). Un groupe réunit une ou plusieurs populations, éventuellement de plusieurs classes (un groupe de langue peut réunir 6A-1 et 6B-2). Deux
          cours simultanés sont autorisés si leurs populations sont disjointes, et interdits s'ils en partagent une (la classe entière contient toutes ses
          populations). Pour des découpages différents selon les matières (langues et sciences), découpez les populations jusqu'à leurs intersections :
          l'application n'invente jamais quels élèves se recoupent.
        </p>
      </section>
      <PopulationsCard project={project} />
      <SplitAssistant project={project} />
      <GroupsCard project={project} />
      <SplitTeachingCard project={project} />
      <AlignmentsCard project={project} />
      <PopulationHours state={state} />
    </div>
  );
}
