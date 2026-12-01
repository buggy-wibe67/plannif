// Grille hebdomadaire : jours en colonnes, heures en lignes, blocs colorés par matière.
// Déplacement par glisser-déposer (événements pointeur, compatibles avec les webviews Tauri).

import { useEffect, useRef, useState } from "react";
import type { Lesson, LunchBlock, Settings, Subject } from "../api/types";
import { DAY_NAMES, fmtDuration, fmtRange, fmtTime, textColorFor, weekShort } from "../util/time";

const ROW = 26; // hauteur d'un créneau de grille en pixels

interface Props {
  settings: Settings;
  subjects: Subject[];
  lessons: Lesson[];
  lunches: LunchBlock[];
  errorLessonIds: Set<number>;
  /** Cours mis en évidence (accès depuis la liste des conflits). */
  highlightIds?: Set<number>;
  /** Créneaux indisponibles affichés (vue professeur), clés « jour-début ». */
  unavailable?: Set<string>;
  /** Libellé secondaire d'un cours (professeur en vue classe, classe en vue professeur). */
  secondary?: (l: Lesson) => string;
  readOnly: boolean;
  onLessonClick: (l: Lesson) => void;
  onEmptyClick: (day: number, start: number) => void;
  onDrop: (l: Lesson, day: number, start: number) => void;
}

interface Drag {
  lesson: Lesson;
  grabOffset: number; // minutes entre le début du cours et le point saisi
  startX: number;
  startY: number;
  moved: boolean;
  target: { day: number; start: number } | null;
}

