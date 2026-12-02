// Professeurs et répartition (parcours simplifié) : services par professeur, classes
// attribuées, alertes de service, ajustements et recalcul avec aperçu. Les calculs et
// les explications viennent du moteur (`staffing`).

import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { Level, PlanOptions, StaffingPlan, StaffingReport, SubjectPlan, TeacherStaffing } from "../api/types";
import { Steps } from "../components/Steps";
import { useStore } from "../store";
import { fmtDuration, parseDuration } from "../util/time";

const LEVELS: Level[] = ["6e", "5e", "4e", "3e"];

function PlanDialog({ title, options, onClose }: { title: string; options: PlanOptions; onClose: () => void }) {
  const { state, run } = useStore();
  const [plan, setPlan] = useState<StaffingPlan | null>(null);
  useEffect(() => {
    api.planStaffing(options).then(setPlan).catch(() => setPlan(null));
  }, [options]);
  const project = state!.project;
  const teacherName = (ref: StaffingPlan["changes"][number]["to"]) =>
    ref.kind === "existing" ? (project.teachers.find((t) => t.id === ref.id)?.name ?? "?") : `${plan?.new_teachers[ref.id]?.name ?? "?"} (nouveau)`;
  const subject = (id: number) => project.subjects.find((s) => s.id === id)?.name ?? "?";
  const audience = (a: { kind: string; id: number }) =>
    a.kind === "class" ? (project.classes.find((c) => c.id === a.id)?.name ?? "?") : ((project.groups ?? []).find((g) => g.id === a.id)?.name ?? "?");
  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby="plan-title">
        <h2 id="plan-title">{title}</h2>
        {!plan ? (
          <p className="muted">Calcul…</p>
        ) : (
          <>
            <p className="small">
              {plan.changes.length} attribution(s) modifiée(s) ou créée(s) ; {plan.new_teachers.length} professeur(s) à créer (avec leur salle personnelle).
              Les attributions fixées ne changent pas ; aucun professeur n'est supprimé.
            </p>
            {plan.lessons_affected > 0 && (
              <p className="warn-text small">
                {plan.lessons_affected} cours déjà placés changeront de professeur : vérifiez ensuite l'écran Validation ou régénérez les emplois du temps.
              </p>
            )}
            {plan.new_teachers.length > 0 && <p className="small">Nouveaux : {plan.new_teachers.map((t) => t.name).join(", ")}.</p>}
            {plan.subjects.filter((s) => s.explanation).length > 0 && (
              <ul className="issue-list">
                {plan.subjects
                  .filter((s) => s.explanation)
                  .map((s) => (
                    <li key={s.subject_id} className="issue issue-warning">
                      <span className="issue-code">Service</span>
                      <span>{s.explanation}</span>
                    </li>
                  ))}
              </ul>
            )}
            {plan.changes.length > 0 && (
              <details>
                <summary>Détail des attributions</summary>
                <ul className="plain-list small">
                  {plan.changes.slice(0, 200).map((c, i) => (
                    <li key={i}>
                      {audience(c.audience)} — {subject(c.subject_id)} ({fmtDuration(c.weekly)}) :{" "}
                      {c.from !== null ? `${project.teachers.find((t) => t.id === c.from)?.name ?? "?"} → ` : ""}
                      {teacherName(c.to)}
                    </li>
                  ))}
                </ul>
              </details>
            )}
          </>
        )}
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button
            className="btn primary"
            disabled={!plan}
            onClick={async () => {
              if (await run(() => api.recomputeStaffing(options), "Répartition appliquée (annulable).")) onClose();
            }}
          >
            Appliquer cette répartition
          </button>
        </div>
      </div>
    </div>
  );
}

