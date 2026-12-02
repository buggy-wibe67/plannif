// Progression du parcours principal : Classes → Répartition → Emplois du temps.

import { useStore } from "../store";

const STEPS = [
  { id: "classes", label: "1. Classes" },
  { id: "staffing", label: "2. Répartition" },
  { id: "timetable", label: "3. Emplois du temps" },
] as const;

export function Steps({ current }: { current: (typeof STEPS)[number]["id"] }) {
  const { setScreen } = useStore();
  const idx = STEPS.findIndex((s) => s.id === current);
  return (
    <div className="steps" aria-label="Progression">
      {STEPS.map((s, i) => (
        <span key={s.id} style={{ display: "contents" }}>
          {i > 0 && <span className="muted">→</span>}
          <button className={`step link ${i === idx ? "current" : i < idx ? "done" : ""}`} onClick={() => setScreen(s.id)}>
            {s.label}
          </button>
        </span>
      ))}
    </div>
  );
}
