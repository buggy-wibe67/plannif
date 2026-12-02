// Exports des emplois du temps : CSV (tableur) et page HTML imprimable (impression ou PDF
// depuis le navigateur). Le contenu est produit par le moteur ; les données sont échappées.

import { useState } from "react";
import { saveTextFile } from "../api/backend";
import { api } from "../api/client";
import { useStore } from "../store";

type View = "class" | "teacher" | "room" | "group";
type Weeks = "even" | "odd" | "both";

export function ExportDialog({
  onClose,
  initialView,
}: {
  onClose: () => void;
  initialView: View;
}) {
  const { state, attempt, notify } = useStore();
  const project = state!.project;
  const [format, setFormat] = useState<"csv" | "html">("html");
  const [view, setView] = useState<View>(initialView);
  const [weeks, setWeeks] = useState<Weeks>("both");

  const run = async () => {
    const date = new Date().toLocaleString("fr-FR");
    const data = await attempt(() =>
      api.exportTimetable(format, view, weeks, date),
    );
    if (!data) return;
    const filter =
      format === "csv"
        ? { name: "CSV", extension: "csv", mime: "text/csv;charset=utf-8" }
        : {
            name: "Page HTML",
            extension: "html",
            mime: "text/html;charset=utf-8",
          };
    const ok = await attempt(() =>
      saveTextFile(
        data.filename,
        data.content,
        (path) =>
          api
            .exportTimetableFile(path, format, view, weeks, date)
            .then(() => undefined),
        filter,
      ),
    );
    if (ok) {
      notify(
        "success",
        format === "csv"
          ? "Export CSV enregistré."
          : "Page HTML enregistrée : ouvrez-la dans un navigateur pour imprimer ou enregistrer en PDF.",
      );
      onClose();
    }
  };

  return (
    <div className="modal-backdrop">
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-title"
      >
        <h2 id="export-title">Exporter les emplois du temps</h2>
        <fieldset className="radio-group">
          <legend>Format</legend>
          <label className="check">
            <input
              type="radio"
              checked={format === "html"}
              onChange={() => setFormat("html")}
            />
            Page HTML imprimable (une grille par page ; impression ou PDF depuis
            le navigateur)
          </label>
          <label className="check">
            <input
              type="radio"
              checked={format === "csv"}
              onChange={() => setFormat("csv")}
            />
            CSV pour tableur (tous les cours : classe, professeur, salle, jour,
            horaires, matière, occurrence)
          </label>
        </fieldset>
        {format === "html" && (
          <>
            <fieldset className="radio-group">
              <legend>Vue</legend>
              <label className="check">
                <input
                  type="radio"
                  checked={view === "class"}
                  onChange={() => setView("class")}
                />
                Par classe ({project.classes.length})
              </label>
              <label className="check">
                <input
                  type="radio"
                  checked={view === "teacher"}
                  disabled={project.teachers.length === 0}
                  onChange={() => setView("teacher")}
                />
                Par professeur ({project.teachers.length})
              </label>
              <label className="check">
                <input
                  type="radio"
                  checked={view === "room"}
                  disabled={project.rooms.length === 0}
                  onChange={() => setView("room")}
                />
                Par salle ({project.rooms.length})
              </label>
              <label className="check">
                <input
                  type="radio"
                  checked={view === "group"}
                  disabled={(project.groups ?? []).length === 0}
                  onChange={() => setView("group")}
                />
                Par groupe ({(project.groups ?? []).length})
              </label>
            </fieldset>
            <fieldset className="radio-group">
              <legend>Semaines</legend>
              <label className="check">
                <input
                  type="radio"
                  checked={weeks === "both"}
                  onChange={() => setWeeks("both")}
                />
                Paire et impaire
              </label>
              <label className="check">
                <input
                  type="radio"
                  checked={weeks === "even"}
                  onChange={() => setWeeks("even")}
                />
                Semaine paire
              </label>
              <label className="check">
                <input
                  type="radio"
                  checked={weeks === "odd"}
                  onChange={() => setWeeks("odd")}
                />
                Semaine impaire
              </label>
            </fieldset>
          </>
        )}
        <p className="muted small">
          L'export reflète le planning actuel
          {state!.dirty
            ? " (y compris les modifications non enregistrées)"
            : ""}
          .
        </p>
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>
            Annuler
          </button>
          <button className="btn primary" onClick={run}>
            Exporter
          </button>
        </div>
      </div>
    </div>
  );
}