function DeleteTeacherDialog({ t, report, onClose }: { t: TeacherStaffing; report: StaffingReport; onClose: () => void }) {
  const { run } = useStore();
  const colleagues = report.teachers.filter((x) => x.teacher_id !== t.teacher_id && x.subjects.some((s) => t.subjects.includes(s)));
  const [to, setTo] = useState<number | null>(null);
  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby="del-title">
        <h2 id="del-title">Supprimer {t.name}</h2>
        {t.teachings.length === 0 ? (
          <p className="small">Aucune classe attribuée.</p>
        ) : (
          <>
            <p className="small">
              {t.name} a {t.teachings.length} classe(s) ({t.teachings.map((x) => x.audience_name).join(", ")}). Elles seront réattribuées ; les cours déjà
              placés sont conservés (leur professeur change).
            </p>
            <label>
              Réattribuer à
              <select aria-label="Réattribuer à" value={to ?? ""} onChange={(e) => setTo(e.target.value === "" ? null : Number(e.target.value))}>
                <option value="">répartition automatique (crée un professeur si nécessaire)</option>
                {colleagues.map((c) => (
                  <option key={c.teacher_id} value={c.teacher_id}>
                    {c.name} ({fmtDuration(c.assigned_weekly)})
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button
            className="btn danger"
            onClick={async () => {
              if (await run(() => api.deleteTeacherReassign(t.teacher_id, to), `${t.name} supprimé ; classes réattribuées.`)) onClose();
            }}
          >
            Supprimer et réattribuer
          </button>
        </div>
      </div>
    </div>
  );
}

function TeacherRow({ t, report, subjectId, onDelete }: { t: TeacherStaffing; report: StaffingReport; subjectId: number; onDelete: () => void }) {
  const { state, run } = useStore();
  const project = state!.project;
  const [wishes, setWishes] = useState<Partial<Record<Level, string>>>({});
  useEffect(() => setWishes(Object.fromEntries(LEVELS.map((l) => [l, t.wishes[l] ? String(t.wishes[l]) : ""]))), [t.wishes]);
  const colleagues = report.teachers.filter((x) => x.teacher_id !== t.teacher_id && x.subjects.includes(subjectId));
  const classesOfSubject = project.classes.filter((c) => (project.subjects.find((s) => s.id === subjectId)?.volumes[c.level] ?? 0) > 0 || (c.overrides[String(subjectId)] ?? 0) > 0);
  const mine = new Set(t.teachings.filter((x) => x.audience.kind === "class").map((x) => x.audience.id));
  const serviceClass = t.status === "under" ? "service-under" : t.status === "over" ? "service-over" : "ok-text";
  return (
    <div className="teacher-card" data-teacher={t.name}>
      <div className="inline-row">
        <input
          aria-label={`Nom de ${t.name}`}
          defaultValue={t.name}
          onBlur={(e) => e.target.value !== t.name && run(() => api.renameTeacherRoom(t.teacher_id, e.target.value, null), "Professeur renommé.")}
        />
        {t.room_id !== null && (
          <input
            aria-label={`Salle de ${t.name}`}
            defaultValue={t.room_name ?? ""}
            onBlur={(e) => e.target.value !== t.room_name && run(() => api.renameTeacherRoom(t.teacher_id, t.name, e.target.value), "Salle renommée.")}
          />
        )}
        <strong className={serviceClass}>{fmtDuration(t.assigned_weekly)}</strong>
        <span className="small muted">
          cible {fmtDuration(t.target)} ({t.gap >= 0 ? "+" : "−"}
          {fmtDuration(Math.abs(t.gap))}) · placé {fmtDuration(t.placed_weekly)}
        </span>
        <button className="link danger" onClick={onDelete}>
          supprimer
        </button>
      </div>
      <div className="small">{t.summary || <span className="muted">aucune classe</span>}</div>
      {t.alert && <div className={`small ${serviceClass}`}>{t.alert}</div>}
      <div>
        {t.teachings.map((x) => (
          <span key={`${x.audience.kind}-${x.audience.id}-${x.subject_id}`} className={`class-chip ${x.fixed ? "fixed" : ""}`}>
            {x.audience_name}
            {x.subject_id !== subjectId && <span className="muted"> ({project.subjects.find((s) => s.id === x.subject_id)?.short_name})</span>}
            {x.audience.kind === "class" && (
              <>
                <button
                  title={x.fixed ? "Fixée : un recalcul ne la modifie pas. Cliquer pour la libérer." : "Fixer cette attribution (un recalcul ne la modifiera pas)"}
                  aria-label={`${x.fixed ? "Libérer" : "Fixer"} ${x.audience_name} pour ${t.name}`}
                  onClick={() => run(() => api.setAssignmentFixed(x.audience.id, x.subject_id, !x.fixed))}
                >
                  {x.fixed ? "🔒" : "🔓"}
                </button>
                <select
                  aria-label={`Transférer ${x.audience_name} de ${t.name}`}
                  value=""
                  onChange={(e) => e.target.value && run(() => api.assignTeaching(x.audience.id, x.subject_id, Number(e.target.value)), `${x.audience_name} transférée.`)}
                >
                  <option value="">→</option>
                  {colleagues.map((c) => (
                    <option key={c.teacher_id} value={c.teacher_id}>
                      {c.name}
                    </option>
                  ))}
                </select>
                <button aria-label={`Retirer ${x.audience_name} de ${t.name}`} title="Retirer cette classe" onClick={() => run(() => api.assignTeaching(x.audience.id, x.subject_id, null), `${x.audience_name} retirée.`)}>
                  ✕
                </button>
              </>
            )}
          </span>
        ))}
      </div>
      <div className="inline-row small">
        <select
          aria-label={`Attribuer une classe à ${t.name}`}
          value=""
          onChange={(e) => e.target.value && run(() => api.assignTeaching(Number(e.target.value), subjectId, t.teacher_id), "Classe attribuée (fixée).")}
        >
          <option value="">Attribuer une classe…</option>
          {classesOfSubject
            .filter((c) => !mine.has(c.id))
            .map((c) => {
              const owner = project.teachers.find((x) => x.id === c.assignments[String(subjectId)]);
              return (
                <option key={c.id} value={c.id}>
                  {c.name}
                  {owner ? ` (actuellement ${owner.name})` : " (sans professeur)"}
                </option>
              );
            })}
        </select>
        <span>Souhait :</span>
        {LEVELS.map((l) => (
          <label key={l} className="inline-row" style={{ margin: 0 }}>
            <input
              aria-label={`Souhait ${l} ${t.name}`}
              type="number"
              min={0}
              style={{ width: "3.2em" }}
              value={wishes[l] ?? ""}
              onChange={(e) => setWishes({ ...wishes, [l]: e.target.value })}
            />
            {l}
          </label>
        ))}
        <button
          className="btn small"
          onClick={() => {
            const w: Partial<Record<Level, number>> = {};
            for (const l of LEVELS) if (Number(wishes[l]) > 0) w[l] = Number(wishes[l]);
            run(() => api.setLevelWishes(t.teacher_id, w), Object.keys(w).length ? "Souhait enregistré : recalculez la répartition pour l'appliquer." : "Souhait retiré.");
          }}
        >
          Enregistrer le souhait
        </button>
      </div>
    </div>
  );
}

export function StaffingScreen() {
  const { state, run, setScreen } = useStore();
  const [report, setReport] = useState<StaffingReport | null>(null);
  const [why, setWhy] = useState<SubjectPlan[]>([]);
  const [dialog, setDialog] = useState<{ title: string; options: PlanOptions } | null>(null);
  const [deleting, setDeleting] = useState<TeacherStaffing | null>(null);
  const [range, setRange] = useState({ min: "", max: "" });
  useEffect(() => {
    if (!state) return;
    api.staffingReport().then(setReport).catch(() => setReport(null));
    // Explications des services hors plage pour la répartition actuelle (rien n'est modifié).
    api.planStaffing({ keep_existing: true, allow_new_teachers: false }).then((p) => setWhy(p.subjects)).catch(() => setWhy([]));
  }, [state?.revision, state?.project.id]);
  useEffect(() => {
    if (report) setRange({ min: fmtDuration(report.min_weekly), max: fmtDuration(report.max_weekly) });
  }, [report?.min_weekly, report?.max_weekly]);
  if (!state || !report) return null;
  const project = state.project;
  const remaining = report.teachings_total - report.teachings_assigned;
  return (
    <div className="screen">
      <Steps current="staffing" />
      <header className="screen-header">
        <h1>Professeurs et répartition</h1>
        <div className="actions">
          <button className="btn" onClick={() => setDialog({ title: "Répartir les classes sans professeur", options: { keep_existing: true } })}>
            Répartir les classes sans professeur…
          </button>
          <button className="btn" onClick={() => setDialog({ title: "Recalculer toute la répartition", options: { keep_existing: false } })}>
            Recalculer la répartition…
          </button>
          <button className="btn primary" onClick={() => setScreen("timetable")}>
            Continuer : emplois du temps
          </button>
        </div>
      </header>
      <div className="kpis">
        <div className="kpi">
          <strong>{report.classes}</strong> classes
        </div>
        <div className="kpi">
          <strong>{report.teachers.length}</strong> professeurs
        </div>
        <div className={`kpi ${remaining > 0 ? "warn" : ""}`}>
          <strong>
            {report.teachings_assigned} / {report.teachings_total}
          </strong>
          enseignements attribués{remaining > 0 ? ` (${remaining} restants)` : ""}
        </div>
        <div className={`kpi ${report.under > 0 ? "warn" : ""}`}>
          <strong>{report.under}</strong> services incomplets
        </div>
        <div className={`kpi ${report.over > 0 ? "warn" : ""}`}>
          <strong>{report.over}</strong> services surchargés
        </div>
      </div>
      <section className="card">
        <p className="small">
          Services visés :{" "}
          <input aria-label="Service minimal" size={5} value={range.min} onChange={(e) => setRange({ ...range, min: e.target.value })} /> à{" "}
          <input aria-label="Service maximal" size={5} value={range.max} onChange={(e) => setRange({ ...range, max: e.target.value })} />{" "}
          <button
            className="btn small"
            onClick={() => {
              const a = parseDuration(range.min);
              const b = parseDuration(range.max);
              if (a !== null && b !== null) run(() => api.setStaffingSettings(a, b), "Plage de service enregistrée.");
            }}
          >
            Enregistrer
          </button>
        </p>
        <p className="muted small">
          Paramètres de planification de ce logiciel (par défaut 18h, jusqu'à 21h avec les heures supplémentaires), pas une règle statutaire. Les heures
          sont des moyennes par semaine sur le cycle paire / impaire. Un service incomplet est une alerte de préparation : il ne bloque ni la génération ni
          l'enregistrement. 🔒 = attribution fixée (conservée par les recalculs) ; un souhait (« 2 sixièmes et 2 quatrièmes ») est appliqué au prochain
          recalcul.
        </p>
      </section>
      {report.subjects.map((s) => {
        const teachers = report.teachers.filter((t) => t.subjects.includes(s.subject_id));
        const explanation = why.find((w) => w.subject_id === s.subject_id)?.explanation;
        return (
          <section key={s.subject_id} className="card" aria-label={`Répartition ${s.name}`}>
            <h2>
              {s.name}{" "}
              <span className="muted small">
                besoin {fmtDuration(s.need_weekly)} par semaine · attribué {fmtDuration(s.assigned_weekly)} · {teachers.length} professeur(s)
              </span>
            </h2>
            {explanation && <p className="small service-under">{explanation}</p>}
            {s.unassigned.length > 0 && (
              <p className="small warn-text">
                Sans professeur : {s.unassigned.map((u) => `${u.audience_name} (${fmtDuration(u.weekly)})`).join(", ")} — utilisez « Attribuer une classe » ou
                « Répartir les classes sans professeur ».
              </p>
            )}
            {teachers.map((t) => (
              <TeacherRow key={t.teacher_id} t={t} report={report} subjectId={s.subject_id} onDelete={() => setDeleting(t)} />
            ))}
            <button className="btn small" onClick={() => run(() => api.addSubjectTeacher(s.subject_id), "Professeur ajouté (avec sa salle).")}>
              Ajouter un professeur de {s.name}
            </button>
          </section>
        );
      })}
      {project.teachers.length === 0 && <p className="muted">Aucun professeur : utilisez « Répartir les classes sans professeur ».</p>}
      {dialog && <PlanDialog title={dialog.title} options={dialog.options} onClose={() => setDialog(null)} />}
      {deleting && <DeleteTeacherDialog t={deleting} report={report} onClose={() => setDeleting(null)} />}
    </div>
  );
}

