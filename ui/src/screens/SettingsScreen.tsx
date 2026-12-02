import { useEffect, useMemo, useState } from "react";
import { api } from "../api/client";
import type { AppInfo, Issue, PreferenceWeights, Settings } from "../api/types";
import { useStore } from "../store";
import { DAY_NAMES, fmtDuration, fmtRange, fmtTime, timeOptions } from "../util/time";

function TimeSelect({ value, onChange, from = 6 * 60, to = 20 * 60, step, label }: { value: number; onChange: (v: number) => void; from?: number; to?: number; step: number; label: string }) {
  return (
    <select value={value} aria-label={label} onChange={(e) => onChange(Number(e.target.value))}>
      {timeOptions(from, to, step).map((t) => (
        <option key={t} value={t}>
          {fmtTime(t)}
        </option>
      ))}
    </select>
  );
}

const WEIGHTS: [keyof PreferenceWeights, string, string][] = [
  ["class_gaps", "Trous des classes", "par demi-heure de trou"],
  ["teacher_gaps", "Trous des professeurs", "par demi-heure de trou"],
  ["spread_days", "Journées inutilement étalées", "par demi-heure d'étalement"],
  ["day_balance", "Équilibre des journées des élèves", "par demi-heure d'écart"],
  ["subject_spread", "Répartir une matière sur plusieurs jours", "par séance en trop le même jour"],
  ["splits", "Éviter les fractionnements (EPS…)", "par séance en trop"],
  ["week_balance", "Équilibrer semaine paire et impaire", "par demi-heure d'écart au-delà de la tolérance"],
  ["home_room", "Salle attitrée des professeurs (mode avec salles)", "par séance placée ailleurs alors que la salle convenait"],
];

export function IssueList({ issues, empty, onOpen }: { issues: Issue[]; empty?: string; onOpen?: (i: Issue) => void }) {
  if (issues.length === 0) return empty ? <p className="ok-text">{empty}</p> : null;
  return (
    <ul className="issue-list">
      {issues.map((i, k) => (
        <li
          key={k}
          className={`issue issue-${i.severity} ${onOpen && i.lesson_ids.length > 0 ? "clickable" : ""}`}
          title={onOpen && i.lesson_ids.length > 0 ? "Afficher les cours concernés" : undefined}
          onClick={() => onOpen && i.lesson_ids.length > 0 && onOpen(i)}
        >
          <span className="issue-code">{i.code}</span>
          <span>{i.message}</span>
        </li>
      ))}
    </ul>
  );
}

