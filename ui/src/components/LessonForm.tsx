// Formulaire d'ajout / modification d'un cours (alternative précise au glisser-déposer).

import { useEffect, useMemo, useState } from "react";
import { api } from "../api/client";
import type { ClassReport, Lesson, LessonDraft, Project, RoomOption, WeekPattern } from "../api/types";
import { useStore } from "../store";
import { DAY_NAMES, fmtDuration, fmtTime, timeOptions, weekPatternLabel } from "../util/time";
import { groupsOfClass, lessonTeacher } from "../util/groups";

interface Props {
  project: Project;
  classId: number;
  /** Public initial : groupe (V2.3), ou classe entière si null. */
  groupId?: number | null;
  report: ClassReport | undefined;
  lesson: Lesson | null;
  initial: { day: number; start: number; weeks: WeekPattern } | null;
  onClose: () => void;
  /** Ouvre le placement d'une séance alignée à cette position (V2.3.1). */
  onAligned?: (at: { day: number; start: number }) => void;
}

export function LessonForm({ project, classId, groupId = null, report: classReport, lesson, initial, onClose, onAligned }: Props) {
  const { run, confirm, state } = useStore();
  const step = project.settings.grid_step;
  const cls = project.classes.find((c) => c.id === classId)!;
  const classGroups = groupsOfClass(project, classId);
  const [audienceGroup, setAudienceGroup] = useState<number | null>(lesson ? (lesson.group_id ?? null) : groupId);
  // Volumes de l'enseignement choisi : classe entière ou groupe.
  const report = useMemo(() => {
    if (audienceGroup === null) return classReport;
    const g = state?.report.groups?.find((x) => x.group_id === audienceGroup);
    return g ? ({ ...classReport!, subjects: g.subjects } as ClassReport) : undefined;
  }, [audienceGroup, classReport, state?.report.groups]);
  // Matières prévues pour la classe, celles avec des heures restantes d'abord.
  const subjects = useMemo(() => {
    const remaining = (id: number) => report?.subjects.find((s) => s.subject_id === id)?.remaining ?? 0;
    const planned = (id: number) => report?.subjects.some((s) => s.subject_id === id && s.cycle_expected > 0) ?? false;
    return [...project.subjects].sort((a, b) => Number(planned(b.id)) - Number(planned(a.id)) || remaining(b.id) - remaining(a.id));
  }, [project.subjects, report]);
  const firstWithRemaining = subjects.find((s) => (report?.subjects.find((v) => v.subject_id === s.id)?.remaining ?? 0) > 0) ?? subjects[0];

  const [draft, setDraft] = useState<LessonDraft>(() =>
    lesson
      ? {
          class_id: lesson.class_id,
          subject_id: lesson.subject_id,
          day: lesson.day,
          start: lesson.start,
          duration: lesson.duration,
          weeks: lesson.weeks,
          locked: lesson.locked,
          room_id: lesson.room_id,
          room_fixed: lesson.room_fixed,
          group_id: lesson.group_id ?? null,
        }
      : {
          class_id: classId,
          subject_id: firstWithRemaining?.id ?? 0,
          day: initial?.day ?? 0,
          start: initial?.start ?? 8 * 60,
          duration: firstWithRemaining?.durations.find((r) => r.enabled)?.minutes ?? 60,
          weeks: initial?.weeks ?? "both",
          locked: false,
          room_id: null,
          room_fixed: false,
          group_id: groupId,
        },
  );
  useEffect(() => setDraft((d) => ({ ...d, group_id: audienceGroup })), [audienceGroup]);
  const aligned = !!lesson?.align_id;
  // Salles compatibles et libres pour le créneau (calculées par le moteur).
  const [roomOpts, setRoomOpts] = useState<RoomOption[]>([]);
  useEffect(() => {
    if (project.rooms.length === 0) return;
    api.roomOptions(draft, lesson?.id ?? null).then(setRoomOpts).catch(() => setRoomOpts([]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft.subject_id, draft.day, draft.start, draft.duration, draft.weeks, draft.group_id, project.rooms, project.lessons]);

  const subject = project.subjects.find((s) => s.id === draft.subject_id);
  const durations = Array.from(new Set([...(subject?.durations.filter((r) => r.enabled).map((r) => r.minutes) ?? []), draft.duration])).sort((a, b) => a - b);
  const rule = subject?.durations.find((r) => r.minutes === draft.duration && r.enabled);
  const vol = report?.subjects.find((s) => s.subject_id === draft.subject_id);
  const days = project.settings.days.filter((d) => d.enabled);
  const teacherId = lessonTeacher(project, { ...(lesson ?? { id: 0, locked: false }), ...draft } as Lesson);
  const teacher = project.teachers.find((t) => t.id === teacherId);
  const lockedPositionChange =
    lesson?.locked &&
    (draft.day !== lesson.day || draft.start !== lesson.start || draft.duration !== lesson.duration || draft.weeks !== lesson.weeks || draft.subject_id !== lesson.subject_id);

  const submit = async () => {
    const ok = lesson
      ? await run(() => api.updateLesson(lesson.id, draft), "Cours modifié.")
      : await run(() => api.addLesson(draft), "Cours ajouté.");
    if (ok) onClose();
  };

  const remove = async () => {
    if (!lesson) return;
    if (await confirm("Supprimer ce cours ?", "Supprimer", true)) {
      if (await run(() => api.deleteLesson(lesson.id), "Cours supprimé.")) onClose();
    }
  };

  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby="lesson-title">
        <h2 id="lesson-title">
          {lesson ? "Modifier le cours" : "Ajouter un cours"} – {cls.name}
        </h2>
        {!lesson && onAligned && (
          <p className="small">
            <button className="link" onClick={() => onAligned({ day: draft.day, start: draft.start })}>
              Placer plutôt une séance alignée à ce créneau…
            </button>{" "}
            <span className="muted">(tous les cours d'un alignement ensemble)</span>
          </p>
        )}
        {(classGroups.length > 0 || audienceGroup !== null) && (
          <label>
            Public
            <select
              aria-label="Public"
              value={audienceGroup ?? ""}
              disabled={aligned}
              onChange={(e) => setAudienceGroup(e.target.value === "" ? null : Number(e.target.value))}
            >
              <option value="">Classe entière ({cls.name})</option>
              {classGroups.map((g) => (
                <option key={g.id} value={g.id}>
                  Groupe {g.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {aligned && (
          <p className="muted small">
            Séance alignée : public, matière, durée et semaines sont fixés par l'alignement ; un changement de jour ou d'heure déplace toute la séance.
          </p>
        )}
        <div className="form-grid">
          <label>
            Matière
            <select
              value={draft.subject_id}
              onChange={(e) => {
                const s = project.subjects.find((x) => x.id === Number(e.target.value));
                const allowed = s?.durations.filter((r) => r.enabled).map((r) => r.minutes) ?? [];
                setDraft({ ...draft, subject_id: Number(e.target.value), duration: allowed.includes(draft.duration) ? draft.duration : (allowed[0] ?? 60) });
              }}
            >
              {subjects.map((s) => {
                const v = report?.subjects.find((x) => x.subject_id === s.id);
                return (
                  <option key={s.id} value={s.id}>
                    {s.name}
                    {v ? ` — reste ${fmtDuration(v.remaining)} / cycle` : " — non prévue"}
                  </option>
                );
              })}
            </select>
          </label>
          <label>
            Jour
            <select value={draft.day} onChange={(e) => setDraft({ ...draft, day: Number(e.target.value) })}>
              {days.map((d) => (
                <option key={d.day} value={d.day}>
                  {DAY_NAMES[d.day]}
                </option>
              ))}
            </select>
          </label>
          <label>
            Début
            <select value={draft.start} onChange={(e) => setDraft({ ...draft, start: Number(e.target.value) })}>
              {timeOptions(6 * 60, 20 * 60, step).map((t) => (
                <option key={t} value={t}>
                  {fmtTime(t)}
                </option>
              ))}
            </select>
          </label>
          <label>
            Durée
            <select value={draft.duration} onChange={(e) => setDraft({ ...draft, duration: Number(e.target.value) })}>
              {durations.map((m) => (
                <option key={m} value={m}>
                  {fmtDuration(m)}
                </option>
              ))}
            </select>
          </label>
        </div>
        <p className="muted small">
          Fin : {fmtTime(draft.start + draft.duration)}
          {rule && rule.allowed_ends.length > 0 && ` — séance de ${fmtDuration(rule.minutes)} autorisée uniquement si elle se termine à ${rule.allowed_ends.map(fmtTime).join(" ou ")}`}
          {vol && ` — ${subject?.name} : attendu ${fmtDuration(vol.cycle_expected)} sur le cycle, placé ${fmtDuration(vol.cycle_placed)}`}
        </p>
        {project.teachers.length > 0 && (
          <p className="small">
            Professeur : {teacher ? <strong>{teacher.name}</strong> : <span className="warn-text">aucun professeur affecté à cet enseignement</span>}
            {teacher && <span className="muted"> — ses disponibilités et ses autres cours sont vérifiés.</span>}
          </p>
        )}
        {project.rooms.length > 0 && (
          <div className="form-grid">
            <label>
              Salle
              <select
                aria-label="Salle"
                value={draft.room_id ?? ""}
                onChange={(e) => setDraft({ ...draft, room_id: e.target.value === "" ? null : Number(e.target.value) })}
              >
                <option value="">— aucune salle —</option>
                {(roomOpts.length > 0 ? roomOpts : project.rooms.map((r) => ({ room_id: r.id, ok: true, reasons: [] as string[] }))).map((o) => {
                  const r = project.rooms.find((x) => x.id === o.room_id);
                  if (!r) return null;
                  return (
                    <option key={r.id} value={r.id}>
                      {o.ok ? "✓ " : "✗ "}
                      {r.name}
                      {r.capacity !== null ? ` (${r.capacity} pl.)` : ""}
                      {o.ok ? "" : ` — ${o.reasons.join(", ")}`}
                    </option>
                  );
                })}
              </select>
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={draft.room_fixed}
                disabled={draft.room_id === null}
                onChange={(e) => setDraft({ ...draft, room_fixed: e.target.checked })}
              />
              Salle imposée (la génération garde cette salle ; elle peut déplacer le cours sauf si sa position est verrouillée)
            </label>
          </div>
        )}
        <fieldset className="radio-group">
          <legend>Occurrence</legend>
          {(["both", "even", "odd"] as WeekPattern[]).map((w) => (
            <label key={w} className="check">
              <input type="radio" name="weeks" checked={draft.weeks === w} onChange={() => setDraft({ ...draft, weeks: w })} />
              {weekPatternLabel(w)}
            </label>
          ))}
        </fieldset>
        <label className="check">
          <input type="checkbox" checked={draft.locked} onChange={(e) => setDraft({ ...draft, locked: e.target.checked })} />
          Verrouiller ce cours (conservé lors des régénérations)
        </label>
        {lockedPositionChange && <p className="error-text">Ce cours est verrouillé : décochez « Verrouiller » et enregistrez d'abord pour pouvoir le déplacer.</p>}
        <div className="modal-actions">
          {lesson && (
            <button className="btn danger-outline" onClick={remove} style={{ marginRight: "auto" }}>
              Supprimer
            </button>
          )}
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button className="btn primary" onClick={submit}>
            {lesson ? "Enregistrer" : "Ajouter"}
          </button>
        </div>
      </div>
    </div>
  );
}
