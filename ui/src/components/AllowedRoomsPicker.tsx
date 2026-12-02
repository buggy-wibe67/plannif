// Salles autorisées d'un enseignement (classe entière ou groupe). Distinction explicite
// entre « aucune restriction » (toutes les salles compatibles) et « salles choisies ».
// Compatibilités et explications fournies par le moteur (`teaching_room_options`).

import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { Audience, Project, TeachingRoomOption } from "../api/types";

interface Props {
  project: Project;
  audience: Audience;
  subjectId: number;
  /** Salles actuellement autorisées (vide = aucune restriction). */
  current: number[];
  /** Enregistre la nouvelle liste (vide = aucune restriction). */
  onChange: (rooms: number[]) => void;
  label: string;
}

export function AllowedRoomsPicker({ project, audience, subjectId, current, onChange, label }: Props) {
  const [opts, setOpts] = useState<TeachingRoomOption[]>([]);
  const [selecting, setSelecting] = useState(current.length > 0);
  useEffect(() => setSelecting(current.length > 0), [current.length, audience.kind, audience.id, subjectId]);
  useEffect(() => {
    api.teachingRoomOptions(audience, subjectId).then(setOpts).catch(() => setOpts([]));
    // Les compatibilités dépendent des salles, des effectifs et des besoins de la matière.
  }, [audience.kind, audience.id, subjectId, project.rooms, project.subjects, project.populations, project.classes]);
  if (project.rooms.length === 0) return <p className="muted small">Aucune salle n'est définie.</p>;
  const compatible = opts.filter((o) => o.ok).length;
  const toggle = (id: number, on: boolean) => onChange(on ? [...current, id] : current.filter((x) => x !== id));
  return (
    <div className="allowed-rooms" aria-label={label} role="group">
      <label className="check">
        <input
          type="radio"
          name={`${label}-mode`}
          aria-label={`${label} : aucune restriction`}
          checked={!selecting}
          onChange={() => {
            setSelecting(false);
            if (current.length > 0) onChange([]);
          }}
        />
        Aucune restriction : toutes les salles compatibles ({compatible} sur {project.rooms.length})
      </label>
      <label className="check">
        <input type="radio" name={`${label}-mode`} aria-label={`${label} : salles choisies`} checked={selecting} onChange={() => setSelecting(true)} />
        Seulement les salles choisies
      </label>
      {selecting && (
        <>
          {current.length === 0 && <p className="warn-text small">Cochez au moins une salle : tant qu'aucune n'est cochée, il n'y a aucune restriction.</p>}
          <ul className="plain-list room-choices">
            {project.rooms.map((r) => {
              const o = opts.find((x) => x.room_id === r.id);
              const checked = current.includes(r.id);
              return (
                <li key={r.id} className={o && !o.ok ? "incompatible" : ""}>
                  <label className="check">
                    <input
                      type="checkbox"
                      aria-label={`${label} : ${r.name}`}
                      checked={checked}
                      disabled={!!o && !o.ok && !checked}
                      onChange={(e) => toggle(r.id, e.target.checked)}
                    />
                    {o?.ok === false ? "✗ " : "✓ "}
                    {r.name}
                    {r.capacity !== null ? ` (${r.capacity} pl.)` : ""}
                  </label>
                  {o && o.reasons.length > 0 && <span className="error-text small"> — incompatible : {o.reasons.join(", ")}</span>}
                  {o && o.notes.length > 0 && <span className="muted small"> — {o.notes.join(", ")}</span>}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
