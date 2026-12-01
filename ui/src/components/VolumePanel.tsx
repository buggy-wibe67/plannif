// Volumes par matière : attendu, semaine paire, semaine impaire, moyenne, cycle et restant.

import type { ClassReport, Subject } from "../api/types";
import { fmtDuration } from "../util/time";

export function VolumePanel({ report, subjects }: { report: ClassReport | undefined; subjects: Subject[] }) {
  if (!report) return null;
  return (
    <table className="table compact volumes">
      <thead>
        <tr>
          <th>Matière</th>
          <th title="Volume hebdomadaire moyen attendu">Attendu</th>
          <th title="Volume placé en semaine paire">Paire</th>
          <th title="Volume placé en semaine impaire">Impaire</th>
          <th title="Moyenne hebdomadaire placée">Moy.</th>
          <th title="Placé / attendu sur le cycle de deux semaines">Cycle</th>
          <th title="Reste à placer sur le cycle">Reste</th>
        </tr>
      </thead>
      <tbody>
        {report.subjects.map((v) => {
          const s = subjects.find((x) => x.id === v.subject_id);
          const state = v.excess > 0 ? "over" : v.remaining > 0 ? "missing" : "done";
          return (
            <tr key={v.subject_id} className={`vol-${state}`}>
              <td>
                <span className="swatch" style={{ background: s?.color }} /> {s?.short_name}
              </td>
              <td>{fmtDuration(v.weekly_expected)}</td>
              <td>{fmtDuration(v.even)}</td>
              <td>{fmtDuration(v.odd)}</td>
              <td>{fmtDuration(v.cycle_placed / 2)}</td>
              <td>
                {fmtDuration(v.cycle_placed)}/{fmtDuration(v.cycle_expected)}
              </td>
              <td className="vol-remaining">{v.excess > 0 ? `+${fmtDuration(v.excess)}` : v.remaining > 0 ? fmtDuration(v.remaining) : "✓"}</td>
            </tr>
          );
        })}
      </tbody>
      <tfoot>
        <tr>
          <td>Total</td>
          <td>{fmtDuration(report.total_weekly_expected)}</td>
          <td>{fmtDuration(report.total_even)}</td>
          <td>{fmtDuration(report.total_odd)}</td>
          <td>{fmtDuration((report.total_even + report.total_odd) / 2)}</td>
          <td>{fmtDuration(report.total_even + report.total_odd)}</td>
          <td>{report.total_remaining > 0 ? fmtDuration(report.total_remaining) : "✓"}</td>
        </tr>
      </tfoot>
    </table>
  );
}
