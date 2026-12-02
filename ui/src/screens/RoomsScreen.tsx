// Salles (V2.2) : création, modification, saisie en série, désactivation, suppression,
// disponibilités ; besoins des matières ; salles autorisées par enseignement ; mode
// « avec salles ».

import { useEffect, useState } from "react";
import { BackendError } from "../api/backend";
import { api } from "../api/client";
import { ROOM_KINDS, type Room, type RoomKind } from "../api/types";
import { AvailabilityEditor } from "../components/AvailabilityEditor";
import { useStore } from "../store";

const EMPTY: Room = {
  id: 0,
  name: "",
  short_name: "",
  kind: "ordinary",
  capacity: null,
  active: true,
  unavailable_even: [],
  unavailable_odd: [],
};

export const kindLabel = (k: RoomKind) =>
  ROOM_KINDS.find((x) => x.id === k)?.label ?? k;

function RoomForm({
  room,
  onDone,
}: {
  room: Room;
  onDone: (id: number | null) => void;
}) {
  const { state, run, confirm, notify, setState } = useStore();
  const project = state!.project;
  const [draft, setDraft] = useState<Room>(room);
  const [cap, setCap] = useState(
    room.capacity === null ? "" : String(room.capacity),
  );
  const [series, setSeries] = useState({
    prefix: "Salle ",
    first: 1,
    count: 3,
  });
  useEffect(() => {
    setDraft(room);
    setCap(room.capacity === null ? "" : String(room.capacity));
  }, [room]);
  const parsedCap = cap.trim() === "" ? null : Number(cap);
  const capOk =
    parsedCap === null || (Number.isInteger(parsedCap) && parsedCap > 0);
  const full = { ...draft, capacity: capOk ? parsedCap : null };
  const changed = JSON.stringify(full) !== JSON.stringify(room);
  const used = project.lessons.filter((l) => l.room_id === draft.id).length;

  const save = async () => {
    if (
      await run(
        () => api.upsertRoom(full),
        draft.id ? "Salle modifiée." : "Salle créée.",
      )
    )
      onDone(draft.id || null);
  };

  const createSeries = async () => {
    if (
      await run(
        () => api.addRooms(full, series.prefix, series.first, series.count),
        `${series.count} salle(s) créée(s).`,
      )
    )
      onDone(null);
  };

  const remove = async () => {
    try {
      setState(await api.deleteRoom(draft.id, false));
      notify("success", "Salle supprimée.");
      onDone(null);
    } catch (e) {
      if (e instanceof BackendError && e.code === "CONFIRMATION_REQUISE") {
        if (
          await confirm(
            e.message,
            "Supprimer et retirer la salle de ces cours",
            true,
          )
        ) {
          if (
            await run(
              () => api.deleteRoom(draft.id, true),
              "Salle supprimée ; affectations retirées.",
            )
          )
            onDone(null);
        }
      } else if (e instanceof BackendError)
        notify("error", e.message, e.issues);
    }
  };

  return (
    <section className="card">
      <h2>{draft.id ? `Modifier ${room.name}` : "Nouvelle salle"}</h2>
      <div className="form-grid">
        <label>
          Nom
          <input
            value={draft.name}
            autoFocus={!draft.id}
            placeholder="Salle 12"
            onChange={(e) => setDraft({ ...draft, name: e.target.value })}
          />
        </label>
        <label>
          Libellé court
          <input
            value={draft.short_name}
            placeholder="S12"
            maxLength={8}
            onChange={(e) => setDraft({ ...draft, short_name: e.target.value })}
          />
        </label>
        <label>
          Type
          <select
            value={draft.kind}
            onChange={(e) =>
              setDraft({ ...draft, kind: e.target.value as RoomKind })
            }
          >
            {ROOM_KINDS.map((k) => (
              <option key={k.id} value={k.id}>
                {k.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Capacité (places, facultatif)
          <input
            value={cap}
            placeholder="inconnue"
            inputMode="numeric"
            onChange={(e) => setCap(e.target.value)}
          />
          {!capOk && (
            <span className="error-text small">
              Nombre entier positif, ou vide si inconnue.
            </span>
          )}
        </label>
        <label className="check">
          <input
            type="checkbox"
            checked={draft.active}
            onChange={(e) => setDraft({ ...draft, active: e.target.checked })}
          />
          Active (désactiver garde la salle et son historique, mais elle ne doit
          plus recevoir de cours)
        </label>
      </div>
      <h3>Disponibilités</h3>
      <AvailabilityEditor
        settings={project.settings}
        even={draft.unavailable_even}
        odd={draft.unavailable_odd}
        onChange={(even, odd) =>
          setDraft((d) => ({
            ...d,
            unavailable_even: even,
            unavailable_odd: odd,
          }))
        }
      />
      {draft.id !== 0 && (
        <p className="muted small">{used} cours utilisent cette salle.</p>
      )}
      <div className="modal-actions">
        {draft.id !== 0 && (
          <button
            className="btn danger-outline"
            style={{ marginRight: "auto" }}
            onClick={remove}
          >
            Supprimer
          </button>
        )}
        <button className="btn" onClick={() => onDone(draft.id || null)}>
          {changed ? "Annuler" : "Fermer"}
        </button>
        <button
          className="btn primary"
          disabled={
            !changed || !capOk || !draft.name.trim() || !draft.short_name.trim()
          }
          onClick={save}
        >
          Enregistrer
        </button>
      </div>
      <details className="series">
        <summary>
          Créer plusieurs salles sur ce modèle (type, capacité, disponibilités)
        </summary>
        <div className="inline-form">
          <label>
            Préfixe
            <input
              value={series.prefix}
              onChange={(e) => setSeries({ ...series, prefix: e.target.value })}
              className="narrow"
              aria-label="Préfixe des noms"
            />
          </label>
          <label>
            de
            <input
              type="number"
              min={0}
              value={series.first}
              onChange={(e) =>
                setSeries({
                  ...series,
                  first: Math.max(0, Number(e.target.value) || 0),
                })
              }
              className="narrow"
              aria-label="Premier numéro"
            />
          </label>
          <label>
            nombre
            <input
              type="number"
              min={1}
              max={100}
              value={series.count}
              onChange={(e) =>
                setSeries({
                  ...series,
                  count: Math.max(
                    1,
                    Math.min(100, Number(e.target.value) || 1),
                  ),
                })
              }
              className="narrow"
              aria-label="Nombre de salles"
            />
          </label>
          <button className="btn" disabled={!capOk} onClick={createSeries}>
            Créer {series.prefix}
            {series.first} … {series.prefix}
            {series.first + series.count - 1}
          </button>
        </div>
      </details>
    </section>
  );
}

function SubjectNeeds() {
  const { state, run } = useStore();
  const project = state!.project;
  return (
    <section className="card">
      <h2>Types de salles par matière</h2>
      <p className="muted small">
        Plusieurs types cochés sont des alternatives (une seule salle par
        cours). Aucun type coché : toute salle convient. Aucune salle
        spécialisée n'est imposée par défaut.
      </p>
      <div style={{ overflowX: "auto" }}>
        <table className="table compact">
          <thead>
            <tr>
              <th>Matière</th>
              {ROOM_KINDS.map((k) => (
                <th key={k.id}>{k.label}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {project.subjects.map((s) => (
              <tr key={s.id}>
                <td>{s.name}</td>
                {ROOM_KINDS.map((k) => (
                  <td key={k.id}>
                    <input
                      type="checkbox"
                      aria-label={`${s.name} : ${k.label}`}
                      checked={s.room_kinds.includes(k.id)}
                      onChange={(e) =>
                        run(() =>
                          api.setSubjectRoomKinds(
                            s.id,
                            e.target.checked
                              ? [...s.room_kinds, k.id]
                              : s.room_kinds.filter((x) => x !== k.id),
                          ),
                        )
                      }
                    />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

function AllowedRooms() {
  const { state, run } = useStore();
  const project = state!.project;
  const [classId, setClassId] = useState(project.classes[0]?.id ?? 0);
  const [subjectId, setSubjectId] = useState(project.subjects[0]?.id ?? 0);
  const cls = project.classes.find((c) => c.id === classId);
  const current = cls?.allowed_rooms[String(subjectId)] ?? [];
  if (!cls || project.rooms.length === 0) return null;
  return (
    <section className="card">
      <h2>Salles autorisées pour un enseignement</h2>
      <p className="muted small">
        Facultatif : restreint les salles d'une matière pour une classe (en plus
        des types). Aucune coche : pas de restriction.
      </p>
      <div className="inline-form">
        <select
          value={classId}
          onChange={(e) => setClassId(Number(e.target.value))}
          aria-label="Classe"
        >
          {project.classes.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
        <select
          value={subjectId}
          onChange={(e) => setSubjectId(Number(e.target.value))}
          aria-label="Matière"
        >
          {project.subjects.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </div>
      <div className="chips">
        {project.rooms.map((r) => (
          <label
            key={r.id}
            className={`chip ${current.includes(r.id) ? "on" : ""}`}
          >
            <input
              type="checkbox"
              checked={current.includes(r.id)}
              onChange={(e) =>
                run(() =>
                  api.setAllowedRooms(
                    classId,
                    subjectId,
                    e.target.checked
                      ? [...current, r.id]
                      : current.filter((x) => x !== r.id),
                  ),
                )
              }
            />
            {r.name}
          </label>
        ))}
      </div>
    </section>
  );
}

export function RoomsScreen() {
  const { state, run, notify, setState, attempt } = useStore();
  const [selected, setSelected] = useState<number | null>(null);
  const [creating, setCreating] = useState(false);
  if (!state) return null;
  const project = state.project;
  const room = creating
    ? EMPTY
    : (project.rooms.find((r) => r.id === selected) ?? null);
  const roomIssues = (id: number) =>
    state.report.issues.filter(
      (i) => i.severity === "error" && i.room_ids.includes(id),
    ).length;
  const missing = state.report.issues.filter(
    (i) => i.code === "SALLE_MANQUANTE",
  ).length;

  const autoAssign = async () => {
    const r = await attempt(() => api.assignRooms(null));
    if (r) {
      setState(r.state);
      notify(
        r.unassigned.length > 0 ? "info" : "success",
        `${r.assigned} salle(s) affectée(s)${r.unassigned.length > 0 ? ` ; ${r.unassigned.length} cours sans salle compatible libre à leur position (les cours ne sont pas déplacés)` : ""}.`,
      );
    }
  };

  return (
    <div className="screen">
      <header className="screen-header">
        <h1>Salles</h1>
        <div className="actions">
          <label className="check">
            <input
              type="checkbox"
              checked={project.settings.rooms.enabled}
              onChange={(e) => run(() => api.setRoomsMode(e.target.checked))}
            />
            Mode avec salles
          </label>
          <button
            className="btn"
            onClick={autoAssign}
            disabled={project.rooms.length === 0}
            title="Affecte une salle compatible et libre aux cours placés qui n'en ont pas, sans les déplacer"
          >
            Affecter les salles des cours placés
          </button>
          <button
            className="btn primary"
            onClick={() => {
              setCreating(true);
              setSelected(null);
            }}
          >
            Ajouter une salle
          </button>
        </div>
      </header>
      <p className="muted small">
        {project.settings.rooms.enabled
          ? `Mode avec salles : un planning n'est complet que si chaque cours a une salle valide${missing > 0 ? ` (${missing} cours sans salle)` : ""}.`
          : "Mode sans salles : les salles affectées sont contrôlées, mais un cours sans salle reste valide."}{" "}
        La capacité n'est contrôlée que si l'effectif de la classe (écran «
        Classes ») et la capacité de la salle sont renseignés.
      </p>
      <div className="two-columns teachers-layout">
        <div>
          <section className="card">
            {project.rooms.length === 0 ? (
              <p className="muted">
                Aucune salle. Ajoutez-en une, puis utilisez « Créer plusieurs
                salles sur ce modèle » pour la saisie en série.
              </p>
            ) : (
              <table className="table compact">
                <thead>
                  <tr>
                    <th>Salle</th>
                    <th>Type</th>
                    <th>Capacité</th>
                    <th>Cours</th>
                    <th></th>
                  </tr>
                </thead>
                <tbody>
                  {project.rooms.map((r) => (
                    <tr
                      key={r.id}
                      className={`${r.id === selected ? "row-active" : ""} clickable ${r.active ? "" : "muted"}`}
                      onClick={() => {
                        setSelected(r.id);
                        setCreating(false);
                      }}
                    >
                      <td>
                        <strong>{r.short_name}</strong> {r.name}
                      </td>
                      <td>{kindLabel(r.kind)}</td>
                      <td>{r.capacity ?? "—"}</td>
                      <td>
                        {
                          project.lessons.filter((l) => l.room_id === r.id)
                            .length
                        }
                      </td>
                      <td className="small">
                        {!r.active && "désactivée "}
                        {roomIssues(r.id) > 0 && (
                          <span className="error-text">
                            ⚠ {roomIssues(r.id)}
                          </span>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
          <SubjectNeeds />
          <AllowedRooms />
        </div>
        <div>
          {room && (
            <RoomForm
              room={room}
              onDone={(id) => {
                setCreating(false);
                setSelected(id);
              }}
            />
          )}
        </div>
      </div>
    </div>
  );
}
