// Service des professeurs : calculé à partir des volumes affectés, puis heures placées.

import { useStore } from "../store";
import { fmtDuration } from "../util/time";

function gap(m: number | null): string {
  if (m === null) return "—";
  if (m === 0) return "0";
  return `${m > 0 ? "+" : "−"}${fmtDuration(Math.abs(m))}`;
}

export function TeacherServicePanel({ onSelect }: { onSelect?: (teacherId: number) => void }) {
  const { state } = useStore();
  if (!state || state.project.teachers.length === 0) return null;
  const { project, report } = state;
  return (
    <section className="card">
      <h2>Services</h2>
      <p className="muted small">
        « Affecté » : calculé à partir des volumes des enseignements affectés (moyenne hebdomadaire ; le cycle vaut le double). « Placé » : heures
        effectivement présentes dans les emplois du temps. L'écart à l'objectif est informatif et ne bloque rien.
      </p>
      <table className={`table compact ${onSelect ? "clickable" : ""}`}>
        <thead>
          <tr>
            <th>Professeur</th>
            <th title="Service affecté, moyenne hebdomadaire">Affecté</th>
            <th title="Heures placées en semaine paire">Placé paire</th>
            <th title="Heures placées en semaine impaire">Placé impaire</th>
            <th title="Moyenne placée">Moy. placée</th>
            <th>Objectif</th>
            <th title="Service affecté − objectif">Écart</th>
          </tr>
        </thead>
        <tbody>
          {report.teachers.map((t) => {
            const teacher = project.teachers.find((x) => x.id === t.teacher_id);
            return (
              <tr key={t.teacher_id} onClick={() => onSelect?.(t.teacher_id)}>
                <td>
                  <strong>{teacher?.short_name}</strong> <span className="muted small">{teacher?.name}</span>
                </td>
                <td>{fmtDuration(t.assigned_weekly)}</td>
                <td>{fmtDuration(t.placed_even)}</td>
                <td>{fmtDuration(t.placed_odd)}</td>
                <td>{fmtDuration(t.placed_cycle / 2)}</td>
                <td>{t.target !== null ? fmtDuration(t.target) : "—"}</td>
                <td className={t.target_gap ? (t.target_gap > 0 ? "warn-text" : "muted") : ""}>{gap(t.target_gap)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}
