import { useState } from "react";
import { api } from "../api/client";
import { LEVELS, type Class } from "../api/types";
import { StatusBadge } from "../App";
import { useStore } from "../store";
import { fmtDuration, parseDuration } from "../util/time";

function ClassRow({ c, selected, onSelect }: { c: Class; selected: boolean; onSelect: () => void }) {
  const { state, run, confirm } = useStore();
  const [name, setName] = useState(c.name);
  const [count, setCount] = useState(c.headcount === null ? "" : String(c.headcount));
  const commitCount = () => {
    const t = count.trim();
    const v = t === "" ? null : Number(t);
    if (v !== null && (!Number.isInteger(v) || v <= 0)) {
      setCount(c.headcount === null ? "" : String(c.headcount));
      return;
    }
    if (v !== c.headcount) run(() => api.setClassHeadcount(c.id, v)).then((ok) => !ok && setCount(c.headcount === null ? "" : String(c.headcount)));
  };
  const lessons = state!.project.lessons.filter((l) => l.class_id === c.id).length;
  const report = state!.report.classes.find((r) => r.class_id === c.id);

  const rename = () => {
    if (name.trim() && name !== c.name) run(() => api.renameClass(c.id, name)).then((ok) => !ok && setName(c.name));
    else setName(c.name);
  };

  const remove = async () => {
    if (lessons > 0) {
      const ok = await confirm(`La classe ${c.name} a ${lessons} cours. Sa suppression effacera ces cours. Continuer ?`, "Supprimer la classe et ses cours", true);
      if (!ok) return;
      run(() => api.deleteClass(c.id, true), `Classe ${c.name} supprimée.`);
    } else {
      run(() => api.deleteClass(c.id, false), `Classe ${c.name} supprimée.`);
    }
  };

  return (
    <tr className={selected ? "row-active" : ""} onClick={onSelect}>
      <td>
        <input
          className="inline-input"
          value={name}
          aria-label={`Nom de la classe ${c.name}`}
          onChange={(e) => setName(e.target.value)}
          onBlur={rename}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        />
      </td>
      <td>
        <input
          className="inline-input narrow"
          value={count}
          placeholder="?"
          title="Effectif (facultatif) : laisser vide si inconnu"
          aria-label={`Effectif de ${c.name}`}
          inputMode="numeric"
          onClick={(e) => e.stopPropagation()}
          onChange={(e) => setCount(e.target.value)}
          onBlur={commitCount}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        />
      </td>
      <td>{lessons}</td>
      <td>{report && <StatusBadge status={report.status} />}</td>
      <td className="muted small">{report ? `${fmtDuration(report.total_remaining)} restantes / cycle` : ""}</td>
      <td className="row-actions">
        <button className="btn small danger-outline" onClick={(e) => (e.stopPropagation(), remove())}>
          Supprimer
        </button>
      </td>
    </tr>
  );
}

function OverridesPanel({ c }: { c: Class }) {
  const { state, run, notify } = useStore();
  const project = state!.project;
  const [drafts, setDrafts] = useState<Record<number, string>>({});

  const commit = (subjectId: number, text: string) => {
    const v = parseDuration(text);
    if (v === null) {
      run(() => api.setClassOverride(c.id, subjectId, null));
    } else if (Number.isNaN(v)) {
      notify("error", `Durée « ${text} » non reconnue. Exemples : 4h30, 1h, 30 min.`);
      return;
    } else {
      run(() => api.setClassOverride(c.id, subjectId, v));
    }
    setDrafts((d) => {
      const n = { ...d };
      delete n[subjectId];
      return n;
    });
  };

  return (
    <section className="card">
      <h2>Volumes spécifiques de la classe {c.name}</h2>
      <p className="muted small">
        Laissez vide pour utiliser le volume du niveau ({c.level}). Saisissez « 0 » pour indiquer qu'une matière n'est pas enseignée dans cette
        classe. Volumes hebdomadaires moyens.
      </p>
      <table className="table compact">
        <thead>
          <tr>
            <th>Matière</th>
            <th>Niveau {c.level}</th>
            <th>Volume de la classe</th>
          </tr>
        </thead>
        <tbody>
          {project.subjects.map((s) => {
            const levelVol = s.volumes[c.level];
            const ov = c.overrides[String(s.id)];
            const value = drafts[s.id] ?? (ov !== undefined ? fmtDuration(ov) : "");
            return (
              <tr key={s.id}>
                <td>
                  <span className="swatch" style={{ background: s.color }} /> {s.name}
                </td>
                <td className="muted">{levelVol !== undefined ? fmtDuration(levelVol) : "—"}</td>
                <td>
                  <input
                    className={`inline-input narrow ${ov !== undefined ? "overridden" : ""}`}
                    value={value}
                    placeholder="niveau"
                    aria-label={`Volume de ${s.name} pour ${c.name}`}
                    onChange={(e) => setDrafts({ ...drafts, [s.id]: e.target.value })}
                    onBlur={(e) => drafts[s.id] !== undefined && commit(s.id, e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

export function ClassesScreen() {
  const { state, run, selectedClassId, setSelectedClassId } = useStore();
  if (!state) return null;
  const project = state.project;
  const selected = project.classes.find((c) => c.id === selectedClassId) ?? null;

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Classes</h1>
        <p className="muted">{project.classes.length} classe(s). Cliquez sur une classe pour définir ses volumes spécifiques.</p>
      </header>
      <div className="two-columns">
        <div>
          {LEVELS.map((lvl) => {
            const classes = project.classes.filter((c) => c.level === lvl);
            return (
              <section className="card" key={lvl}>
                <div className="card-title-row">
                  <h2>Niveau {lvl}</h2>
                  <button className="btn small" onClick={() => run(() => api.addClass(lvl), `Classe de ${lvl} ajoutée.`)}>
                    Ajouter une classe
                  </button>
                </div>
                {classes.length === 0 ? (
                  <p className="muted small">Aucune classe.</p>
                ) : (
                  <table className="table compact clickable">
                    <thead>
                      <tr>
                        <th>Nom</th>
                        <th title="Effectif facultatif ; vide = inconnu">Effectif</th>
                        <th>Cours</th>
                        <th>Planning</th>
                        <th>Restant</th>
                        <th></th>
                      </tr>
                    </thead>
                    <tbody>
                      {classes.map((c) => (
                        <ClassRow key={c.id + c.name} c={c} selected={c.id === selectedClassId} onSelect={() => setSelectedClassId(c.id)} />
                      ))}
                    </tbody>
                  </table>
                )}
              </section>
            );
          })}
        </div>
        <div>{selected && <OverridesPanel key={selected.id} c={selected} />}</div>
      </div>
    </div>
  );
}
