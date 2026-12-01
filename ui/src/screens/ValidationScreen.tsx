import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { Issue } from "../api/types";
import { StatusBadge } from "../App";
import { useStore } from "../store";
import { fmtDuration } from "../util/time";
import { IssueList } from "./SettingsScreen";

export function ValidationScreen() {
  const { state, setScreen, setSelectedClassId } = useStore();
  const [pre, setPre] = useState<Issue[] | null>(null);
  useEffect(() => {
    if (state) api.precheck().then(setPre).catch(() => setPre(null));
  }, [state?.revision]);
  if (!state) return null;
  const { report, project } = state;
  const by = (sev: Issue["severity"]) => report.issues.filter((i) => i.severity === sev);
  const errors = by("error");
  const incompletes = by("incomplete");
  const warnings = by("warning");

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Validation</h1>
        <StatusBadge status={report.status} />
      </header>
      <div className="summary-row">
        <div className={`summary ${errors.length ? "bad" : "ok"}`}>
          <div className="summary-number">{errors.length}</div>
          <div>contrainte(s) obligatoire(s) violée(s)</div>
        </div>
        <div className={`summary ${incompletes.length ? "warn" : "ok"}`}>
          <div className="summary-number">{incompletes.length}</div>
          <div>volume(s) incomplet(s)</div>
        </div>
        <div className="summary neutral">
          <div className="summary-number">{warnings.length}</div>
          <div>préférence(s) non satisfaite(s)</div>
        </div>
      </div>

      <section className="card">
        <h2>Classes</h2>
        <table className="table compact clickable">
          <thead>
            <tr>
              <th>Classe</th>
              <th>Planning</th>
              <th>Semaine paire</th>
              <th>Semaine impaire</th>
              <th>Moyenne</th>
              <th>Attendu / semaine</th>
              <th>Reste (cycle)</th>
            </tr>
          </thead>
          <tbody>
            {report.classes.map((c) => {
              const cls = project.classes.find((x) => x.id === c.class_id);
              return (
                <tr
                  key={c.class_id}
                  onClick={() => {
                    setSelectedClassId(c.class_id);
                    setScreen("timetable");
                  }}
                  title="Ouvrir l'emploi du temps"
                >
                  <td>
                    <strong>{cls?.name}</strong>
                  </td>
                  <td>
                    <StatusBadge status={c.status} />
                  </td>
                  <td>{fmtDuration(c.total_even)}</td>
                  <td>{fmtDuration(c.total_odd)}</td>
                  <td>{fmtDuration((c.total_even + c.total_odd) / 2)}</td>
                  <td>{fmtDuration(c.total_weekly_expected)}</td>
                  <td>{c.total_remaining > 0 ? fmtDuration(c.total_remaining) : "✓"}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </section>

      <section className="card">
        <h2>Contraintes obligatoires</h2>
        <IssueList issues={errors} empty="Toutes les contraintes obligatoires sont respectées." />
      </section>
      <section className="card">
        <h2>Heures restantes</h2>
        <IssueList issues={incompletes} empty="Tous les volumes sont placés." />
      </section>
      <section className="card">
        <h2>Préférences</h2>
        <p className="muted small">Les préférences ne rendent jamais un planning invalide. Pénalité totale : {report.preference_penalty}.</p>
        <IssueList issues={warnings} empty="Toutes les préférences sont satisfaites." />
      </section>
      <section className="card">
        <h2>Contrôles avant génération</h2>
        {pre && <IssueList issues={pre} empty="Paramètres cohérents : aucune impossibilité évidente." />}
      </section>
    </div>
  );
}
