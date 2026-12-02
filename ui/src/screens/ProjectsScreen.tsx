import { useEffect, useRef, useState } from "react";
import { saveTextFile } from "../api/backend";
import { api } from "../api/client";
import type { NewProjectInput, ProjectSummary, SetupPreview, StaffingReport } from "../api/types";
import { fmtDuration } from "../util/time";
import { StatusBadge } from "../App";
import { useStore } from "../store";

function currentSchoolYear(): string {
  const d = new Date();
  const y = d.getMonth() >= 6 ? d.getFullYear() : d.getFullYear() - 1;
  return `${y}-${y + 1}`;
}

const LEVEL_LABELS = ["6e", "5e", "4e", "3e"];

/** Parcours simplifié : nom + nombre de classes par niveau, récapitulatif, création en une fois. */
function SimpleWizard({ onClose }: { onClose: () => void }) {
  const { state, run, setScreen, confirm } = useStore();
  const [name, setName] = useState("");
  const [counts, setCounts] = useState<number[]>([4, 4, 4, 4]);
  const [preview, setPreview] = useState<SetupPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const showRecap = async () => {
    try {
      setError(null);
      setPreview(await api.simpleSetupPreview(name, counts));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const create = async () => {
    if (state?.dirty && !(await confirm("Le projet ouvert a des modifications non enregistrées. Les abandonner ?", "Abandonner les modifications", true))) return;
    if (await run(() => api.createSimpleProject(name, counts), "Collège créé : classes, professeurs, salles et première répartition.")) {
      onClose();
      setScreen("staffing");
    }
  };
  const incomplete = preview ? preview.subjects.filter((s) => !s.in_range) : [];
  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby="simple-title">
        <h2 id="simple-title">Créer un collège</h2>
        {!preview ? (
          <>
            <label className="wizard-field">
              Nom du projet
              <input aria-label="Nom du projet" placeholder="Collège Jean Jaurès" value={name} autoFocus onChange={(e) => setName(e.target.value)} />
            </label>
            <div className="form-grid">
              {LEVEL_LABELS.map((l, i) => (
                <label key={l}>
                  Classes de {l}
                  <input
                    aria-label={`Nombre de classes de ${l}`}
                    type="number"
                    min={0}
                    max={30}
                    value={counts[i]}
                    onChange={(e) => setCounts(counts.map((c, k) => (k === i ? Math.max(0, Math.min(30, Number(e.target.value) || 0)) : c)))}
                  />
                </label>
              ))}
            </div>
            <p className="muted small">
              Horaires, volumes et paramètres par défaut ; tout reste modifiable ensuite. Les classes, les professeurs (un par matière, avec leur salle) et
              une première répartition sont créés automatiquement.
            </p>
            {error && <p className="error-text small">{error}</p>}
          </>
        ) : (
          <div className="recap">
            <p>
              <strong>{preview.class_names.length} classes</strong> : {preview.class_names.join(", ")}
            </p>
            <p>
              <strong>{preview.teachers.length} professeurs</strong> et <strong>{preview.rooms} salles personnelles</strong> (une par professeur).
            </p>
            <table className="table compact">
              <thead>
                <tr>
                  <th>Matière</th>
                  <th>Besoin / semaine</th>
                  <th>Professeurs</th>
                  <th>Services</th>
                </tr>
              </thead>
              <tbody>
                {preview.subjects.map((s) => (
                  <tr key={s.subject_id}>
                    <td>{s.subject_name}</td>
                    <td>{fmtDuration(s.need_weekly)}</td>
                    <td>{s.teachers}</td>
                    <td className={s.in_range ? "" : "service-under"}>{s.loads.map(fmtDuration).join(", ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {incomplete.length > 0 && (
              <p className="small service-under">
                {incomplete.length} matière(s) avec un service hors de {fmtDuration(preview.min_weekly)}–{fmtDuration(preview.max_weekly)} : ce sont des alertes de
                préparation, à ajuster ensuite (aucune heure n'est inventée).
              </p>
            )}
            <ul className="small">
              {preview.assumptions.map((a, i) => (
                <li key={i}>{a}</li>
              ))}
            </ul>
          </div>
        )}
        <div className="modal-actions">
          <button className="btn" onClick={preview ? () => setPreview(null) : onClose}>
            {preview ? "Modifier" : "Annuler"}
          </button>
          {!preview ? (
            <button className="btn primary" disabled={!name.trim() || counts.every((c) => c === 0)} onClick={showRecap}>
              Voir le récapitulatif
            </button>
          ) : (
            <button className="btn primary" onClick={create}>
              Créer le collège
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/** Tableau de bord du projet ouvert : état et bouton pour poursuivre. */
function Dashboard() {
  const { state, setScreen } = useStore();
  const [r, setR] = useState<StaffingReport | null>(null);
  useEffect(() => {
    api.staffingReport().then(setR).catch(() => setR(null));
  }, [state?.revision, state?.project.id]);
  if (!state || !r) return null;
  const remaining = r.teachings_total - r.teachings_assigned;
  const timetableDone = state.report.status === "complete";
  const next = state.project.classes.length === 0 ? "classes" : remaining > 0 ? "staffing" : timetableDone ? "validation" : "timetable";
  const nextLabel = { classes: "Ajouter des classes", staffing: "Continuer : répartition", timetable: "Continuer : emplois du temps", validation: "Voir la validation" }[next];
  return (
    <section className="card" aria-label="Tableau de bord">
      <h2>{state.project.name}</h2>
      <div className="kpis">
        <div className="kpi">
          <strong>{r.classes}</strong> classes
        </div>
        <div className="kpi">
          <strong>{r.teachers.length}</strong> professeurs
        </div>
        <div className={`kpi ${remaining > 0 ? "warn" : ""}`}>
          <strong>
            {r.teachings_assigned} / {r.teachings_total}
          </strong>
          enseignements attribués{remaining > 0 ? `, ${remaining} restants` : ""}
        </div>
        <div className={`kpi ${r.under + r.over > 0 ? "warn" : ""}`}>
          <strong>{r.under + r.over}</strong>
          services incomplets ou surchargés
        </div>
        <div className="kpi">
          <strong>{state.report.status === "complete" ? "complets" : state.report.status === "invalid" ? "à corriger" : "à générer"}</strong>
          emplois du temps
        </div>
      </div>
      <button className="btn primary" onClick={() => setScreen(next)}>
        {nextLabel}
      </button>
    </section>
  );
}

function NewProjectWizard({ onClose }: { onClose: () => void }) {
  const { state, run, setScreen, confirm } = useStore();
  const [input, setInput] = useState<NewProjectInput>({
    name: "",
    school_year: currentSchoolYear(),
    class_counts: [4, 4, 4, 4],
    wednesday_afternoon_off: false,
  });
  const names = (prefix: string, n: number) =>
    Array.from({ length: Math.min(n, 4) }, (_, i) => `${prefix}${String.fromCharCode(65 + i)}`).join(", ") + (n > 4 ? "…" : "");

  const submit = async () => {
    if (state?.dirty && !(await confirm("Le projet ouvert a des modifications non enregistrées. Les abandonner ?", "Abandonner les modifications", true))) return;
    if (await run(() => api.createProject(input), "Projet créé.")) {
      onClose();
      setScreen("subjects");
    }
  };

  return (
    <div className="modal-backdrop">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
        <h2 id="wizard-title">Nouveau projet d'établissement</h2>
        <div className="form-grid">
          <label>
            Nom de l'établissement
            <input autoFocus value={input.name} onChange={(e) => setInput({ ...input, name: e.target.value })} placeholder="Collège Jean Moulin" />
          </label>
          <label>
            Année scolaire
            <input value={input.school_year} onChange={(e) => setInput({ ...input, school_year: e.target.value })} />
          </label>
        </div>
        <h3>Nombre de classes par niveau</h3>
        <div className="level-counts">
          {(["6", "5", "4", "3"] as const).map((lvl, i) => (
            <label key={lvl} className="level-count">
              <span className="level-label">{lvl}e</span>
              <input
                type="number"
                min={0}
                max={30}
                value={input.class_counts[i]}
                onChange={(e) => {
                  const counts = [...input.class_counts] as NewProjectInput["class_counts"];
                  counts[i] = Math.max(0, Math.min(30, Number(e.target.value) || 0));
                  setInput({ ...input, class_counts: counts });
                }}
              />
              <span className="muted small">{input.class_counts[i] > 0 ? names(lvl, input.class_counts[i]) : "aucune"}</span>
            </label>
          ))}
        </div>
        <label className="check">
          <input
            type="checkbox"
            checked={input.wednesday_afternoon_off}
            onChange={(e) => setInput({ ...input, wednesday_afternoon_off: e.target.checked })}
          />
          Pas de cours le mercredi après-midi (modifiable ensuite dans les paramètres)
        </label>
        <p className="muted small">
          Les matières et volumes horaires sont préremplis avec un profil de départ modifiable (25h en 6e, 26h en 5e, 4e et 3e). Horaires
          initiaux : lundi au vendredi, 08h00–17h00.
        </p>
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button className="btn primary" onClick={submit} disabled={!input.name.trim() || !input.school_year.trim()}>
            Créer le projet
          </button>
        </div>
      </div>
    </div>
  );
}

export function ProjectsScreen() {
  const { state, setState, run, attempt, confirm, notify, setScreen } = useStore();
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [wizard, setWizard] = useState(false);
  const [simple, setSimple] = useState(false);
  const [meta, setMeta] = useState({ name: "", year: "" });
  const fileInput = useRef<HTMLInputElement>(null);

  const refresh = async () => {
    const list = await attempt(api.listProjects);
    if (list) setProjects(list);
  };

  useEffect(() => {
    refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state?.project.id, state?.dirty]);

  useEffect(() => {
    if (state) setMeta({ name: state.project.name, year: state.project.school_year });
  }, [state?.project.name, state?.project.school_year]);

  const guardDirty = async () => !state?.dirty || (await confirm("Le projet ouvert a des modifications non enregistrées. Les abandonner ?", "Abandonner les modifications", true));

  const open = async (id: string) => {
    if (!(await guardDirty())) return;
    if (await run(() => api.openProject(id))) setScreen("timetable");
  };

  const demo = async () => {
    if (!(await guardDirty())) return;
    if (await run(api.createDemoProject, "Projet de démonstration créé (une classe par niveau, emploi du temps généré).")) setScreen("timetable");
  };

  const demoRooms = async () => {
    if (!(await guardDirty())) return;
    if (await run(api.createDemoRoomsProject, "Démonstration avec salles créée (8 classes, salles spécialisées partagées).")) setScreen("timetable");
  };

  const demoGroups = async () => {
    if (!(await guardDirty())) return;
    if (await run(api.createDemoGroupsProject, "Démonstration avec groupes créée (2 classes, demi-groupes, dédoublement aligné, barrette de LV2).")) setScreen("timetable");
  };

  const duplicate = async (p: ProjectSummary) => {
    const r = await attempt(() => api.duplicateProject(p.id));
    if (r) {
      notify("success", `Copie créée : ${r.name}`);
      refresh();
    }
  };

  const remove = async (p: ProjectSummary) => {
    if (!(await confirm(`Supprimer définitivement le projet « ${p.name} » de la base locale ? Cette action est irréversible.`, "Supprimer", true))) return;
    const ok = await attempt(() => api.deleteProject(p.id));
    if (ok !== undefined) {
      if (state?.project.id === p.id) setState(null);
      notify("success", "Projet supprimé.");
      refresh();
    }
  };

  const exportJson = async () => {
    const data = await attempt(api.exportProjectJson);
    if (!data) return;
    const ok = await attempt(() => saveTextFile(data.filename, data.content, (path) => api.exportProjectFile(path).then(() => undefined)));
    if (ok) notify("success", "Projet exporté en JSON.");
  };

  const importJson = async (file: File) => {
    const content = await file.text();
    const r = await attempt(() => api.importProjectJson(content));
    if (r) {
      notify("success", `Projet importé : ${r.name}. Le projet ouvert n'a pas été modifié.`);
      refresh();
    }
  };

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Projets</h1>
        <div className="actions">
          <button className="btn primary" onClick={() => setSimple(true)}>
            Créer un collège
          </button>
          <button className="btn" onClick={() => setWizard(true)} title="Création détaillée : projet vide (année, mercredi après-midi…), professeurs et affectations à saisir">
            Nouveau projet
          </button>
          <button className="btn" onClick={demo}>
            Projet de démonstration
          </button>
          <button className="btn" onClick={demoRooms}>
            Démonstration avec salles
          </button>
          <button className="btn" onClick={demoGroups}>
            Démonstration avec groupes
          </button>
          <button className="btn" onClick={() => fileInput.current?.click()}>
            Importer (JSON)
          </button>
          <input
            ref={fileInput}
            type="file"
            accept=".json,application/json"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) importJson(f);
              e.target.value = "";
            }}
          />
        </div>
      </header>

      <Dashboard />
      {state && (
        <section className="card">
          <h2>Projet ouvert</h2>
          <div className="form-grid">
            <label>
              Nom de l'établissement
              <input value={meta.name} onChange={(e) => setMeta({ ...meta, name: e.target.value })} />
            </label>
            <label>
              Année scolaire
              <input value={meta.year} onChange={(e) => setMeta({ ...meta, year: e.target.value })} />
            </label>
          </div>
          <div className="actions">
            <button
              className="btn"
              disabled={meta.name === state.project.name && meta.year === state.project.school_year}
              onClick={() => run(() => api.updateProjectMeta(meta.name, meta.year), "Informations mises à jour.")}
            >
              Appliquer
            </button>
            <button className="btn" onClick={exportJson}>
              Exporter en JSON
            </button>
            <button
              className="btn"
              onClick={async () => {
                if (!(await guardDirty())) return;
                await attempt(api.closeProject);
                setState(null);
              }}
            >
              Fermer le projet
            </button>
          </div>
        </section>
      )}

      <section className="card">
        <h2>Projets enregistrés</h2>
        {projects.length === 0 ? (
          <p className="muted">Aucun projet. Créez un projet ou ouvrez le projet de démonstration.</p>
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th>Établissement</th>
                <th>Année</th>
                <th>Classes</th>
                <th>Cours</th>
                <th>Planning</th>
                <th>Modifié le</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {projects.map((p) => (
                <tr key={p.id} className={state?.project.id === p.id ? "row-active" : ""}>
                  <td>
                    <strong>{p.name}</strong>
                    {state?.project.id === p.id && <span className="muted small"> (ouvert)</span>}
                  </td>
                  <td>{p.school_year}</td>
                  <td>{p.class_count}</td>
                  <td>{p.lesson_count}</td>
                  <td>
                    <StatusBadge status={p.status} />
                  </td>
                  <td className="muted small">{new Date(p.updated_at * 1000).toLocaleString("fr-FR")}</td>
                  <td className="row-actions">
                    <button className="btn small primary" onClick={() => open(p.id)}>
                      Ouvrir
                    </button>
                    <button className="btn small" onClick={() => duplicate(p)}>
                      Dupliquer
                    </button>
                    <button className="btn small danger-outline" onClick={() => remove(p)}>
                      Supprimer
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="muted small">
          Les projets sont enregistrés localement (SQLite) sur cet ordinateur. Un planning incomplet peut être enregistré : il est alors signalé
          « Incomplet ».
        </p>
      </section>
      {wizard && <NewProjectWizard onClose={() => setWizard(false)} />}
      {simple && <SimpleWizard onClose={() => setSimple(false)} />}
    </div>
  );
}