export function TimetableGrid({ settings, subjects, lessons, lunches, errorLessonIds, highlightIds, unavailable, secondary, readOnly, onLessonClick, onEmptyClick, onDrop }: Props) {
  const step = settings.grid_step;
  const days = settings.days.filter((d) => d.enabled);
  const gridStart = Math.min(...days.map((d) => d.start), 8 * 60);
  const gridEnd = Math.max(...days.map((d) => d.end), 17 * 60);
  const rows: number[] = [];
  for (let t = gridStart; t < gridEnd; t += step) rows.push(t);
  const colRefs = useRef<Map<number, HTMLDivElement>>(new Map());
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragRef = useRef<Drag | null>(null);
  dragRef.current = drag;
  const subjectOf = (id: number) => subjects.find((s) => s.id === id);

  const locate = (x: number, y: number, grabOffset: number) => {
    for (const d of days) {
      const el = colRefs.current.get(d.day);
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (x >= r.left && x <= r.right) {
        const minutes = ((y - r.top) / ROW) * step - grabOffset;
        const start = gridStart + Math.round(minutes / step) * step;
        return { day: d.day, start: Math.max(gridStart, start) };
      }
    }
    return null;
  };

  useEffect(() => {
    if (!drag) return;
    const move = (e: PointerEvent) => {
      const d = dragRef.current;
      if (!d) return;
      const moved = d.moved || Math.abs(e.clientX - d.startX) + Math.abs(e.clientY - d.startY) > 5;
      setDrag({ ...d, moved, target: moved ? locate(e.clientX, e.clientY, d.grabOffset) : null });
    };
    const up = () => {
      const d = dragRef.current;
      setDrag(null);
      if (!d) return;
      if (!d.moved) onLessonClick(d.lesson);
      else if (d.target && (d.target.day !== d.lesson.day || d.target.start !== d.lesson.start)) onDrop(d.lesson, d.target.day, d.target.start);
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && setDrag(null);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", key);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drag !== null]);

  const top = (t: number) => ((t - gridStart) / step) * ROW;

  return (
    <div className={`tt ${drag?.moved ? "dragging" : ""} ${readOnly ? "readonly" : ""}`} style={{ gridTemplateColumns: `4.2em repeat(${days.length}, minmax(7.5em, 1fr))` }}>
      <div className="tt-corner" />
      {days.map((d) => (
        <div key={d.day} className="tt-day-head">
          {DAY_NAMES[d.day]}
        </div>
      ))}
      <div className="tt-times" style={{ height: rows.length * ROW }}>
        {rows.map((t) =>
          t % 60 === 0 ? (
            <div key={t} className="tt-time" style={{ top: top(t) }}>
              {fmtTime(t)}
            </div>
          ) : null,
        )}
        <div className="tt-time" style={{ top: top(gridEnd) }}>
          {fmtTime(gridEnd)}
        </div>
      </div>
      {days.map((d) => (
        <div
          key={d.day}
          className="tt-col"
          style={{ height: rows.length * ROW }}
          ref={(el) => {
            if (el) colRefs.current.set(d.day, el);
            else colRefs.current.delete(d.day);
          }}
        >
          {rows.map((t) => {
            const open = t >= d.start && t + step <= d.end && !d.closed_slots.includes(t);
            const unav = open && unavailable?.has(`${d.day}-${t}`);
            return (
              <div
                key={t}
                className={`tt-cell ${open ? "open" : "closed"} ${unav ? "unavailable" : ""} ${t % 60 === 0 ? "hour" : ""}`}
                style={{ top: top(t), height: ROW }}
                title={unav ? `${DAY_NAMES[d.day]} ${fmtTime(t)} — professeur indisponible` : open ? `${DAY_NAMES[d.day]} ${fmtTime(t)} — cliquer pour ajouter un cours` : "Créneau fermé"}
                onClick={() => !readOnly && open && onEmptyClick(d.day, t)}
              />
            );
          })}
          {lunches
            .filter((l) => l.day === d.day)
            .map((l, i) => (
              <div key={`lunch-${i}`} className="tt-lunch" style={{ top: top(l.start), height: ((l.end - l.start) / step) * ROW }}>
                <span>Pause déjeuner</span>
                <span className="tt-lunch-time">{fmtRange(l.start, l.end)}</span>
              </div>
            ))}
          {lessons
            .filter((l) => l.day === d.day)
            .map((l) => {
              const s = subjectOf(l.subject_id);
              const color = s?.color ?? "#999999";
              const isDragged = drag?.moved && drag.lesson.id === l.id;
              return (
                <div
                  key={l.id}
                  className={`tt-lesson ${l.weeks !== "both" ? "single-week" : ""} ${errorLessonIds.has(l.id) ? "has-error" : ""} ${isDragged ? "ghosted" : ""} ${readOnly ? "readonly" : ""} ${highlightIds?.has(l.id) ? "highlight" : ""}`}
                  style={{ top: top(l.start) + 1, height: (l.duration / step) * ROW - 2, background: color, color: textColorFor(color) }}
                  title={`${s?.name ?? "?"}${secondary ? " — " + secondary(l) : ""} — ${fmtRange(l.start, l.start + l.duration)} (${fmtDuration(l.duration)})${l.weeks !== "both" ? " — " + weekShort(l.weeks) : ""}${l.locked ? " — verrouillé" : ""}`}
                  onPointerDown={(e) => {
                    if (readOnly || e.button !== 0) return;
                    e.preventDefault();
                    const r = (e.currentTarget as HTMLDivElement).getBoundingClientRect();
                    const grabOffset = Math.floor(((e.clientY - r.top) / ROW) * step / step) * step;
                    setDrag({ lesson: l, grabOffset, startX: e.clientX, startY: e.clientY, moved: false, target: null });
                  }}
                  onClick={() => readOnly && onLessonClick(l)}
                >
                  <div className="tt-lesson-title">
                    <strong>{s?.short_name ?? "?"}</strong>
                    {l.locked && <span className="lock" aria-label="verrouillé">🔒</span>}
                    {secondary && <span className="tt-secondary">{secondary(l)}</span>}
                    {l.weeks !== "both" && <span className="week-tag">{weekShort(l.weeks)}</span>}
                  </div>
                  <div className="tt-lesson-time">
                    {fmtRange(l.start, l.start + l.duration)} · {fmtDuration(l.duration)}
                  </div>
                </div>
              );
            })}
          {drag?.moved && drag.target?.day === d.day && (
            <div className="tt-drop" style={{ top: top(drag.target.start), height: (drag.lesson.duration / step) * ROW }}>
              {fmtRange(drag.target.start, drag.target.start + drag.lesson.duration)}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