export function SettingsScreen() {
  const { state, run } = useStore();
  const [draft, setDraft] = useState<Settings | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [checks, setChecks] = useState<Issue[] | null>(null);

  useEffect(() => {
    if (state) setDraft(structuredClone(state.project.settings));
  }, [state?.project.settings]);
  useEffect(() => {
    api.appInfo().then(setInfo).catch(() => {});
  }, []);
  useEffect(() => {
    if (state) api.precheck().then(setChecks).catch(() => setChecks(null));
  }, [state?.revision]);

  const step = draft?.grid_step ?? 30;
  const lunchInfo = useMemo(() => {
    if (!draft) return null;
    const l = draft.lunch;
    if (l.window_end - l.window_start < l.min_duration) {
      return {
        ok: false,
        text: `Pause impossible : la fenêtre ${fmtRange(l.window_start, l.window_end)} (${fmtDuration(Math.max(0, l.window_end - l.window_start))}) est plus courte que la durée minimale (${fmtDuration(l.min_duration)}). Toute journée avec cours le matin et l'après-midi serait invalide.`,
      };
    }
    const options = [];
    for (let s = l.window_start; s + l.min_duration <= l.window_end; s += step) options.push(fmtRange(s, s + l.min_duration));
    return { ok: true, text: `Pauses minimales possibles : ${options.join(" ; ")}. Une pause plus longue est autorisée dans la fenêtre.` };
  }, [draft, step]);

  if (!state || !draft) return null;
  const changed = JSON.stringify(draft) !== JSON.stringify(state.project.settings);
  const update = (f: (s: Settings) => void) => {
    const n = structuredClone(draft);
    f(n);
    setDraft(n);
  };
  const enabledDays = draft.days.filter((d) => d.enabled);
  const minStart = Math.min(...enabledDays.map((d) => d.start), 8 * 60);
  const maxEnd = Math.max(...enabledDays.map((d) => d.end), 17 * 60);
  const slots = timeOptions(minStart, maxEnd - step, step);

  const toggleSlot = (dayIdx: number, t: number) =>
    update((s) => {
      const d = s.days[dayIdx];
      d.closed_slots = d.closed_slots.includes(t) ? d.closed_slots.filter((x) => x !== t) : [...d.closed_slots, t].sort((a, b) => a - b);
    });

  const setAfternoon = (dayIdx: number, closed: boolean) =>
    update((s) => {
      const d = s.days[dayIdx];
      const pm = timeOptions(12 * 60, d.end - step, step);
      d.closed_slots = closed ? Array.from(new Set([...d.closed_slots, ...pm])).sort((a, b) => a - b) : d.closed_slots.filter((t) => t < 12 * 60);
    });

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Paramètres et contraintes</h1>
        <div className="actions">
          <button className="btn" disabled={!changed} onClick={() => setDraft(structuredClone(state.project.settings))}>
            Annuler les changements
          </button>
          <button className="btn primary" disabled={!changed} onClick={() => run(() => api.setSettings(draft), "Paramètres appliqués.")}>
            Appliquer les paramètres
          </button>
        </div>
      </header>

      <div className="two-columns">
        <div>
          <section className="card">
            <h2>Jours et horaires</h2>
            <p className="muted small">Grille au pas de {fmtDuration(step)}. Un cours peut se terminer exactement à l'heure de fermeture.</p>
            <table className="table compact">
              <thead>
                <tr>
                  <th>Jour</th>
                  <th>Travaillé</th>
                  <th>Ouverture</th>
                  <th>Fermeture</th>
                  <th>Après-midi</th>
                </tr>
              </thead>
              <tbody>
                {draft.days.map((d, i) => {
                  const pmClosed = d.enabled && timeOptions(12 * 60, d.end - step, step).every((t) => d.closed_slots.includes(t));
                  return (
                    <tr key={d.day}>
                      <td>{DAY_NAMES[d.day]}</td>
                      <td>
                        <input type="checkbox" checked={d.enabled} aria-label={`${DAY_NAMES[d.day]} travaillé`} onChange={(e) => update((s) => (s.days[i].enabled = e.target.checked))} />
                      </td>
                      <td>
                        <TimeSelect label="Ouverture" step={step} value={d.start} onChange={(v) => update((s) => (s.days[i].start = v))} />
                      </td>
                      <td>
                        <TimeSelect label="Fermeture" step={step} value={d.end} onChange={(v) => update((s) => (s.days[i].end = v))} />
                      </td>
                      <td>
                        {d.enabled && (
                          <label className="check small">
                            <input type="checkbox" checked={!pmClosed} onChange={(e) => setAfternoon(i, !e.target.checked)} />
                            {pmClosed ? "désactivé" : "ouvert"}
                          </label>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </section>

          <section className="card">
            <h2>Créneaux ouverts</h2>
            <p className="muted small">Cliquez sur un créneau pour le fermer ou le rouvrir (s'applique aux deux semaines).</p>
            <div className="slot-matrix" style={{ gridTemplateColumns: `4.5em repeat(${enabledDays.length}, 1fr)` }}>
              <div></div>
              {enabledDays.map((d) => (
                <div key={d.day} className="slot-head">
                  {DAY_NAMES[d.day].slice(0, 3)}
                </div>
              ))}
              {slots.map((t) => (
                <div key={t} style={{ display: "contents" }}>
                  <div className="slot-time">{fmtTime(t)}</div>
                  {enabledDays.map((d) => {
                    const idx = draft.days.indexOf(d);
                    const inHours = t >= d.start && t + step <= d.end;
                    const closed = d.closed_slots.includes(t);
                    return (
                      <button
                        key={d.day}
                        className={`slot ${!inHours ? "out" : closed ? "closed" : "open"}`}
                        disabled={!inHours}
                        title={`${DAY_NAMES[d.day]} ${fmtRange(t, t + step)} : ${!inHours ? "hors horaires" : closed ? "fermé" : "ouvert"}`}
                        onClick={() => toggleSlot(idx, t)}
                      />
                    );
                  })}
                </div>
              ))}
            </div>
          </section>
        </div>

        <div>
          <section className="card">
            <h2>Pause du midi</h2>
            <div className="form-grid">
              <label>
                Durée minimale
                <select value={draft.lunch.min_duration} onChange={(e) => update((s) => (s.lunch.min_duration = Number(e.target.value)))}>
                  {timeOptions(step, 180, step).map((m) => (
                    <option key={m} value={m}>
                      {fmtDuration(m)}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Début de la fenêtre
                <TimeSelect label="Début de la fenêtre déjeuner" step={step} from={10 * 60} to={15 * 60} value={draft.lunch.window_start} onChange={(v) => update((s) => (s.lunch.window_start = v))} />
              </label>
              <label>
                Fin de la fenêtre
                <TimeSelect label="Fin de la fenêtre déjeuner" step={step} from={10 * 60} to={15 * 60} value={draft.lunch.window_end} onChange={(v) => update((s) => (s.lunch.window_end = v))} />
              </label>
            </div>
            {lunchInfo && <p className={lunchInfo.ok ? "muted small" : "error-text"}>{lunchInfo.text}</p>}
            <p className="muted small">
              Pour chaque classe et chaque journée de cours (par semaine), une plage libre continue d'au moins la durée minimale doit exister,
              entièrement comprise dans la fenêtre. Elle peut se situer entre deux cours, avant le premier cours ou après le dernier (demi-journée :
              aucun bloc déjeuner n'est alors affiché). Une reprise exactement à la fin de la fenêtre est autorisée.
            </p>
          </section>

          <section className="card">
            <h2>Pause des professeurs</h2>
            <label className="check">
              <input
                type="checkbox"
                checked={draft.teacher_lunch.enabled}
                onChange={(e) => update((s) => (s.teacher_lunch.enabled = e.target.checked))}
              />
              Exiger une pause déjeuner pour les professeurs
            </label>
            {draft.teacher_lunch.enabled && (
              <label className="inline-form">
                Durée minimale
                <select value={draft.teacher_lunch.min_duration} onChange={(e) => update((s) => (s.teacher_lunch.min_duration = Number(e.target.value)))}>
                  {timeOptions(step, 180, step).map((m) => (
                    <option key={m} value={m}>
                      {fmtDuration(m)}
                    </option>
                  ))}
                </select>
                dans la fenêtre {fmtRange(draft.lunch.window_start, draft.lunch.window_end)}
              </label>
            )}
            <p className="muted small">
              Règle distincte de celle des élèves, désactivée par défaut : la pause de 1h30 des classes ne s'applique pas automatiquement aux
              professeurs.
            </p>
          </section>

          <section className="card">
            <h2>Génération et préférences</h2>
            <div className="form-grid">
              <label>
                Limite de temps de génération (secondes)
                <input
                  type="number"
                  min={1}
                  max={3600}
                  value={draft.generation.time_limit_seconds}
                  onChange={(e) => update((s) => (s.generation.time_limit_seconds = Math.max(1, Math.min(3600, Number(e.target.value) || 1))))}
                />
              </label>
              <label>
                Écart toléré entre semaine paire et impaire
                <select
                  value={draft.preferences.week_balance_tolerance}
                  onChange={(e) => update((s) => (s.preferences.week_balance_tolerance = Number(e.target.value)))}
                >
                  {timeOptions(0, 300, step).map((m) => (
                    <option key={m} value={m}>
                      {fmtDuration(m)}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <h3>Poids des préférences</h3>
            <p className="muted small">
              Utilisés pour améliorer une solution complète et pour le score affiché dans l'aperçu (plus bas = meilleur). 0 = préférence ignorée.
              Les contraintes obligatoires ne sont jamais concernées.
            </p>
            <div className="form-grid weights">
              {WEIGHTS.map(([key, label, unit]) => (
                <label key={key}>
                  {label}
                  <span className="inline-form">
                    <input
                      type="number"
                      min={0}
                      max={100}
                      className="narrow"
                      aria-label={`Poids : ${label}`}
                      value={draft.preferences.weights[key]}
                      onChange={(e) => update((s) => (s.preferences.weights[key] = Math.max(0, Math.min(100, Math.round(Number(e.target.value) || 0)))))}
                    />
                    <span className="muted small">{unit}</span>
                  </span>
                </label>
              ))}
            </div>
          </section>

          <section className="card">
            <h2>Contrôles avant génération</h2>
            {changed && <p className="muted small">Appliquez les paramètres pour mettre à jour les contrôles.</p>}
            {checks && <IssueList issues={checks} empty="Aucun problème détecté : les paramètres permettent de lancer une génération." />}
          </section>

          {info && (
            <section className="card subtle">
              <h2>Contraintes actives</h2>
              <h3>Obligatoires</h3>
              <ul className="plain-list">
                {info.constraints
                  .filter((c) => c.kind === "hard")
                  .map((c) => (
                    <li key={c.id}>{c.label}</li>
                  ))}
                <li>Conservation des cours verrouillés lors de la génération</li>
              </ul>
              <h3>Préférences (ne rendent jamais un planning invalide)</h3>
              <ul className="plain-list">
                {info.constraints
                  .filter((c) => c.kind === "soft")
                  .map((c) => (
                    <li key={c.id}>{c.label}</li>
                  ))}
              </ul>
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
