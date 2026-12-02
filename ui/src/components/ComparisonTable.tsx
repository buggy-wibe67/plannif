// Comparaison du planning actuel et d'une proposition : contraintes obligatoires, heures,
// trous, amplitudes, répartition et score des préférences (indicateurs calculés par le moteur).

import type { Comparison, ExcludedGroup, PlanSide, TeacherCapacity } from "../api/types";
import { fmtDuration } from "../util/time";

interface Row {
  label: string;
  help: string;
  value: (s: PlanSide) => number;
  show: (s: PlanSide) => string;
  /** Plus haut = meilleur (heures placées) ; sinon plus bas = meilleur. */
  higherIsBetter?: boolean;
}

const ROWS: Row[] = [
  { label: "Erreurs obligatoires", help: "Violations des contraintes obligatoires (doit être 0).", value: (s) => s.errors, show: (s) => String(s.errors) },
  { label: "Heures placées", help: "Sur le cycle de deux semaines, toutes classes.", value: (s) => s.placed_minutes, show: (s) => fmtDuration(s.placed_minutes), higherIsBetter: true },
  { label: "Heures restantes", help: "Volumes non placés sur le cycle.", value: (s) => s.remaining_minutes, show: (s) => fmtDuration(s.remaining_minutes) },
  {
    label: "Trous des classes",
    help: "Période libre entre deux cours d'une journée, hors pause déjeuner et créneaux fermés (deux semaines).",
    value: (s) => s.metrics.class_gaps.minutes,
    show: (s) => `${s.metrics.class_gaps.count} · ${fmtDuration(s.metrics.class_gaps.minutes)}`,
  },
  {
    label: "Trous des professeurs",
    help: "Même définition pour les professeurs (pause de 1h au moins non comptée).",
    value: (s) => s.metrics.teacher_gaps.minutes,
    show: (s) => `${s.metrics.teacher_gaps.count} · ${fmtDuration(s.metrics.teacher_gaps.minutes)}`,
  },
  {
    label: "Amplitude des classes",
    help: "Du début du premier cours à la fin du dernier : moyenne par journée avec cours (maximum).",
    value: (s) => s.metrics.class_amplitude.average_minutes,
    show: (s) => `${fmtDuration(s.metrics.class_amplitude.average_minutes)} (max ${fmtDuration(s.metrics.class_amplitude.max_minutes)})`,
  },
  {
    label: "Amplitude des professeurs",
    help: "Moyenne par journée avec cours (maximum).",
    value: (s) => s.metrics.teacher_amplitude.average_minutes,
    show: (s) => `${fmtDuration(s.metrics.teacher_amplitude.average_minutes)} (max ${fmtDuration(s.metrics.teacher_amplitude.max_minutes)})`,
  },
  {
    label: "Journées étalées",
    help: "Journées d'au plus 3h de cours étalées sur 4h ou plus (classes et professeurs).",
    value: (s) => s.metrics.spread_days,
    show: (s) => String(s.metrics.spread_days),
  },
  {
    label: "Écart entre les journées",
    help: "Écart à une répartition des heures proportionnelle aux créneaux ouverts de chaque jour (total des classes).",
    value: (s) => s.metrics.day_imbalance_minutes,
    show: (s) => fmtDuration(s.metrics.day_imbalance_minutes),
  },
  {
    label: "Écart paire / impaire",
    help: "Différence de charge entre les deux semaines (total des classes).",
    value: (s) => s.metrics.week_imbalance_minutes,
    show: (s) => fmtDuration(s.metrics.week_imbalance_minutes),
  },
  {
    label: "Même matière le même jour",
    help: "Séances supplémentaires d'une même matière dans une journée.",
    value: (s) => s.metrics.same_day_repeats,
    show: (s) => `${s.metrics.same_day_repeats} séance(s)`,
  },
  {
    label: "Fractionnements",
    help: "Séances de plus que le minimum nécessaire (par exemple EPS en 1h au lieu de 2h).",
    value: (s) => s.metrics.extra_sessions,
    show: (s) => `${s.metrics.extra_sessions} séance(s)`,
  },
  {
    label: "Hors salle attitrée",
    help: "Séances placées ailleurs que dans la salle attitrée du professeur alors que celle-ci convenait (préférence, mode avec salles).",
    value: (s) => s.metrics.home_room_misses ?? 0,
    show: (s) => `${s.metrics.home_room_misses ?? 0} séance(s)`,
  },
  {
    label: "Score des préférences",
    help: "Somme pondérée des préférences (poids réglables dans Paramètres). Plus bas = meilleur.",
    value: (s) => s.metrics.score,
    show: (s) => String(s.metrics.score),
  },
];

