// Lancement, suivi, annulation et résultat d'une génération automatique.
// Le planning existant reste inchangé tant que la proposition n'est pas acceptée.

import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { GenerationMode, Issue, Outcome } from "../api/types";
import { IssueList } from "../screens/SettingsScreen";
import { useStore } from "../store";
import { fmtDuration } from "../util/time";

const OUTCOME_CLASS: Record<Outcome, string> = {
  complete: "ok",
  partial: "warn",
  infeasible: "bad",
  time_limit: "warn",
  cancelled: "neutral",
  internal_error: "bad",
};

const CLASS_STATUS: Record<string, string> = {
  complete: "Complet",
  infeasible: "Impossible (démontré)",
  time_limit: "Limite de temps",
  cancelled: "Annulé",
  not_searched: "Non traité",
};

export function GenerationDialog({ classId, onClose, onPreview }: { classId: number | null; onClose: () => void; onPreview: () => void }) {
  const { state, job, setJob, attempt, run } = useStore();
  const project = state!.project;
  const [scope, setScope] = useState<"class" | "all">(classId !== null ? "class" : "all");
  const [seconds, setSeconds] = useState(project.settings.generation.time_limit_seconds);
  const [pre, setPre] = useState<Issue[] | null>(null);
  const hasTeachers = project.teachers.length > 0;
  const [mode, setMode] = useState<GenerationMode>(hasTeachers ? "with_teachers" : "classes_only");
  const classIds = scope === "class" && classId !== null ? [classId] : null;
  const className = project.classes.find((c) => c.id === classId)?.name;
  const lockedCount = project.lessons.filter((l) => l.locked && (classIds === null || classIds.includes(l.class_id))).length;
  const replacedCount = project.lessons.filter((l) => !l.locked && (classIds === null || classIds.includes(l.class_id))).length;

  useEffect(() => {
    if (!job || job.result) api.precheck(classIds ?? undefined, mode).then(setPre).catch(() => setPre(null));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scope, mode]);

  // Suivi de la tâche en arrière-plan (l'interface reste utilisable).
  useEffect(() => {
    if (!job?.running) return;
    const timer = setInterval(async () => {
      try {
        setJob(await api.generationStatus(job.job_id));
      } catch {
        /* nouvelle tentative au prochain tick */
      }
    }, 250);
    return () => clearInterval(timer);
  }, [job?.running, job?.job_id, setJob]);

  const start = async () => {
    const r = await attempt(() => api.startGeneration(classIds, seconds, mode));
    if (r) setJob({ job_id: r.job_id, running: true, elapsed_ms: 0, nodes: 0, classes_done: 0, classes_total: 0, result: null });
  };

  const cancel = () => job && attempt(() => api.cancelGeneration(job.job_id));

  const discard = async () => {
    if (job) await attempt(() => api.discardProposal(job.job_id));
    setJob(null);
    onClose();
  };

  const accept = async () => {
    if (!job) return;
    if (await run(() => api.acceptProposal(job.job_id), "Proposition acceptée. Pensez à enregistrer le projet.")) {
      setJob(null);
      onClose();
    }
  };

  const blocking = (pre ?? []).filter((i) => i.severity === "error");
  const missing = (pre ?? []).filter((i) => i.code === "AFFECTATION_MANQUANTE");
  const result = job?.result;

  return (
    <div className="modal-backdrop">
      <div className="modal wide" role="dialog" aria-modal="true" aria-labelledby="gen-title">
        <h2 id="gen-title">Génération automatique</h2>

        {!job && (
          <>
            <fieldset className="radio-group">
              <legend>Mode de génération</legend>
              <label className="check">
                <input type="radio" checked={mode === "classes_only"} onChange={() => setMode("classes_only")} />
                Répartition des classes seules (comme en V1 : les professeurs sont ignorés)
              </label>
              <label className="check">
                <input type="radio" checked={mode === "with_teachers"} disabled={!hasTeachers} onChange={() => setMode("with_teachers")} />
                Génération avec professeurs (conflits et disponibilités vérifiés entre toutes les classes)
                {!hasTeachers && <span className="muted small"> — aucun professeur</span>}
              </label>
            </fieldset>
            {mode === "with_teachers" && missing.length > 0 && (
              <p className="warn-box">
                {missing.length === 1 ? "Une classe a" : `${missing.length} classes ont`} des enseignements sans professeur : ils seront placés sans
                contrainte de professeur et le résultat ne sera <strong>pas</strong> un emploi du temps complet avec professeurs. Complétez d'abord les
                affectations pour une génération complète.
              </p>
            )}
            <fieldset className="radio-group">
              <legend>Classes à générer</legend>
              {classId !== null && (
                <label className="check">
                  <input type="radio" checked={scope === "class"} onChange={() => setScope("class")} />
                  Classe {className} uniquement
                </label>
              )}
              <label className="check">
                <input type="radio" checked={scope === "all"} onChange={() => setScope("all")} />
                Toutes les classes ({project.classes.length})
              </label>
            </fieldset>
            <label className="inline-form">
              Limite de temps
              <input type="number" min={1} max={3600} value={seconds} onChange={(e) => setSeconds(Math.max(1, Math.min(3600, Number(e.target.value) || 1)))} className="narrow" />
              secondes
            </label>
            <p className="muted small">
              {lockedCount} cours verrouillé(s) seront conservés. {replacedCount} cours non verrouillé(s) seront remplacés <strong>si vous acceptez</strong> la
              proposition ; d'ici là, le planning actuel reste inchangé.
            </p>
            <h3>Contrôles préalables</h3>
            {pre === null ? <p className="muted">Vérification…</p> : <IssueList issues={pre} empty="Aucun problème détecté." />}
            {blocking.length > 0 && (
              <p className="error-text">
                Des contrôles signalent une impossibilité ou un paramétrage incohérent. Vous pouvez lancer la génération pour obtenir une proposition
                partielle, ou corriger d'abord les paramètres.
              </p>
            )}
            <div className="modal-actions">
              <button className="btn" onClick={onClose}>
                Fermer
              </button>
              <button className="btn primary" onClick={start}>
                Lancer la génération
              </button>
            </div>
          </>
        )}

        {job && job.running && (
          <>
            <div className="progress">
              <div className="spinner" aria-hidden />
              <div>
                <div>Recherche en cours… {(job.elapsed_ms / 1000).toFixed(1)} s</div>
                <div className="muted small">
                  {job.classes_done}/{job.classes_total || "?"} classe(s) traitée(s) · {job.nodes.toLocaleString("fr-FR")} nœuds explorés
                </div>
              </div>
            </div>
            <p className="muted small">Le planning existant n'est pas modifié pendant la recherche.</p>
            <div className="modal-actions">
              <button className="btn danger-outline" onClick={cancel}>
                Annuler la génération
              </button>
            </div>
          </>
        )}

        {result && (
          <>
            <div className={`outcome outcome-${result.outcome === "complete" && result.mode === "with_teachers" && !result.teachers_complete ? "warn" : OUTCOME_CLASS[result.outcome]}`}>
              <strong>{result.title}</strong>
              <p>{result.message}</p>
              <p className="muted small">
                {(result.elapsed_ms / 1000).toFixed(2)} s · {result.nodes.toLocaleString("fr-FR")} nœuds
              </p>
            </div>
            {result.classes.length > 0 && (
              <table className="table compact">
                <thead>
                  <tr>
                    <th>Classe</th>
                    <th>Résultat</th>
                    <th>Non placé (cycle)</th>
                    <th>Détail</th>
                  </tr>
                </thead>
                <tbody>
                  {result.classes.map((c) => (
                    <tr key={c.class_id}>
                      <td>{c.class_name}</td>
                      <td>{CLASS_STATUS[c.status]}</td>
                      <td>
                        {c.unplaced_total > 0
                          ? c.unplaced.map((u) => `${project.subjects.find((s) => s.id === u.subject_id)?.short_name ?? "?"} ${fmtDuration(u.minutes)}`).join(", ")
                          : "—"}
                      </td>
                      <td className="small">{c.explanation}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {result.precheck.length > 0 && (
              <details>
                <summary>Contrôles préalables ({result.precheck.length})</summary>
                <IssueList issues={result.precheck} />
              </details>
            )}
            <div className="modal-actions">
              <button className="btn" onClick={discard}>
                {result.proposal ? "Rejeter la proposition" : "Fermer"}
              </button>
              {result.proposal && (
                <>
                  <button
                    className="btn"
                    onClick={() => {
                      onPreview();
                      onClose();
                    }}
                  >
                    Voir la proposition
                  </button>
                  <button className="btn primary" onClick={accept}>
                    Accepter la proposition
                  </button>
                </>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
