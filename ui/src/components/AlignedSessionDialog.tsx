// Placement d'une séance alignée depuis la grille (V2.3.1). Aperçu calculé par le moteur
// (groupes, matières, professeurs, salles possibles, durée, semaines) et essai réel de la
// commande avant validation ; la création est atomique et forme une seule action.

import { useEffect, useMemo, useState } from "react";
import { api } from "../api/client";
import type { AlignedPreview, Project } from "../api/types";
import { useStore } from "../store";
import { DAY_NAMES, fmtDuration, fmtTime, timeOptions, weekPatternLabel } from "../util/time";
import { groupClasses } from "../util/groups";

interface Props {
  project: Project;
  /** Classe affichée : ses alignements sont proposés en premier. */
  classId: number | null;
  initial: { day: number; start: number };
  onClose: () => void;
}

export function AlignedSessionDialog({ project, classId, initial, onClose }: Props) {
  const { run } = useStore();
  // Alignements de la classe affichée d'abord.
  const alignments = useMemo(() => {
    const list = project.alignments ?? [];
    const classesOf = (a: (typeof list)[number]) =>
      a.members.flatMap((m) => {
        if (m.audience.kind === "class") return [m.audience.id];
        const g = (project.groups ?? []).find((x) => x.id === m.audience.id);
        return g ? groupClasses(project, g) : [];
      });
    const concerns = (a: (typeof list)[number]) => classId !== null && classesOf(a).includes(classId);
    return [...list].sort((a, b) => Number(concerns(b)) - Number(concerns(a)));
  }, [project, classId]);
  const [alignId, setAlignId] = useState<number | null>(alignments[0]?.id ?? null);
  const [day, setDay] = useState(initial.day);
  const [start, setStart] = useState(initial.start);
  const [rooms, setRooms] = useState<(number | null)[]>([]);
  const [preview, setPreview] = useState<AlignedPreview | null>(null);
  const days = project.settings.days.filter((d) => d.enabled);

  // Salles par défaut : première salle convenable et distincte pour chaque cours.
  useEffect(() => {
    if (alignId === null) return;
    let cancelled = false;
    api.previewAlignedSession(alignId, day, start, []).then((pv) => {
      if (cancelled) return;
      const used = new Set<number>();
      const chosen = pv.members.map((m) => {
        if (!project.settings.rooms.enabled) return null;
        const o = m.room_options.find((x) => x.ok && !used.has(x.room_id));
        if (o) used.add(o.room_id);
        return o?.room_id ?? null;
      });
      setRooms(chosen);
    });
    return () => {
      cancelled = true;
    };
  }, [alignId, day, start, project]);

  // Aperçu avec les salles choisies (essai réel de la commande).
  useEffect(() => {
    if (alignId === null) return;
    let cancelled = false;
    api
      .previewAlignedSession(alignId, day, start, rooms)
      .then((pv) => !cancelled && setPreview(pv))
      .catch(() => !cancelled && setPreview(null));
    return () => {
      cancelled = true;
    };
  }, [alignId, day, start, rooms, project]);

  const submit = async () => {
    if (alignId === null) return;
    if (await run(() => api.addAlignedSession(alignId, day, start, rooms), "Séance alignée placée (une seule action, annulable).")) onClose();
  };

  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby="aligned-title">
        <h2 id="aligned-title">Placer une séance alignée</h2>
        {alignments.length === 0 ? (
          <p className="muted">Aucun alignement : créez-en un dans l'écran Groupes.</p>
        ) : (
          <>
            <div className="form-grid">
              <label>
                Alignement
                <select aria-label="Alignement" value={alignId ?? ""} onChange={(e) => setAlignId(Number(e.target.value))}>
                  {alignments.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Jour
                <select aria-label="Jour" value={day} onChange={(e) => setDay(Number(e.target.value))}>
                  {days.map((d) => (
                    <option key={d.day} value={d.day}>
                      {DAY_NAMES[d.day]}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Début
                <select aria-label="Début" value={start} onChange={(e) => setStart(Number(e.target.value))}>
                  {timeOptions(6 * 60, 20 * 60, project.settings.grid_step).map((t) => (
                    <option key={t} value={t}>
                      {fmtTime(t)}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            {preview && (
              <>
                <p className="small">
                  {fmtTime(preview.start)}–{fmtTime(preview.start + preview.duration)} · durée {fmtDuration(preview.duration)} ·{" "}
                  {weekPatternLabel(preview.weeks)} · séances déjà placées : {preview.placed} / {preview.sessions}
                </p>
                <table className="table compact aligned-preview">
                  <thead>
                    <tr>
                      <th>Public</th>
                      <th>Classes</th>
                      <th>Matière</th>
                      <th>Professeur</th>
                      {project.rooms.length > 0 && <th>Salle</th>}
                    </tr>
                  </thead>
                  <tbody>
                    {preview.members.map((m, i) => (
                      <tr key={i}>
                        <td>{m.audience_name}</td>
                        <td>{m.class_names.join(", ")}</td>
                        <td>{m.subject_name}</td>
                        <td>{m.teacher_name ?? <span className="warn-text">sans professeur</span>}</td>
                        {project.rooms.length > 0 && (
                          <td>
                            <select
                              aria-label={`Salle de ${m.subject_name} ${m.audience_name}`}
                              value={rooms[i] ?? ""}
                              onChange={(e) => setRooms(rooms.map((r, k) => (k === i ? (e.target.value === "" ? null : Number(e.target.value)) : r)))}
                            >
                              <option value="">— aucune salle —</option>
                              {m.room_options.map((o) => {
                                const r = project.rooms.find((x) => x.id === o.room_id);
                                return r ? (
                                  <option key={o.room_id} value={o.room_id}>
                                    {o.ok ? "✓ " : "✗ "}
                                    {r.name}
                                    {o.ok ? "" : ` — ${o.reasons.join(", ")}`}
                                  </option>
                                ) : null;
                              })}
                            </select>
                          </td>
                        )}
                      </tr>
                    ))}
                  </tbody>
                </table>
                {preview.refusal ? (
                  <p className="error-text small" role="alert">
                    Impossible à cette position : {preview.refusal}
                  </p>
                ) : (
                  <p className="ok-text small">Vérifié : élèves, professeurs, salles, durées, déjeuner et volumes respectés. Tous les cours seront créés ensemble.</p>
                )}
              </>
            )}
          </>
        )}
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button className="btn primary" disabled={!preview || !!preview.refusal} onClick={submit}>
            Placer la séance alignée
          </button>
        </div>
      </div>
    </div>
  );
}
