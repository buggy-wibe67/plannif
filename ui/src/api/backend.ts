// Transport vers le service Rust (edt-app). L'interface n'accède jamais à SQLite :
// - dans l'application de bureau, via la commande Tauri unique « api » ;
// - dans un navigateur (développement, future version web), via HTTP POST /api/<commande>.

import type { ApiError } from "./types";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export class BackendError extends Error implements ApiError {
  code: string;
  issues: ApiError["issues"];
  constructor(e: ApiError) {
    super(e.message);
    this.code = e.code;
    this.issues = e.issues ?? [];
  }
}

function toApiError(e: unknown): ApiError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const x = e as ApiError;
    return { code: x.code, message: x.message, issues: x.issues ?? [] };
  }
  return { code: "TRANSPORT", message: `Erreur de communication avec le moteur : ${String(e)}`, issues: [] };
}

export async function call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import("@tauri-apps/api/core");
    try {
      return (await invoke("api", { method, params })) as T;
    } catch (e) {
      throw new BackendError(toApiError(e));
    }
  }
  let resp: Response;
  try {
    resp = await fetch(`/api/${method}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(params),
    });
  } catch (e) {
    throw new BackendError(toApiError(e));
  }
  const text = await resp.text();
  let data: unknown = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    throw new BackendError({ code: "TRANSPORT", message: `Réponse illisible du moteur (${resp.status}).`, issues: [] });
  }
  if (!resp.ok) throw new BackendError(toApiError(data));
  return data as T;
}

/** Enregistre un fichier texte choisi par l'utilisateur. Retourne false si annulé. */
export async function saveTextFile(
  filename: string,
  content: string,
  exportViaPath: (path: string) => Promise<void>,
  filter: { name: string; extension: string; mime: string } = { name: "Projet JSON", extension: "json", mime: "application/json" },
): Promise<boolean> {
  if (isTauri()) {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({ defaultPath: filename, filters: [{ name: filter.name, extensions: [filter.extension] }] });
    if (!path) return false;
    await exportViaPath(path);
    return true;
  }
  const blob = new Blob([content], { type: filter.mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return true;
}
