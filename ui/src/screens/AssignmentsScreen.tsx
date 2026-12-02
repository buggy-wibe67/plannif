import { useMemo, useState } from "react";
import { api } from "../api/client";
import type { Class, Subject } from "../api/types";
import { TeacherServicePanel } from "../components/TeacherServicePanel";
import { useStore } from "../store";
import { fmtDuration } from "../util/time";

function expected(c: Class, s: Subject): number {
  const ov = c.overrides[String(s.id)];
  return ov !== undefined ? ov : (s.volumes[c.level] ?? 0);
}

function BulkAssign() {
  const { state, run } = useStore();
  const project = state!.project;
  const [teacherId, setTeacherId] = useState<number>(project.teachers[0]?.id ?? 0);
  const teacher = project.teachers.find((t) => t.id === teacherId);
  const subjects = teacher ? project.subjects.filter((s) => teacher.subject_ids.includes(s.id)) : [];
  const [subjectId, setSubjectId] = useState<number>(subjects[0]?.id ?? 0);
  const sid = subjects.some((s) => s.id === subjectId) ? subjectId : (subjects[0]?.id ?? 0);
  const subject = project.subjects.find((s) => s.id === sid);
  const [classIds, setClassIds] = useState<number[]>([]);
  if (!teacher) return null;
  const eligible = subject ? project.classes.filter((c) => expected(c, subject) > 0) : [];
  return (
    <section className="card subtle">
      <h2>Affecter un professeur à plusieurs classes</h2>
      <div className="inline-form">
        <select value={teacherId} onChange={(e) => setTeacherId(Number(e.target.value))} aria-label="Professeur">
          {project.teachers.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
        {subjects.length === 0 ? (
          <span className="muted small">Ce professeur n'a aucune matière : complétez sa fiche dans « Professeurs ».</span>
        ) : (
          <select value={sid} onChange={(e) => setSubjectId(Number(e.target.value))} aria-label="Matière">
            {subjects.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        )}
      </div>
      {subject && (
        <div className="chips" style={{ marginTop: 8 }}>
          {eligible.map((c) => {
            const current = c.assignments[String(subject.id)];
            const other = current !== undefined && current !== teacher.id ? project.teachers.find((t) => t.id === current)?.short_name : null;
            return (
              <label key={c.id} className={`chip ${classIds.includes(c.id) ? "on" : ""}`}>
                <input
                  type="checkbox"
                  checked={classIds.includes(c.id)}
                  onChange={(e) => setClassIds(e.target.checked ? [...classIds, c.id] : classIds.filter((x) => x !== c.id))}
                />
                {c.name}
                {current === teacher.id && " ✓"}
                {other && <span className="muted small"> (actuellement {other})</span>}
              </label>
            );
          })}
          <button
            className="btn small primary"
            disabled={classIds.length === 0}
            onClick={async () => {
              if (await run(() => api.assignMany(teacher.id, subject.id, classIds), `${teacher.name} affecté(e) en ${subject.name}.`)) setClassIds([]);
            }}
          >
            Affecter
          </button>
        </div>
      )}
    </section>
  );
}

export function AssignmentsScreen() {
  const { state, run, setScreen } = useStore();
  const project = state?.project;
  const subjects = useMemo(
    () => (project ? project.subjects.filter((s) => project.classes.some((c) => expected(c, s) > 0)) : []),
    [project],
  );
  if (!state || !project) return null;
  const { report } = state;
  const incompatible = report.issues.filter((i) => i.code === "AFFECTATION_INCOMPATIBLE");
  const name = (id: number) => project.subjects.find((s) => s.id === id)?.name ?? "?";
  const cls = (id: number) => project.classes.find((c) => c.id === id)?.name ?? "?";

  if (project.teachers.length === 0) {
    return (
      <div className="screen">
        <h1>Affectations</h1>
        <p className="muted">
          Aucun professeur. Créez d'abord des professeurs dans l'écran{" "}
          <button className="link" onClick={() => setScreen("teachers")}>
            Professeurs
          </button>
          . Les affectations ne sont jamais créées automatiquement.
        </p>
      </div>
    );
  }

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Affectations</h1>
        <span className={`badge ${report.teachers_ready ? "badge-complete" : "badge-incomplete"}`}>
          {report.teachers_ready ? "Affectations complètes" : `${report.unassigned.length} enseignement(s) sans professeur`}
        </span>
      </header>
      <p className="muted">
        Chaque enseignement d'une classe (matière) est assuré par un seul professeur. Les affectations ne sont jamais créées automatiquement.
      </p>

      <BulkAssign />

      {incompatible.length > 0 && (
        <section className="card">
          <h2>Affectations incompatibles ({incompatible.length})</h2>
          <ul className="issue-list">
            {incompatible.map((i, k) => {
              const t = project.teachers.find((x) => x.id === i.teacher_ids[0]);
              const sid = i.subject_ids[0];
              const cid = i.class_ids[0];
              return (
                <li key={k} className="issue issue-error">
                  <span>{i.message}</span>
                  {t && (
                    <span className="row-actions">
                      <button className="btn small" onClick={() => run(() => api.upsertTeacher({ ...t, subject_ids: [...t.subject_ids, sid] }), "Matière ajoutée au professeur.")}>
                        Ajouter {name(sid)} à {t.short_name}
                      </button>
                      <button className="btn small" onClick={() => run(() => api.setAssignment(cid, sid, null), "Affectation retirée.")}>
                        Retirer l'affectation
                      </button>
                    </span>
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      )}

      <section className="card">
        <h2>Affectations par classe</h2>
        <div className="matrix-scroll">
          <table className="table compact assign-matrix">
            <thead>
              <tr>
                <th>Classe</th>
                {subjects.map((s) => (
                  <th key={s.id} title={s.name}>
                    <span className="swatch" style={{ background: s.color }} /> {s.short_name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {project.classes.map((c) => (
                <tr key={c.id}>
                  <td>
                    <strong>{c.name}</strong>
                  </td>
                  {subjects.map((s) => {
                    const vol = expected(c, s);
                    if (vol === 0) return <td key={s.id} className="muted center">—</td>;
                    const current = c.assignments[String(s.id)];
                    const t = project.teachers.find((x) => x.id === current);
                    const bad = t && !t.subject_ids.includes(s.id);
                    const able = project.teachers.filter((x) => x.subject_ids.includes(s.id));
                    const others = project.teachers.filter((x) => !x.subject_ids.includes(s.id));
                    return (
                      <td key={s.id} className={current === undefined ? "cell-missing" : bad ? "cell-bad" : ""} title={`${c.name} – ${s.name} (${fmtDuration(vol)} / semaine)`}>
                        <select
                          value={current ?? ""}
                          aria-label={`Professeur de ${s.name} en ${c.name}`}
                          onChange={(e) => run(() => api.setAssignment(c.id, s.id, e.target.value === "" ? null : Number(e.target.value)))}
                        >
                          <option value="">—</option>
                          <optgroup label={`Enseignent ${s.short_name}`}>
                            {able.map((x) => (
                              <option key={x.id} value={x.id}>
                                {x.short_name}
                              </option>
                            ))}
                          </optgroup>
                          {others.length > 0 && (
                            <optgroup label="Autres (matière non déclarée)">
                              {others.map((x) => (
                                <option key={x.id} value={x.id}>
                                  {x.short_name} ⚠
                                </option>
                              ))}
                            </optgroup>
                          )}
                        </select>
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <div className="two-columns">
        <section className="card">
          <h2>Affectations par professeur</h2>
          <table className="table compact">
            <tbody>
              {report.teachers.map((t) => {
                const teacher = project.teachers.find((x) => x.id === t.teacher_id);
                const bySubject = new Map<number, string[]>();
                for (const a of t.assignments) bySubject.set(a.subject_id, [...(bySubject.get(a.subject_id) ?? []), cls(a.class_id)]);
                return (
                  <tr key={t.teacher_id}>
                    <td>
                      <strong>{teacher?.name}</strong>
                    </td>
                    <td className="small">
                      {bySubject.size === 0 ? (
                        <span className="muted">aucune affectation</span>
                      ) : (
                        [...bySubject.entries()].map(([sid, classes]) => (
                          <div key={sid}>
                            {name(sid)} : {classes.join(", ")}
                          </div>
                        ))
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </section>
        <section className="card">
          <h2>Enseignements sans professeur ({report.unassigned.length})</h2>
          {report.unassigned.length === 0 ? (
            <p className="ok-text">Tous les enseignements ont un professeur.</p>
          ) : (
            <ul className="plain-list small unassigned-list">
              {report.unassigned.map((u, k) => (
                <li key={k}>
                  {u.group_id ? `Groupe ${(state!.project.groups ?? []).find((g) => g.id === u.group_id)?.name ?? "?"} (écran Groupes)` : cls(u.class_id)} — {name(u.subject_id)} ({fmtDuration(u.weekly)} / semaine)
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
      <TeacherServicePanel />
    </div>
  );
}
