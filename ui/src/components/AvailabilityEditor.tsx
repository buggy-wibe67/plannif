// Saisie graphique des disponibilités d'un professeur : jours en colonnes, créneaux en
// lignes ; cliquer-glisser pour marquer plusieurs créneaux d'un coup.
// Trois modes : toutes les semaines, exception en semaine paire, exception en semaine impaire.

import { useEffect, useRef, useState } from "react";
import type { Settings, SlotPos } from "../api/types";
import { DAY_NAMES, fmtRange, fmtTime } from "../util/time";

type Mode = "both" | "even" | "odd";

const has = (list: SlotPos[], day: number, start: number) => list.some((s) => s.day === day && s.start === start);
const without = (list: SlotPos[], day: number, start: number) => list.filter((s) => !(s.day === day && s.start === start));
const withSlot = (list: SlotPos[], day: number, start: number) => (has(list, day, start) ? list : [...list, { day, start }]);

export function AvailabilityEditor({
  settings,
  even,
  odd,
  onChange,
}: {
  settings: Settings;
  even: SlotPos[];
  odd: SlotPos[];
  onChange: (even: SlotPos[], odd: SlotPos[]) => void;
}) {
  const step = settings.grid_step;
  const days = settings.days.filter((d) => d.enabled);
  const start = Math.min(...days.map((d) => d.start), 8 * 60);
  const end = Math.max(...days.map((d) => d.end), 17 * 60);
  const rows: number[] = [];
  for (let t = start; t < end; t += step) rows.push(t);
  const [mode, setMode] = useState<Mode>("both");
  // Pinceau courant : true = rendre indisponible, false = rendre disponible.
  const brush = useRef<boolean | null>(null);
  const state = useRef({ even, odd });
  state.current = { even, odd };

  useEffect(() => {
    const up = () => (brush.current = null);
    window.addEventListener("pointerup", up);
    return () => window.removeEventListener("pointerup", up);
  }, []);

  const isUnavailable = (day: number, t: number) => {
    const e = has(state.current.even, day, t);
    const o = has(state.current.odd, day, t);
    return mode === "both" ? e && o : mode === "even" ? e : o;
  };

  const paint = (day: number, t: number, unavailable: boolean) => {
    let { even: e, odd: o } = state.current;
    if (mode !== "odd") e = unavailable ? withSlot(e, day, t) : without(e, day, t);
    if (mode !== "even") o = unavailable ? withSlot(o, day, t) : without(o, day, t);
    state.current = { even: e, odd: o };
    onChange(e, o);
  };

  const countBoth = even.filter((s) => has(odd, s.day, s.start)).length;
  return (
    <div className="availability">
      <div className="inline-form">
        <div className="segmented" role="group" aria-label="Semaines concernées">
          <button className={mode === "both" ? "active" : ""} onClick={() => setMode("both")}>
            Toutes les semaines
          </button>
          <button className={mode === "even" ? "active" : ""} onClick={() => setMode("even")}>
            Exception semaine paire
          </button>
          <button className={mode === "odd" ? "active" : ""} onClick={() => setMode("odd")}>
            Exception semaine impaire
          </button>
        </div>
        <span className="muted small">
          {countBoth} créneau(x) indisponible(s) toutes les semaines · {even.length - countBoth} exception(s) paire(s) · {odd.length - countBoth}{" "}
          exception(s) impaire(s)
        </span>
      </div>
      <p className="muted small">
        Cliquez ou faites glisser sur les créneaux pour les marquer indisponibles (ou disponibles s'ils l'étaient déjà). Le mode choisi indique
        les semaines concernées.
      </p>
      <div className="avail-grid" style={{ gridTemplateColumns: `4.5em repeat(${days.length}, 1fr)` }} onPointerLeave={() => (brush.current = null)}>
        <div></div>
        {days.map((d) => (
          <div key={d.day} className="slot-head">
            {DAY_NAMES[d.day].slice(0, 3)}
          </div>
        ))}
        {rows.map((t) => (
          <div key={t} style={{ display: "contents" }}>
            <div className="slot-time">{t % 60 === 0 ? fmtTime(t) : ""}</div>
            {days.map((d) => {
              const open = t >= d.start && t + step <= d.end && !d.closed_slots.includes(t);
              const e = has(even, d.day, t);
              const o = has(odd, d.day, t);
              const cls = !open ? "closed" : e && o ? "u-both" : e ? "u-even" : o ? "u-odd" : "free";
              return (
                <div
                  key={d.day}
                  className={`avail-cell ${cls}`}
                  title={`${DAY_NAMES[d.day]} ${fmtRange(t, t + step)} : ${
                    e && o ? "indisponible toutes les semaines" : e ? "indisponible en semaine paire" : o ? "indisponible en semaine impaire" : "disponible"
                  }${open ? "" : " (créneau fermé pour l'établissement)"}`}
                  onPointerDown={(ev) => {
                    ev.preventDefault();
                    if (!open) return;
                    brush.current = !isUnavailable(d.day, t);
                    paint(d.day, t, brush.current);
                  }}
                  onPointerEnter={() => open && brush.current !== null && paint(d.day, t, brush.current)}
                >
                  {cls === "u-even" ? "P" : cls === "u-odd" ? "I" : ""}
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <div className="legend small">
        <span className="avail-cell free" /> disponible <span className="avail-cell u-both" /> indisponible toutes les semaines{" "}
        <span className="avail-cell u-even">P</span> indisponible en semaine paire <span className="avail-cell u-odd">I</span> indisponible en semaine
        impaire
      </div>
    </div>
  );
}
