import { useEffect } from "react";
import { api } from "./api/client";
import type { PlanningStatus, Report } from "./api/types";
import { type Screen, useStore } from "./store";
import { ProjectsScreen } from "./screens/ProjectsScreen";
import { ClassesScreen } from "./screens/ClassesScreen";
import { GroupsScreen } from "./screens/GroupsScreen";
import { StaffingScreen } from "./screens/StaffingScreen";
import { SubjectsScreen } from "./screens/SubjectsScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { TeachersScreen } from "./screens/TeachersScreen";
import { RoomsScreen } from "./screens/RoomsScreen";
import { AssignmentsScreen } from "./screens/AssignmentsScreen";
import { TimetableScreen } from "./screens/TimetableScreen";
import { ValidationScreen } from "./screens/ValidationScreen";
import { HelpScreen } from "./screens/HelpScreen";

type NavItem = { id: Screen; label: string; needsProject: boolean; step?: number };

/** Parcours principal : Classes → Répartition → Emplois du temps. */
const NAV: NavItem[] = [
  { id: "projects", label: "Projets", needsProject: false },
  { id: "classes", label: "Classes", needsProject: true, step: 1 },
  { id: "staffing", label: "Professeurs et répartition", needsProject: true, step: 2 },
  { id: "timetable", label: "Emplois du temps", needsProject: true, step: 3 },
  { id: "validation", label: "Validation", needsProject: true },
  { id: "help", label: "Aide", needsProject: false },
];

/** Réglages avancés : toujours actifs dans les calculs, seulement secondaires à l'écran. */
const ADVANCED: NavItem[] = [
  { id: "subjects", label: "Matières et volumes", needsProject: true },
  { id: "teachers", label: "Professeurs", needsProject: true },
  { id: "rooms", label: "Salles", needsProject: true },
  { id: "groups", label: "Groupes", needsProject: true },
  { id: "assignments", label: "Affectations", needsProject: true },
  { id: "settings", label: "Paramètres et contraintes", needsProject: true },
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

  const undo = () => state?.history.can_undo && run(api.undo, `Annulé : ${state.history.undo_label ?? "dernière action"}.`);
  const redo = () => state?.history.can_redo && run(api.redo, `Rétabli : ${state.history.redo_label ?? "action"}.`);

  // Raccourcis : Ctrl+S enregistrer ; Ctrl+Z annuler ; Ctrl+Maj+Z ou Ctrl+Y rétablir.
  // Dans un champ de saisie, Ctrl+Z reste l'annulation de la saisie.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const key = e.key.toLowerCase();
      if (key === "s") {
        e.preventDefault();
        if (state) run(api.saveProject, "Projet enregistré.");
        return;
      }
      const target = e.target as HTMLElement | null;
      const editing = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable);
      if (editing || !state) return;
      if (key === "z" && !e.shiftKey) {
        e.preventDefault();
        undo();
      } else if ((key === "z" && e.shiftKey) || key === "y") {
        e.preventDefault();
        redo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state, run]);

  // Avertit avant de fermer la fenêtre avec des modifications non enregistrées.
  useEffect(() => {
    const onBefore = (e: BeforeUnloadEvent) => {
      if (state?.dirty) e.preventDefault();
    };
    window.addEventListener("beforeunload", onBefore);
    return () => window.removeEventListener("beforeunload", onBefore);
  }, [state?.dirty]);

  const current = !state && [...NAV, ...ADVANCED].find((n) => n.id === screen)?.needsProject ? "projects" : screen;
  const navButton = (n: NavItem) => (
    <button
      key={n.id}
      className={`nav-item ${current === n.id ? "active" : ""} ${n.step ? "nav-step" : ""}`}
      disabled={n.needsProject && !state}
      onClick={() => setScreen(n.id)}
    >
      {n.step && (
        <span className="step-number" aria-hidden="true">
          {n.step}
        </span>
      )}
      {n.label}
    </button>
  );

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark">EDT</span>
          <span className="brand-name">Emplois du temps</span>
        </div>
        <nav>
          {NAV.map(navButton)}
          <div className="nav-section" title="Disponibilités détaillées, salles spécialisées, groupes, alignements, poids d'optimisation : leurs contraintes restent appliquées.">
            Réglages avancés
          </div>
          {ADVANCED.map(navButton)}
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
            <div className="history-buttons">
              <button
                className="btn"
                onClick={undo}
                disabled={!state.history.can_undo}
                title={state.history.can_undo ? `Annuler : ${state.history.undo_label} (Ctrl+Z)` : "Rien à annuler"}
                aria-label="Annuler"
              >
                ↶ Annuler
              </button>
              <button
                className="btn"
                onClick={redo}
                disabled={!state.history.can_redo}
                title={state.history.can_redo ? `Rétablir : ${state.history.redo_label} (Ctrl+Maj+Z)` : "Rien à rétablir"}
                aria-label="Rétablir"
              >
                ↷ Rétablir
              </button>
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
        {current === "groups" && <GroupsScreen />}
        {current === "staffing" && <StaffingScreen />}
        {current === "subjects" && <SubjectsScreen />}
        {current === "teachers" && <TeachersScreen />}
        {current === "rooms" && <RoomsScreen />}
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
