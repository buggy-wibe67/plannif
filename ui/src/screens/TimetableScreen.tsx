import { useState } from "react";
import { api } from "../api/client";
import type { Lesson, Week, WeekPattern } from "../api/types";
import { StatusBadge } from "../App";
import { GenerationDialog } from "../components/GenerationDialog";
import { LessonForm } from "../components/LessonForm";
import { TimetableGrid } from "../components/TimetableGrid";
import { VolumePanel } from "../components/VolumePanel";
import { useStore } from "../store";
import { fmtDuration } from "../util/time";

export function TimetableScreen() {
  const { state, run, confirm, selectedClassId, setSelectedClassId, job, setJob, attempt } = useStore();
  const [week, setWeek] = useState<Week>("even");
  const [form, setForm] = useState<{ lesson: Lesson | null; initial: { day: number; start: number; weeks: WeekPattern } | null } | null>(null);
  const [genOpen, setGenOpen] = useState(false);
  const [preview, setPreview] = useState(false);
  if (!state) return null;
  const project = state.project;
  const cls = project.classes.find((c) => c.id === selectedClassId);

  const proposal = preview ? job?.result?.proposal : null;
  const previewReport = preview ? job?.result?.report : null;
  const report = previewReport ?? state.report;
  const allLessons = proposal ? proposal.lessons : project.lessons;
  const classLessons = allLessons.filter((l) => l.class_id === selectedClassId);
  const weekLessons = classLessons.filter((l) => l.weeks === "both" || l.weeks === week);
  const lunches = report.lunches.filter((l) => l.class_id === selectedClassId && l.week === week);
  const classReport = report.classes.find((c) => c.class_id === selectedClassId);
  const classIssues = report.issues.filter((i) => selectedClassId !== null && i.class_ids.includes(selectedClassId));
  const errorIds = new Set(classIssues.filter((i) => i.severity === "error").flatMap((i) => i.lesson_ids));
  const loadOf = (w: Week) => classLessons.filter((l) => l.weeks === "both" || l.weeks === w).reduce((a, l) => a + l.duration, 0);

  const drop = (l: Lesson, day: number, start: number) => {
    // En cas de refus, le moteur renvoie une explication et la position précédente est conservée.
    run(() => api.moveLesson(l.id, day, start));
  };

  const acceptPreview = async () => {
    if (!job) return;
    if (await run(() => api.acceptProposal(job.job_id), "Proposition acceptée. Pensez à enregistrer le projet.")) {
      setJob(null);
      setPreview(false);
    }
  };

  const rejectPreview = async () => {
    if (job) await attempt(() => api.discardProposal(job.job_id));
    setJob(null);
    setPreview(false);
  };

  if (project.classes.length === 0) {
    return (
      <div className="screen">
        <h1>Emplois du temps</h1>
        <p className="muted">Aucune classe. Ajoutez des classes dans l'écran « Classes ».</p>
      </div>
    );
  }

  return (
    <div className="screen timetable-screen">
      <header className="screen-header">
        <div className="toolbar">
          <label className="inline-form">
            Classe
            <select value={selectedClassId ?? ""} onChange={(e) => setSelectedClassId(Number(e.target.value))} aria-label="Classe">
              {project.classes.map((c) => {
                const st = report.classes.find((r) => r.class_id === c.id)?.status;
                return (
                  <option key={c.id} value={c.id}>
                    {c.name}
                    {st === "complete" ? " ✓" : st === "invalid" ? " ⚠" : ""}
                  </option>
                );
              })}
            </select>
          </label>
          <div className="segmented" role="group" aria-label="Semaine">
            <button className={week === "even" ? "active" : ""} onClick={() => setWeek("even")}>
              Semaine paire <span className="muted small">{fmtDuration(loadOf("even"))}</span>
            </button>
            <button className={week === "odd" ? "active" : ""} onClick={() => setWeek("odd")}>
              Semaine impaire <span className="muted small">{fmtDuration(loadOf("odd"))}</span>
            </button>
          </div>
          {classReport && <StatusBadge status={classReport.status} />}
        </div>
        {!proposal && (
          <div className="actions">
            <button className="btn" onClick={() => setForm({ lesson: null, initial: null })}>
              Ajouter un cours
            </button>
            <button className="btn" onClick={() => run(() => api.setLockedAll(selectedClassId, true), `Tous les cours de ${cls?.name} sont verrouillés.`)}>
              Tout verrouiller
            </button>
            <button className="btn" onClick={() => run(() => api.setLockedAll(selectedClassId, false), `Cours de ${cls?.name} déverrouillés.`)}>
              Tout déverrouiller
            </button>
            <button
              className="btn"
              onClick={async () => {
                if (await confirm(`Supprimer tous les cours non verrouillés de ${cls?.name} ?`, "Vider", true))
                  run(() => api.clearUnlocked(selectedClassId), "Cours non verrouillés supprimés.");
              }}
            >
              Vider
            </button>
            <button className="btn primary" onClick={() => setGenOpen(true)}>
              Générer…
            </button>
          </div>
        )}
      </header>

      {proposal && (
        <div className="preview-banner">
          <div>
            <strong>Aperçu de la proposition</strong> — {job?.result?.title}. Le planning actuel n'est pas modifié tant que vous n'acceptez pas.
          </div>
          <div className="actions">
            <button className="btn" onClick={() => setPreview(false)}>
              Revenir au planning actuel
            </button>
            <button className="btn" onClick={rejectPreview}>
              Rejeter
            </button>
            <button className="btn primary" onClick={acceptPreview}>
              Accepter
            </button>
          </div>
        </div>
      )}
      {!proposal && job?.result?.proposal && (
        <div className="preview-banner subtle">
          Une proposition de génération est en attente.{" "}
          <button className="link" onClick={() => setPreview(true)}>
            L'afficher
          </button>
        </div>
      )}
      {classReport?.status === "incomplete" && !proposal && (
        <p className="incomplete-note">
          Planning incomplet : {fmtDuration(classReport.total_remaining)} restent à placer sur le cycle. Il peut être enregistré tel quel.
        </p>
      )}

      <div className="timetable-layout">
        <div className="timetable-main">
          <TimetableGrid
            settings={project.settings}
            subjects={project.subjects}
            lessons={weekLessons}
            lunches={lunches}
            errorLessonIds={errorIds}
            readOnly={!!proposal}
            onLessonClick={(l) => !proposal && setForm({ lesson: l, initial: null })}
            onEmptyClick={(day, start) => setForm({ lesson: null, initial: { day, start, weeks: "both" } })}
            onDrop={drop}
          />
          <p className="muted small">
            Cliquez sur une case libre pour ajouter un cours, sur un cours pour le modifier ; faites-le glisser pour le déplacer. Les cours d'une
            seule semaine ont un bord en pointillés. 🔒 = verrouillé (conservé lors des régénérations).
          </p>
        </div>
        <aside className="timetable-side">
          <section className="card">
            <h2>Volumes {cls?.name}</h2>
            <VolumePanel report={classReport} subjects={project.subjects} />
          </section>
          <section className="card">
            <h2>Problèmes ({classIssues.length})</h2>
            {classIssues.length === 0 ? (
              <p className="ok-text">Aucun problème pour cette classe.</p>
            ) : (
              <ul className="issue-list">
                {classIssues.map((i, k) => (
                  <li key={k} className={`issue issue-${i.severity}`}>
                    <span className="issue-code">{i.severity === "error" ? "Erreur" : i.severity === "incomplete" ? "À placer" : "Préférence"}</span>
                    <span>{i.message}</span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </aside>
      </div>

      {form && selectedClassId !== null && (
        <LessonForm
          project={project}
          classId={selectedClassId}
          report={state.report.classes.find((c) => c.class_id === selectedClassId)}
          lesson={form.lesson}
          initial={form.initial ? { ...form.initial, weeks: form.initial.weeks } : { day: project.settings.days.find((d) => d.enabled)?.day ?? 0, start: 8 * 60, weeks: "both" }}
          onClose={() => setForm(null)}
        />
      )}
      {genOpen && <GenerationDialog classId={selectedClassId} onClose={() => setGenOpen(false)} onPreview={() => setPreview(true)} />}
    </div>
  );
}
