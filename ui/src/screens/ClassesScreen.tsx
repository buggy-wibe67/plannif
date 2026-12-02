import { useState } from "react";
import { BackendError } from "../api/backend";
import { api } from "../api/client";
import { LEVELS, type Class, type ClassCountPreview } from "../api/types";
import { Steps } from "../components/Steps";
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

/** Modifier le nombre de classes par niveau, avec aperçu des conséquences. */
function ClassCounts() {
  const { state, run, confirm, notify, setState, setScreen } = useStore();
  const project = state!.project;
  const current = LEVELS.map((l) => project.classes.filter((c) => c.level === l).length);
  const [counts, setCounts] = useState<number[]>(current);
  const [preview, setPreview] = useState<ClassCountPreview | null>(null);
  const changed = counts.some((n, i) => n !== current[i]);
  const apply = async () => {
    try {
      setState(await api.applyClassCounts(counts, false));
      notify("success", "Nombre de classes modifié ; nouvelles classes réparties (annulable).");
      setPreview(null);
      setScreen("staffing");
    } catch (e) {
      if (e instanceof BackendError && e.code === "CONFIRMATION_REQUISE") {
        if (await confirm(e.message, "Retirer ces classes et leurs cours", true)) {
          if (await run(() => api.applyClassCounts(counts, true), "Nombre de classes modifié (annulable).")) {
            setPreview(null);
            setScreen("staffing");
          }
        }
      } else if (e instanceof BackendError) notify("error", e.message, e.issues);
    }
  };
  const teacherName = (id: number) => project.teachers.find((t) => t.id === id)?.name ?? "?";
  return (
    <section className="card" aria-label="Nombre de classes">
      <h2>Nombre de classes</h2>
      <div className="inline-row">
        {LEVELS.map((l, i) => (
          <label key={l} className="inline-row" style={{ margin: 0 }}>
            {l}
            <input
              aria-label={`Classes de ${l}`}
              type="number"
              min={0}
              max={30}
              style={{ width: "4em" }}
              value={counts[i]}
              onChange={(e) => {
                setPreview(null);
                setCounts(counts.map((c, k) => (k === i ? Math.max(0, Math.min(30, Number(e.target.value) || 0)) : c)));
              }}
            />
          </label>
        ))}
        <button className="btn" disabled={!changed} onClick={async () => setPreview(await api.classCountPreview(counts))}>
          Voir les conséquences
        </button>
      </div>
      {preview && (
        <div className="small">
          {preview.added.length > 0 && <p>Classes ajoutées : {preview.added.join(", ")}.</p>}
          {preview.removed.length > 0 && (
            <p className="warn-text">
              Classes retirées : {preview.removed.map((r) => `${r.name}${r.lessons > 0 ? ` (${r.lessons} cours placés supprimés)` : ""}`).join(", ")}.
            </p>
          )}
          {preview.needs.length > 0 && (
            <p>Besoins modifiés : {preview.needs.map(([s, a, b]) => `${s} ${fmtDuration(a)} → ${fmtDuration(b)}`).join(" ; ")}.</p>
          )}
          <p>
            Nouvelles attributions proposées : {preview.plan.changes.length}
            {preview.plan.changes.length > 0 &&
              ` (${preview.plan.changes
                .slice(0, 8)
                .map((c) => {
                  const cls = project.classes.find((x) => x.id === c.audience.id)?.name ?? "nouvelle classe";
                  const to = c.to.kind === "existing" ? teacherName(c.to.id) : `${preview.plan.new_teachers[c.to.id]?.name} (nouveau)`;
                  return `${cls} ${project.subjects.find((s) => s.id === c.subject_id)?.short_name} → ${to}`;
                })
                .join(", ")}${preview.plan.changes.length > 8 ? "…" : ""})`}
            .
          </p>
          {preview.plan.new_teachers.length > 0 && <p>Professeurs à créer : {preview.plan.new_teachers.map((t) => t.name).join(", ")}.</p>}
          <p className="muted">
            Les noms, salles et attributions existantes sont conservés ; aucun professeur n'est supprimé ; les emplois du temps existants ne sont pas modifiés
            (générez ensuite ceux des nouvelles classes).
          </p>
          <button className="btn primary" onClick={apply}>
            Appliquer
          </button>
        </div>
      )}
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
      <Steps current="classes" />
      <ClassCounts />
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
