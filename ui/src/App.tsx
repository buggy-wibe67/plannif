import { useEffect } from "react";
import { api } from "./api/client";
import type { PlanningStatus, Report } from "./api/types";
import { type Screen, useStore } from "./store";
import { ProjectsScreen } from "./screens/ProjectsScreen";
import { ClassesScreen } from "./screens/ClassesScreen";
import { SubjectsScreen } from "./screens/SubjectsScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { TeachersScreen } from "./screens/TeachersScreen";
import { AssignmentsScreen } from "./screens/AssignmentsScreen";
import { TimetableScreen } from "./screens/TimetableScreen";
import { ValidationScreen } from "./screens/ValidationScreen";
import { HelpScreen } from "./screens/HelpScreen";

const NAV: { id: Screen; label: string; needsProject: boolean }[] = [
  { id: "projects", label: "Projets", needsProject: false },
  { id: "classes", label: "Classes", needsProject: true },
  { id: "subjects", label: "Matières et volumes", needsProject: true },
  { id: "teachers", label: "Professeurs", needsProject: true },
  { id: "assignments", label: "Affectations", needsProject: true },
  { id: "settings", label: "Paramètres et contraintes", needsProject: true },
  { id: "timetable", label: "Emplois du temps", needsProject: true },
  { id: "validation", label: "Validation", needsProject: true },
  { id: "help", label: "Aide", needsProject: false },
];

export function StatusBadge({ status }: { status: PlanningStatus | "complete_classes" }) {
  const label =
    status === "complete" ? "Complet" : status === "complete_classes" ? "Complet (classes seules)" : status === "incomplete" ? "Incomplet" : "Invalide";
  return (
    <span className={`badge badge-${status === "complete_classes" ? "incomplete" : status}`} title={status === "complete_classes" ? "Tous les volumes sont placés, mais des enseignements n'ont pas de professeur (ou des affectations sont incompatibles) : ce n'est pas un emploi du temps complet avec professeurs." : undefined}>
      {label}
    </span>
  );
}

/** État global affiché : un planning complet sans affectations complètes n'est jamais présenté comme complet avec professeurs. */
export function overallStatus(report: Report, teacherCount: number): PlanningStatus | "complete_classes" {
  if (report.status === "complete" && teacherCount > 0 && !report.teachers_ready) return "complete_classes";
  return report.status;
}

export function App() {
  const { state, screen, setScreen, toasts, dismiss, run, confirmRequest, answerConfirm } = useStore();

  // Ctrl+S : enregistrer.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (state) run(api.saveProject, "Projet enregistré.");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [state, run]);

  // Avertit avant de fermer la fenêtre avec des modifications non enregistrées.
  useEffect(() => {
    const onBefore = (e: BeforeUnloadEvent) => {
      if (state?.dirty) e.preventDefault();
    };
    window.addEventListener("beforeunload", onBefore);
    return () => window.removeEventListener("beforeunload", onBefore);
  }, [state?.dirty]);

  const current = !state && NAV.find((n) => n.id === screen)?.needsProject ? "projects" : screen;

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark">EDT</span>
          <span className="brand-name">Emplois du temps</span>
        </div>
        <nav>
          {NAV.map((n) => (
            <button
              key={n.id}
              className={`nav-item ${current === n.id ? "active" : ""}`}
              disabled={n.needsProject && !state}
              onClick={() => setScreen(n.id)}
            >
              {n.label}
            </button>
          ))}
        </nav>
        {state && (
          <div className="sidebar-project">
            <div className="sidebar-project-name" title={state.project.name}>
              {state.project.name}
            </div>
            <div className="muted">{state.project.school_year}</div>
            <div className="sidebar-status">
              <StatusBadge status={overallStatus(state.report, state.project.teachers.length)} />
              {state.dirty && <span className="dirty">Non enregistré</span>}
            </div>
            <button className="btn primary block" onClick={() => run(api.saveProject, "Projet enregistré.")} disabled={!state.dirty}>
              Enregistrer
            </button>
          </div>
        )}
      </aside>
      <main className="content">
        {current === "projects" && <ProjectsScreen />}
        {current === "classes" && <ClassesScreen />}
        {current === "subjects" && <SubjectsScreen />}
        {current === "teachers" && <TeachersScreen />}
        {current === "assignments" && <AssignmentsScreen />}
        {current === "settings" && <SettingsScreen />}
        {current === "timetable" && <TimetableScreen />}
        {current === "validation" && <ValidationScreen />}
        {current === "help" && <HelpScreen />}
      </main>

      <div className="toasts" role="status" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.kind}`}>
            <div className="toast-body">
              <div>{t.text}</div>
              {t.details && t.details.length > 1 && (
                <ul>
                  {t.details.slice(1, 4).map((d, i) => (
                    <li key={i}>{d.message}</li>
                  ))}
                </ul>
              )}
            </div>
            <button className="toast-close" onClick={() => dismiss(t.id)} aria-label="Fermer">
              ×
            </button>
          </div>
        ))}
      </div>

      {confirmRequest && (
        <div className="modal-backdrop" onClick={() => answerConfirm(false)}>
          <div className="modal small" role="dialog" aria-modal="true" onClick={(e) => e.stopPropagation()}>
            <p>{confirmRequest.message}</p>
            <div className="modal-actions">
              <button className="btn" onClick={() => answerConfirm(false)}>
                Annuler
              </button>
              <button className={`btn ${confirmRequest.danger ? "danger" : "primary"}`} onClick={() => answerConfirm(true)} autoFocus>
                {confirmRequest.confirmLabel}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
