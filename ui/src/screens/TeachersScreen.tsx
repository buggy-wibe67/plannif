import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { Teacher } from "../api/types";
import { AvailabilityEditor } from "../components/AvailabilityEditor";
import { TeacherServicePanel } from "../components/TeacherServicePanel";
import { useStore } from "../store";
import { fmtDuration, parseDuration } from "../util/time";

const EMPTY: Teacher = { id: 0, name: "", short_name: "", subject_ids: [], service_target: null, unavailable_even: [], unavailable_odd: [], home_room: null };

function TeacherEditor({ teacher, onDone }: { teacher: Teacher; onDone: (id: number | null) => void }) {
  const { state, run, confirm, notify } = useStore();
  const project = state!.project;
  const [draft, setDraft] = useState<Teacher>(teacher);
  const [target, setTarget] = useState(teacher.service_target !== null ? fmtDuration(teacher.service_target) : "");
  useEffect(() => {
    setDraft(teacher);
    setTarget(teacher.service_target !== null ? fmtDuration(teacher.service_target) : "");
  }, [teacher]);
  const changed = JSON.stringify(draft) !== JSON.stringify(teacher) || target !== (teacher.service_target !== null ? fmtDuration(teacher.service_target) : "");

  const save = async () => {
    const t = parseDuration(target);
    if (t !== null && Number.isNaN(t)) {
      notify("error", `Objectif de service « ${target} » non reconnu (exemple : 18h).`);
      return;
    }
    const before = new Set(project.teachers.map((x) => x.id));
    let newId: number | null = null;
    const ok = await run(async () => {
      const s = await api.upsertTeacher({ ...draft, service_target: t });
      newId = s.project.teachers.find((x) => !before.has(x.id))?.id ?? draft.id;
      return s;
    }, draft.id ? "Professeur enregistré. Les cours sont revalidés." : "Professeur ajouté.");
    if (ok) onDone(newId);
  };

  const remove = async () => {
    const n = project.classes.reduce((a, c) => a + Object.values(c.assignments).filter((t) => t === teacher.id).length, 0);
    const msg = n > 0 ? `Supprimer ${teacher.name} ? Ses ${n} affectation(s) seront retirées (les cours restent, sans professeur).` : `Supprimer ${teacher.name} ?`;
    if (await confirm(msg, "Supprimer", true)) {
      if (await run(() => api.deleteTeacher(teacher.id, true), "Professeur supprimé.")) onDone(null);
    }
  };

  return (
    <section className="card">
      <h2>{draft.id ? `Modifier ${teacher.name}` : "Nouveau professeur"}</h2>
      <div className="form-grid">
        <label>
          Nom
          <input value={draft.name} autoFocus={!draft.id} placeholder="Mme Martin" onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
        </label>
        <label>
          Libellé court
          <input value={draft.short_name} placeholder="MAR" maxLength={8} onChange={(e) => setDraft({ ...draft, short_name: e.target.value })} />
        </label>
        <label>
          Objectif de service hebdomadaire (facultatif)
          <input value={target} placeholder="ex. 18h" onChange={(e) => setTarget(e.target.value)} />
        </label>
        <label>
          Salle attitrée (facultative)
          <select
            aria-label="Salle attitrée"
            value={draft.home_room ?? ""}
            onChange={(e) => setDraft({ ...draft, home_room: e.target.value === "" ? null : Number(e.target.value) })}
          >
            <option value="">Aucune</option>
            {project.rooms.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
                {r.active ? "" : " (inactive)"}
              </option>
            ))}
          </select>
          <span className="small muted">
            Préférence : essayée d'abord quand elle convient ; une autre salle reste possible (type, capacité, salle imposée et disponibilités priment).
            Plusieurs professeurs peuvent la partager, jamais en même temps.
          </span>
        </label>
      </div>
      <h3>Matières enseignées</h3>
      <div className="chips">
        {project.subjects.map((s) => (
          <label key={s.id} className={`chip ${draft.subject_ids.includes(s.id) ? "on" : ""}`}>
            <input
              type="checkbox"
              checked={draft.subject_ids.includes(s.id)}
              onChange={(e) =>
                setDraft({ ...draft, subject_ids: e.target.checked ? [...draft.subject_ids, s.id] : draft.subject_ids.filter((x) => x !== s.id) })
              }
            />
            <span className="swatch" style={{ background: s.color }} /> {s.name}
          </label>
        ))}
      </div>
      <h3>Disponibilités</h3>
      <AvailabilityEditor
        settings={project.settings}
        even={draft.unavailable_even}
        odd={draft.unavailable_odd}
        onChange={(even, odd) => setDraft((d) => ({ ...d, unavailable_even: even, unavailable_odd: odd }))}
      />
      <div className="modal-actions">
        {draft.id !== 0 && (
          <button className="btn danger-outline" style={{ marginRight: "auto" }} onClick={remove}>
            Supprimer
          </button>
        )}
        <button className="btn" onClick={() => onDone(draft.id || null)}>
          {changed ? "Annuler" : "Fermer"}
        </button>
        <button className="btn primary" disabled={!changed || !draft.name.trim() || !draft.short_name.trim()} onClick={save}>
          Enregistrer
        </button>
      </div>
    </section>
  );
}

export function TeachersScreen() {
  const { state } = useStore();
  const [selected, setSelected] = useState<number | null>(null);
  const [creating, setCreating] = useState(false);
  if (!state) return null;
  const project = state.project;
  const teacher = creating ? EMPTY : (project.teachers.find((t) => t.id === selected) ?? null);
  const subjectNames = (t: Teacher) => t.subject_ids.map((id) => project.subjects.find((s) => s.id === id)?.short_name ?? "?").join(", ");

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Professeurs</h1>
        <div className="actions">
          <button
            className="btn primary"
            onClick={() => {
              setCreating(true);
              setSelected(null);
            }}
          >
            Ajouter un professeur
          </button>
        </div>
      </header>
      <div className="two-columns teachers-layout">
        <div>
          <section className="card">
            {project.teachers.length === 0 ? (
              <p className="muted">
                Aucun professeur. Sans professeur, le projet reste utilisable en mode « classes seules ». Ajoutez des professeurs puis affectez-les aux
                enseignements (écran « Affectations »).
              </p>
            ) : (
              <table className="table compact clickable">
                <thead>
                  <tr>
                    <th>Court</th>
                    <th>Nom</th>
                    <th>Matières</th>
                    <th>Objectif</th>
                    <th>Salle attitrée</th>
                  </tr>
                </thead>
                <tbody>
                  {project.teachers.map((t) => (
                    <tr
                      key={t.id}
                      className={t.id === selected ? "row-active" : ""}
                      onClick={() => {
                        setSelected(t.id);
                        setCreating(false);
                      }}
                    >
                      <td>
                        <strong>{t.short_name}</strong>
                      </td>
                      <td>{t.name}</td>
                      <td className="small">{subjectNames(t) || <span className="muted">aucune</span>}</td>
                      <td>{t.service_target !== null ? fmtDuration(t.service_target) : "—"}</td>
                      <td>{t.home_room !== null ? (project.rooms.find((r) => r.id === t.home_room)?.short_name ?? "?") : "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
          <TeacherServicePanel />
        </div>
        <div>
          {teacher ? (
            <TeacherEditor
              key={teacher.id}
              teacher={teacher}
              onDone={(id) => {
                setCreating(false);
                setSelected(id);
              }}
            />
          ) : (
            <p className="muted">Sélectionnez un professeur pour le modifier.</p>
          )}
        </div>
      </div>
    </div>
  );
}