export function ComparisonTable({ comparison }: { comparison: Comparison }) {
  const { current, proposed } = comparison;
  return (
    <table className="table compact comparison" aria-label="Comparaison du planning actuel et de la proposition">
      <thead>
        <tr>
          <th>Indicateur</th>
          <th>Planning actuel</th>
          <th>Proposition</th>
        </tr>
      </thead>
      <tbody>
        {ROWS.map((r) => {
          const a = r.value(current);
          const b = r.value(proposed);
          const better = r.higherIsBetter ? b > a : b < a;
          const worse = r.higherIsBetter ? b < a : b > a;
          return (
            <tr key={r.label}>
              <td title={r.help}>
                {r.label}
                <div className="muted small">{r.help}</div>
              </td>
              <td>{r.show(current)}</td>
              <td className={better ? "cmp-better" : worse ? "cmp-worse" : undefined}>{r.show(proposed)}</td>
            </tr>
          );
        })}
      </tbody>
      {current.placed_minutes !== proposed.placed_minutes && (
        <caption className="muted small caption-bottom">
          Les heures placées diffèrent : trous, amplitudes et score ne sont directement comparables qu'à heures placées égales.
        </caption>
      )}
    </table>
  );
}

/** Classes exclues et professeurs dont la charge dépasse les disponibilités. */
export function CapacityProblems({ excluded, capacity }: { excluded: ExcludedGroup[]; capacity: TeacherCapacity[] }) {
  if (excluded.length === 0 && capacity.length === 0) return null;
  return (
    <div className="capacity">
      {capacity.length > 0 && (
        <>
          <h3>Charge des professeurs supérieure à leurs disponibilités</h3>
          <table className="table compact">
            <thead>
              <tr>
                <th>Professeur</th>
                <th>Classes concernées</th>
                <th>Charge attendue (cycle)</th>
                <th>Disponibilités (cycle)</th>
              </tr>
            </thead>
            <tbody>
              {capacity.map((c) => (
                <tr key={c.teacher_id}>
                  <td>{c.teacher_name}</td>
                  <td className="small">{c.teachings.map((t) => `${t.class_name} ${t.subject_name} ${fmtDuration(t.minutes)}`).join(" · ")}</td>
                  <td>{fmtDuration(c.needed_minutes)}</td>
                  <td>
                    <strong>{fmtDuration(c.available_minutes)}</strong> libres
                    <div className="muted small">
                      sur {fmtDuration(c.open_minutes)} ouvertes · {fmtDuration(c.unavailable_minutes)} indisponibles · manque{" "}
                      {fmtDuration(c.needed_minutes - c.available_minutes)}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {excluded.map((g, k) => (
        <div key={k} className="warn-box">
          <strong>Impossibilité démontrée pour : {g.class_names.join(", ")}</strong>
          {g.teacher_names.length > 0 && <> (professeur{g.teacher_names.length > 1 ? "s" : ""} en cause : {g.teacher_names.join(", ")})</>}
          <ul className="small">
            {g.reasons.map((r, i) => (
              <li key={i}>{r}</li>
            ))}
          </ul>
          <div className="small">
            En génération partielle, ces classes sont <strong>exclues</strong> : leur planning actuel ({g.kept_lessons} cours, {fmtDuration(g.kept_minutes)}{" "}
            placées, {fmtDuration(g.remaining_minutes)} non placées) est <strong>conservé tel quel</strong> à l'acceptation.
          </div>
        </div>
      ))}
    </div>
  );
}
