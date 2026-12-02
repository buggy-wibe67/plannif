import { useEffect, useMemo, useState } from "react";
import { api } from "../api/client";
import type { Issue, Lesson, Week, WeekPattern } from "../api/types";
import { StatusBadge } from "../App";
import { GenerationDialog, outcomeKind } from "../components/GenerationDialog";
import { ComparisonTable } from "../components/ComparisonTable";
import { kindLabel } from "./RoomsScreen";
import { ExportDialog } from "../components/ExportDialog";
import { LessonForm } from "../components/LessonForm";
import { AlignedSessionDialog } from "../components/AlignedSessionDialog";
import { TimetableGrid } from "../components/TimetableGrid";
import { VolumePanel } from "../components/VolumePanel";
import { useStore } from "../store";
import { Steps } from "../components/Steps";
import { fmtDuration } from "../util/time";
import { classPops, groupPops, groupsOfClass, isDivided, lessonAudienceName, lessonPops, lessonTeacher, popName } from "../util/groups";

const SEVERITY_LABEL: Record<string, string> = { error: "Erreur", incomplete: "À placer", warning: "Préférence" };

function IssuesPanel({ issues, onOpen }: { issues: Issue[]; onOpen: (i: Issue) => void }) {
  const errors = issues.filter((i) => i.severity === "error");
  return (
    <section className="card">
      <h2>
        Problèmes ({issues.length}){errors.length > 0 && <span className="error-text small"> — {errors.length} conflit(s)</span>}
      </h2>
      {issues.length === 0 ? (
        <p className="ok-text">Aucun problème.</p>
      ) : (
        <ul className="issue-list">
          {issues.map((i, k) => (
            <li
              key={k}
              className={`issue issue-${i.severity} ${i.lesson_ids.length > 0 ? "clickable" : ""}`}
              title={i.lesson_ids.length > 0 ? "Afficher les cours concernés" : undefined}
              onClick={() => i.lesson_ids.length > 0 && onOpen(i)}
            >
              <span className="issue-code">{SEVERITY_LABEL[i.severity]}</span>
              <span>{i.message}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function TimetableScreen() {
  const {
    state,
    run,
    confirm,
    selectedClassId,
    setSelectedClassId,
    selectedTeacherId,
    setSelectedTeacherId,
    ttView: view,
    setTtView: setView,
    selectedGroupId,
    setSelectedGroupId,
    focusIssue,
    highlight,
    job,
    setJob,
    attempt,
  } = useStore();
  const [week, setWeek] = useState<Week>("even");
  const [form, setForm] = useState<{ lesson: Lesson | null; initial: { day: number; start: number; weeks: WeekPattern } | null } | null>(null);
  const [genOpen, setGenOpen] = useState(false);
  const [alignedAt, setAlignedAt] = useState<{ day: number; start: number } | null>(null);
  const [exportOpen, setExportOpen] = useState(false);
  const [preview, setPreview] = useState(false);
  const [highlightIds, setHighlightIds] = useState<Set<number>>(new Set());
  const [selectedRoomId, setSelectedRoomId] = useState<number | null>(null);
  /** Filtre de la vue classe (V2.3) : toute la classe, une population ou un groupe. */
  const [popFilter, setPopFilter] = useState<string>("all");
  useEffect(() => setPopFilter("all"), [selectedClassId]);

  // Accès depuis une liste de problèmes : bonne semaine + cours mis en évidence.
  useEffect(() => {
    if (!highlight) return;
    if (highlight.week) setWeek(highlight.week);
    setHighlightIds(new Set(highlight.ids));
    const t = setTimeout(() => setHighlightIds(new Set()), 4000);
    return () => clearTimeout(t);
  }, [highlight]);

  const teachers = state?.project.teachers ?? [];
  useEffect(() => {
    if (selectedTeacherId === null || !teachers.some((t) => t.id === selectedTeacherId)) setSelectedTeacherId(teachers[0]?.id ?? null);
  }, [teachers, selectedTeacherId, setSelectedTeacherId]);

  const project = state?.project;
  const teacherOf = useMemo(() => (project ? (l: Lesson) => lessonTeacher(project, l) : () => undefined), [project]);

  if (!state || !project) return null;
  const cls = project.classes.find((c) => c.id === selectedClassId);
  const teacher = project.teachers.find((t) => t.id === selectedTeacherId);
  const room = project.rooms.find((r) => r.id === selectedRoomId) ?? project.rooms[0];
  const roomView = view === "room" && !!room;
  const teacherView = view === "teacher" && !!teacher;
  const groups = project.groups ?? [];
  const group = groups.find((g) => g.id === selectedGroupId) ?? groups[0];
  const groupView = view === "group" && !!group;
  const otherView = teacherView || roomView || groupView;
  // Populations suivies dans la vue classe (filtre) ou la vue groupe.
  const classGroups = cls ? groupsOfClass(project, cls.id) : [];
  const filterPops: number[] = groupView
    ? groupPops(project, group!)
    : popFilter.startsWith("pop-")
      ? [Number(popFilter.slice(4))]
      : popFilter.startsWith("group-")
        ? groupPops(project, groups.find((g) => g.id === Number(popFilter.slice(6)))!).filter((k) => cls && classPops(project, cls.id).includes(k))
        : cls
          ? classPops(project, cls.id)
          : [];

  const proposal = preview ? job?.result?.proposal : null;
  const report = (preview ? job?.result?.report : null) ?? state.report;
  const allLessons = proposal ? proposal.lessons : project.lessons;
  const viewLessons = roomView
    ? allLessons.filter((l) => l.room_id === room!.id)
    : teacherView
      ? allLessons.filter((l) => teacherOf(l) === teacher!.id)
      : allLessons.filter((l) => lessonPops(project, l).some((k) => filterPops.includes(k)));
  const weekLessons = viewLessons.filter((l) => l.weeks === "both" || l.weeks === week);
  // Pause affichée : celle de la population filtrée, ou celle commune à toutes les populations suivies.
  const lunches = (teacherView || roomView)
    ? []
    : report.lunches.filter(
        (l) =>
          l.week === week &&
          filterPops.includes(l.pop ?? l.class_id) &&
          filterPops.every((k) => report.lunches.some((x) => (x.pop ?? x.class_id) === k && x.week === week && x.day === l.day && x.start === l.start && x.end === l.end)) &&
          (l.pop ?? l.class_id) === filterPops[0],
      );
  const classReport = report.classes.find((c) => c.class_id === selectedClassId);
  const teacherReport = teacher ? report.teachers.find((t) => t.teacher_id === teacher.id) : undefined;
  const viewIssues = roomView
    ? report.issues.filter((i) => i.room_ids.includes(room!.id))
    : groupView
    ? report.issues.filter((i) => i.lesson_ids.some((id) => viewLessons.some((l) => l.id === id)) || (i.lesson_ids.length === 0 && i.message.startsWith(group!.name)))
    : teacherView
    ? report.issues.filter((i) => i.teacher_ids.includes(teacher!.id))
    : report.issues.filter((i) => selectedClassId !== null && i.class_ids.includes(selectedClassId));
  const errorIds = new Set(viewIssues.filter((i) => i.severity === "error").flatMap((i) => i.lesson_ids));
  const loadOf = (w: Week) => viewLessons.filter((l) => l.weeks === "both" || l.weeks === w).reduce((a, l) => a + l.duration, 0);
  const unavailable = roomView
    ? new Set((week === "even" ? room!.unavailable_even : room!.unavailable_odd).map((s) => `${s.day}-${s.start}`))
    : teacherView
      ? new Set((week === "even" ? teacher!.unavailable_even : teacher!.unavailable_odd).map((s) => `${s.day}-${s.start}`))
      : undefined;
  const roomShort = (l: Lesson) => (l.room_id === null ? "" : (project.rooms.find((r) => r.id === l.room_id)?.short_name ?? "?") + (l.room_fixed ? "*" : ""));
  const short = (sid: number) => project.subjects.find((s) => s.id === sid)?.short_name ?? "?";
  const className = (id: number) => project.classes.find((c) => c.id === id)?.name ?? "?";
  const teacherShort = (l: Lesson) => {
    const tid = teacherOf(l);
    return tid === undefined ? (project.teachers.length > 0 ? "sans prof." : "") : (project.teachers.find((t) => t.id === tid)?.short_name ?? "?");
  };
  const withRoom = (text: string, l: Lesson) => {
    if (project.rooms.length === 0) return text;
    const r = roomShort(l) || (project.settings.rooms.enabled ? "sans salle" : "");
    return [text, r].filter(Boolean).join(" · ");
  };
  const audience = (l: Lesson) => (l.group_id ? lessonAudienceName(project, l) : className(l.class_id));
  const secondary = roomView
    ? (l: Lesson) => [audience(l), teacherShort(l)].filter(Boolean).join(" · ")
    : teacherView
      ? (l: Lesson) => withRoom(audience(l), l)
      : (l: Lesson) => withRoom(teacherShort(l), l);
  // Étiquette du groupe d'un cours (vues classe et groupe) : identifie le public des cours parallèles.
  const tag = (l: Lesson) => (l.group_id && !teacherView && !roomView ? groups.find((g) => g.id === l.group_id)?.short_name : undefined);

  const drop = (l: Lesson, day: number, start: number) => {
    // Le moteur vérifie les contraintes de la classe ET du professeur ; en cas de refus,
    // il renvoie une explication et la position précédente est conservée.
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
      <Steps current="timetable" />
      <header className="screen-header">
        <div className="toolbar">
          <div className="segmented view-toggle" role="group" aria-label="Vue">
            <button className={!otherView ? "active" : ""} onClick={() => setView("class")}>
              Classe
            </button>
            <button
              className={teacherView ? "active" : ""}
              disabled={project.teachers.length === 0}
              title={project.teachers.length === 0 ? "Aucun professeur" : undefined}
              onClick={() => setView("teacher")}
            >
              Professeur
            </button>
            <button
              className={roomView ? "active" : ""}
              disabled={project.rooms.length === 0}
              title={project.rooms.length === 0 ? "Aucune salle" : undefined}
              onClick={() => setView("room")}
            >
              Salle
            </button>
            <button
              className={groupView ? "active" : ""}
              disabled={groups.length === 0}
              title={groups.length === 0 ? "Aucun groupe" : undefined}
              onClick={() => setView("group")}
            >
              Groupe
            </button>
          </div>
          {groupView ? (
            <select value={group!.id} onChange={(e) => setSelectedGroupId(Number(e.target.value))} aria-label="Groupe">
              {groups.map((g) => (
                <option key={g.id} value={g.id}>
                  {g.name}
                </option>
              ))}
            </select>
          ) : roomView ? (
            <select value={room!.id} onChange={(e) => setSelectedRoomId(Number(e.target.value))} aria-label="Salle">
              {project.rooms.map((r) => {
                const conflicts = report.issues.some((i) => i.severity === "error" && i.room_ids.includes(r.id));
                return (
                  <option key={r.id} value={r.id}>
                    {r.name} ({r.short_name}){r.active ? "" : " — désactivée"}
                    {conflicts ? " ⚠" : ""}
                  </option>
                );
              })}
            </select>
          ) : teacherView ? (
            <select value={selectedTeacherId ?? ""} onChange={(e) => setSelectedTeacherId(Number(e.target.value))} aria-label="Professeur">
              {project.teachers.map((t) => {
                const conflicts = report.issues.some((i) => i.severity === "error" && i.teacher_ids.includes(t.id));
                return (
                  <option key={t.id} value={t.id}>
                    {t.name} ({t.short_name}){conflicts ? " ⚠" : ""}
                  </option>
                );
              })}
            </select>
          ) : (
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
          )}
          {!otherView && cls && (isDivided(project, cls.id) || classGroups.length > 0) && (
            <label className="pop-filter small">
              Élèves
              <select aria-label="Filtrer par population ou groupe" value={popFilter} onChange={(e) => setPopFilter(e.target.value)}>
                <option value="all">toute la classe</option>
                {isDivided(project, cls.id) &&
                  classPops(project, cls.id).map((k) => (
                    <option key={k} value={`pop-${k}`}>
                      population {popName(project, k)}
                    </option>
                  ))}
                {classGroups.map((g) => (
                  <option key={g.id} value={`group-${g.id}`}>
                    groupe {g.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          <div className="segmented" role="group" aria-label="Semaine">
            <button className={week === "even" ? "active" : ""} onClick={() => setWeek("even")}>
              Semaine paire <span className="muted small">{fmtDuration(loadOf("even"))}</span>
            </button>
            <button className={week === "odd" ? "active" : ""} onClick={() => setWeek("odd")}>
              Semaine impaire <span className="muted small">{fmtDuration(loadOf("odd"))}</span>
            </button>
          </div>
          {!otherView && classReport && <StatusBadge status={classReport.status} />}
        </div>
        {!proposal && (
          <div className="actions">
            {!otherView && (
              <>
                <button className="btn" onClick={() => setForm({ lesson: null, initial: null })}>
                  Ajouter un cours
                </button>
                {(project.alignments ?? []).length > 0 && (
                  <button className="btn" onClick={() => setAlignedAt({ day: project.settings.days.find((d) => d.enabled)?.day ?? 0, start: 8 * 60 })}>
                    Séance alignée…
                  </button>
                )}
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
              </>
            )}
            <button className="btn" onClick={() => setExportOpen(true)}>
              Exporter…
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
            <strong>Aperçu de la proposition</strong> — {job?.result && outcomeKind(job.result)}. Le planning actuel n'est pas modifié tant que vous
            n'acceptez pas.
            {job?.result?.comparison && (
              <details className="preview-compare">
                <summary>Comparer avec le planning actuel</summary>
                <ComparisonTable comparison={job.result.comparison} />
              </details>
            )}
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
      {!otherView && classReport?.status === "incomplete" && !proposal && (
        <p className="incomplete-note">
          Planning incomplet : {fmtDuration(classReport.total_remaining)} restent à placer sur le cycle. Il peut être enregistré tel quel.
        </p>
      )}
      {!otherView && cls && classGroups.length > 0 && (
        <p className="muted small">
          Vue de la classe : cours de la classe entière, de ses groupes et des groupes communs avec d'autres classes. Les cours de groupes différents
          placés au même moment sont affichés côte à côte : ce n'est un conflit que s'ils ont des élèves en commun (signalé en rouge). ⇄ = séance
          alignée (déplacée d'un seul tenant).
        </p>
      )}
      {groupView && (
        <p className="muted small">
          Vue du groupe {group!.name} : tous les cours suivis par au moins un de ses élèves (classe entière, groupes qui le recoupent).
        </p>
      )}
      {teacherView && (
        <p className="muted small">
          Vue du professeur : cours de toutes ses classes (classe indiquée dans chaque cours). Les créneaux hachurés en rouge sont ses
          indisponibilités pour la semaine affichée. Glissez un cours pour le déplacer : les contraintes de la classe et du professeur sont
          vérifiées.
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
            highlightIds={highlightIds}
            unavailable={unavailable}
            secondary={project.teachers.length > 0 || project.rooms.length > 0 || otherView ? secondary : undefined}
            tag={tag}
            readOnly={!!proposal}
            onLessonClick={(l) => !proposal && setForm({ lesson: l, initial: null })}
            onEmptyClick={(day, start) => !otherView && setForm({ lesson: null, initial: { day, start, weeks: "both" } })}
            onDrop={drop}
          />
          {!otherView && (
            <p className="muted small">
              Cliquez sur une case libre pour ajouter un cours, sur un cours pour le modifier ; faites-le glisser pour le déplacer. Les cours d'une
              seule semaine ont un bord en pointillés. 🔒 = verrouillé (conservé lors des régénérations).
            </p>
          )}
        </div>
        <aside className="timetable-side">
          {roomView && room ? (
            <section className="card">
              <h2>{room.name}</h2>
              <p className="small">
                {room.short_name} · {kindLabel(room.kind)} · {room.capacity !== null ? `${room.capacity} places` : "capacité inconnue"}
                {room.active ? "" : " · désactivée"}
              </p>
              <p className="muted small">
                Occupation : {fmtDuration(loadOf("even"))} en semaine paire, {fmtDuration(loadOf("odd"))} en semaine impaire. Créneaux hachurés :
                salle indisponible. Glisser un cours vérifie la classe, le professeur et la salle.
              </p>
            </section>
          ) : teacherView && teacher ? (
            <section className="card">
              <h2>{teacher.name}</h2>
              {teacherReport && (
                <table className="table compact">
                  <tbody>
                    <tr>
                      <td>Service affecté (moyenne)</td>
                      <td>{fmtDuration(teacherReport.assigned_weekly)}</td>
                    </tr>
                    <tr>
                      <td>Placé semaine paire / impaire</td>
                      <td>
                        {fmtDuration(teacherReport.placed_even)} / {fmtDuration(teacherReport.placed_odd)}
                      </td>
                    </tr>
                    <tr>
                      <td>Objectif</td>
                      <td>{teacherReport.target !== null ? fmtDuration(teacherReport.target) : "—"}</td>
                    </tr>
                  </tbody>
                </table>
              )}
              <p className="small">
                {teacherReport?.assignments.map((a) => `${short(a.subject_id)} ${className(a.class_id)}`).join(" · ") || (
                  <span className="muted">Aucune affectation.</span>
                )}
              </p>
            </section>
          ) : groupView && group ? (
            <section className="card">
              <h2>{group.name}</h2>
              <p className="small">Élèves : {groupPops(project, group).map((k) => popName(project, k)).join(", ")}</p>
              <VolumePanel
                report={(() => {
                  const g = report.groups?.find((x) => x.group_id === group.id);
                  return g
                    ? { class_id: 0, status: "complete" as const, subjects: g.subjects, total_weekly_expected: g.subjects.reduce((a, x) => a + x.weekly_expected, 0), total_even: g.subjects.reduce((a, x) => a + x.even, 0), total_odd: g.subjects.reduce((a, x) => a + x.odd, 0), total_remaining: g.total_remaining }
                    : undefined;
                })()}
                subjects={project.subjects}
              />
            </section>
          ) : (
            <>
              <section className="card">
                <h2>Volumes {cls?.name}{classGroups.length > 0 ? " (classe entière)" : ""}</h2>
                <VolumePanel report={classReport} subjects={project.subjects} />
              </section>
              {cls && isDivided(project, cls.id) && (
                <section className="card">
                  <h2>Heures reçues par population</h2>
                  <table className="table compact">
                    <thead>
                      <tr>
                        <th>Population</th>
                        <th>Prévu / sem.</th>
                        <th>Paire</th>
                        <th>Impaire</th>
                      </tr>
                    </thead>
                    <tbody>
                      {(report.populations ?? [])
                        .filter((p) => p.class_id === cls.id)
                        .map((p) => (
                          <tr key={p.pop}>
                            <td>{p.name}</td>
                            <td>{fmtDuration(p.total_weekly_expected)}</td>
                            <td>{fmtDuration(p.total_even)}</td>
                            <td>{fmtDuration(p.total_odd)}</td>
                          </tr>
                        ))}
                    </tbody>
                  </table>
                </section>
              )}
            </>
          )}
          <IssuesPanel issues={viewIssues} onOpen={focusIssue} />
        </aside>
      </div>

      {form && (form.lesson || selectedClassId !== null) && (
        <LessonForm
          project={project}
          classId={form.lesson?.class_id ?? selectedClassId!}
          groupId={form.lesson ? (form.lesson.group_id ?? null) : popFilter.startsWith("group-") ? Number(popFilter.slice(6)) : null}
          report={state.report.classes.find((c) => c.class_id === (form.lesson?.class_id ?? selectedClassId))}
          lesson={form.lesson}
          initial={form.initial ?? { day: project.settings.days.find((d) => d.enabled)?.day ?? 0, start: 8 * 60, weeks: "both" }}
          onClose={() => setForm(null)}
          onAligned={(project.alignments ?? []).length > 0 ? (at) => {
            setForm(null);
            setAlignedAt(at);
          } : undefined}
        />
      )}
      {alignedAt && <AlignedSessionDialog project={project} classId={selectedClassId} initial={alignedAt} onClose={() => setAlignedAt(null)} />}
      {exportOpen && <ExportDialog initialView={roomView ? "room" : teacherView ? "teacher" : groupView ? "group" : "class"} onClose={() => setExportOpen(false)} />}
      {genOpen && <GenerationDialog classId={otherView ? null : selectedClassId} onClose={() => setGenOpen(false)} onPreview={() => setPreview(true)} />}
    </div>
  );
}
