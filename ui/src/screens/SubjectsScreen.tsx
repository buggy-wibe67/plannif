import { useState } from "react";
import { api } from "../api/client";
import { LEVELS, type DurationRule, type Level, type Subject } from "../api/types";
import { useStore } from "../store";
import { fmtDuration, fmtTime, parseDuration, parseTime } from "../util/time";

function durationSummary(s: Subject): string {
  const parts = s.durations
    .filter((r) => r.enabled)
    .map((r) => (r.allowed_ends.length ? `${fmtDuration(r.minutes)} (fin ${r.allowed_ends.map(fmtTime).join("/")})` : fmtDuration(r.minutes)));
  return parts.length ? parts.join(", ") : "aucune";
}

function DurationsEditor({ subject, onClose }: { subject: Subject; onClose: () => void }) {
  const { state, run } = useStore();
  const step = state!.project.settings.grid_step;
  const [rules, setRules] = useState<(DurationRule & { endsText: string })[]>(
    subject.durations.map((r) => ({ ...r, endsText: r.allowed_ends.map(fmtTime).join(", ") })),
  );
  const [error, setError] = useState<string | null>(null);
  const [newMinutes, setNewMinutes] = useState(150);

  const save = async () => {
    const durations: DurationRule[] = [];
    for (const r of rules) {
      const ends: number[] = [];
      for (const part of r.endsText.split(/[,;]/).map((x) => x.trim()).filter(Boolean)) {
        const t = parseTime(part);
        if (t === null) {
          setError(`Heure de fin « ${part} » non reconnue (exemple : 11h30).`);
          return;
        }
        ends.push(t);
      }
      durations.push({ minutes: r.minutes, enabled: r.enabled, allowed_ends: ends });
    }
    if (await run(() => api.upsertSubject({ ...subject, durations }), `Durées de ${subject.name} enregistrées.`)) onClose();
  };

  const options: number[] = [];
  for (let m = step; m <= 240; m += step) if (!rules.some((r) => r.minutes === m)) options.push(m);

  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true">
        <h2>Durées de séance – {subject.name}</h2>
        <p className="muted small">
          Cochez les durées autorisées. Une heure de fin imposée limite la séance à ces horaires (ex. 90 min uniquement si la séance se termine à
          11h30). Laisser vide = n'importe quel horaire.
        </p>
        <table className="table compact">
          <thead>
            <tr>
              <th>Autorisée</th>
              <th>Durée</th>
              <th>Heures de fin imposées</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {rules.map((r, i) => (
              <tr key={r.minutes}>
                <td>
                  <input
                    type="checkbox"
                    checked={r.enabled}
                    aria-label={`Autoriser ${fmtDuration(r.minutes)}`}
                    onChange={(e) => setRules(rules.map((x, j) => (j === i ? { ...x, enabled: e.target.checked } : x)))}
                  />
                </td>
                <td>{fmtDuration(r.minutes)}</td>
                <td>
                  <input
                    className="inline-input"
                    value={r.endsText}
                    placeholder="toute heure"
                    onChange={(e) => setRules(rules.map((x, j) => (j === i ? { ...x, endsText: e.target.value } : x)))}
                  />
                </td>
                <td>
                  <button className="btn small" onClick={() => setRules(rules.filter((_, j) => j !== i))}>
                    Retirer
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {options.length > 0 && (
          <div className="inline-form">
            <select value={newMinutes} onChange={(e) => setNewMinutes(Number(e.target.value))}>
              {options.map((m) => (
                <option key={m} value={m}>
                  {fmtDuration(m)}
                </option>
              ))}
            </select>
            <button
              className="btn small"
              onClick={() => {
                const m = options.includes(newMinutes) ? newMinutes : options[0];
                setRules([...rules, { minutes: m, enabled: true, allowed_ends: [], endsText: "" }].sort((a, b) => a.minutes - b.minutes));
              }}
            >
              Ajouter une durée
            </button>
          </div>
        )}
        {error && <p className="error-text">{error}</p>}
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button className="btn primary" onClick={save}>
            Enregistrer
          </button>
        </div>
      </div>
    </div>
  );
}

function VolumeCell({ subject, level }: { subject: Subject; level: Level }) {
  const { run, notify } = useStore();
  const current = subject.volumes[level];
  const [text, setText] = useState<string | null>(null);
  const value = text ?? (current !== undefined ? fmtDuration(current) : "");
  const commit = () => {
    if (text === null) return;
    const v = parseDuration(text);
    if (v !== null && Number.isNaN(v)) {
      notify("error", `Durée « ${text} » non reconnue. Exemples : 4h30, 1h, 30 min, ou vide pour « non enseignée ».`);
      setText(null);
      return;
    }
    const volumes = { ...subject.volumes };
    if (v === null || v === 0) delete volumes[level];
    else volumes[level] = v;
    run(() => api.upsertSubject({ ...subject, volumes })).finally(() => setText(null));
  };
  return (
    <input
      className="inline-input narrow center"
      value={value}
      placeholder="—"
      aria-label={`Volume de ${subject.name} en ${level}`}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
    />
  );
}

function TextCell({ subject, field, width }: { subject: Subject; field: "name" | "short_name"; width?: string }) {
  const { run } = useStore();
  const [text, setText] = useState<string | null>(null);
  return (
    <input
      className={`inline-input ${width ?? ""}`}
      value={text ?? subject[field]}
      aria-label={field === "name" ? "Nom de la matière" : "Libellé court"}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => {
        if (text !== null && text !== subject[field]) run(() => api.upsertSubject({ ...subject, [field]: text })).finally(() => setText(null));
        else setText(null);
      }}
      onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
    />
  );
}

function ScienceSplit() {
  const { state, run } = useStore();
  const subjects = state!.project.subjects;
  const sci = subjects.find((s) => s.short_name === "SCI" && (s.volumes["6e"] ?? 0) > 0);
  const svt = subjects.find((s) => s.short_name === "SVT");
  const pc = subjects.find((s) => s.short_name === "PC");
  const [a, setA] = useState("1h30");
  const [b, setB] = useState("1h30");
  if (!sci || !svt || !pc) return null;
  const total = sci.volumes["6e"] ?? 0;
  const va = parseDuration(a);
  const vb = parseDuration(b);
  const valid = va !== null && vb !== null && !Number.isNaN(va) && !Number.isNaN(vb) && va + vb === total;
  const apply = () => {
    if (!valid) return;
    const without6 = { ...sci.volumes };
    delete without6["6e"];
    run(
      () =>
        api.updateSubjects([
          { ...sci, volumes: without6 },
          { ...svt, volumes: { ...svt.volumes, "6e": va! } },
          { ...pc, volumes: { ...pc.volumes, "6e": vb! } },
        ]),
      "Bloc de sciences de 6e réparti.",
    );
  };
  return (
    <section className="card subtle">
      <h2>Sciences en 6e</h2>
      <p className="muted small">
        Le profil initial conserve un bloc commun « {sci.name} » de {fmtDuration(total)} en 6e. Vous pouvez le répartir entre SVT et
        physique-chimie.
      </p>
      <div className="inline-form">
        <label>
          SVT <input className="inline-input narrow" value={a} onChange={(e) => setA(e.target.value)} />
        </label>
        <label>
          Physique-chimie <input className="inline-input narrow" value={b} onChange={(e) => setB(e.target.value)} />
        </label>
        <button className="btn small" disabled={!valid} onClick={apply}>
          Répartir
        </button>
        {!valid && <span className="muted small">La somme doit valoir {fmtDuration(total)}.</span>}
      </div>
    </section>
  );
}

export function SubjectsScreen() {
  const { state, run, confirm } = useStore();
  const [editing, setEditing] = useState<Subject | null>(null);
  if (!state) return null;
  const project = state.project;
  const totals = LEVELS.map((l) => project.subjects.reduce((acc, s) => acc + (s.volumes[l] ?? 0), 0));

  const add = () =>
    run(
      () =>
        api.upsertSubject({
          id: 0,
          name: "Nouvelle matière",
          short_name: "NOUV",
          color: "#9fa8da",
          volumes: {},
          room_kinds: [],
          durations: [
            { minutes: 30, enabled: false, allowed_ends: [] },
            { minutes: 60, enabled: true, allowed_ends: [] },
            { minutes: 90, enabled: true, allowed_ends: [690] },
            { minutes: 120, enabled: false, allowed_ends: [] },
          ],
        }),
      "Matière ajoutée : renommez-la et indiquez ses volumes.",
    );

  const remove = async (s: Subject) => {
    const n = project.lessons.filter((l) => l.subject_id === s.id).length;
    const msg = n > 0 ? `Supprimer ${s.name} ? ${n} cours de cette matière seront effacés.` : `Supprimer la matière ${s.name} ?`;
    if (await confirm(msg, "Supprimer", true)) run(() => api.deleteSubject(s.id, true), `${s.name} supprimée.`);
  };

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Matières et volumes</h1>
        <div className="actions">
          <button className="btn primary" onClick={add}>
            Ajouter une matière ou un accompagnement
          </button>
        </div>
      </header>
      <p className="muted">
        Volumes hebdomadaires moyens par niveau (profil de départ modifiable). Sur le cycle de deux semaines, le volume attendu est le double : 1h30
        par semaine = 3h sur le cycle. Laissez une case vide si la matière n'est pas enseignée à ce niveau.
      </p>
      <section className="card">
        <table className="table compact subjects-table">
          <thead>
            <tr>
              <th>Couleur</th>
              <th>Court</th>
              <th>Matière</th>
              {LEVELS.map((l) => (
                <th key={l} className="center">
                  {l}
                </th>
              ))}
              <th>Durées de séance</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {project.subjects.map((s) => (
              <tr key={s.id}>
                <td>
                  <input
                    type="color"
                    value={s.color}
                    aria-label={`Couleur de ${s.name}`}
                    onChange={(e) => run(() => api.upsertSubject({ ...s, color: e.target.value }))}
                  />
                </td>
                <td>
                  <TextCell key={`${s.id}-short-${s.short_name}`} subject={s} field="short_name" width="narrow" />
                </td>
                <td>
                  <TextCell key={`${s.id}-name-${s.name}`} subject={s} field="name" />
                </td>
                {LEVELS.map((l) => (
                  <td key={l} className="center">
                    <VolumeCell key={`${s.id}-${l}-${s.volumes[l] ?? ""}`} subject={s} level={l} />
                  </td>
                ))}
                <td className="small">
                  <button className="link" onClick={() => setEditing(s)}>
                    {durationSummary(s)}
                  </button>
                </td>
                <td>
                  <button className="btn small danger-outline" onClick={() => remove(s)}>
                    Supprimer
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
          <tfoot>
            <tr>
              <td colSpan={3}>
                <strong>Total hebdomadaire</strong>
              </td>
              {totals.map((t, i) => (
                <td key={i} className="center">
                  <strong>{fmtDuration(t)}</strong>
                </td>
              ))}
              <td colSpan={2}></td>
            </tr>
          </tfoot>
        </table>
      </section>
      <ScienceSplit />
      {editing && <DurationsEditor subject={editing} onClose={() => setEditing(null)} />}
    </div>
  );
}
