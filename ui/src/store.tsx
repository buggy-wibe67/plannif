// État global de l'interface : projet ouvert, écran courant, notifications, confirmations
// et génération en cours.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { BackendError } from "./api/backend";
import { api } from "./api/client";
import type { Issue, JobStatus, StateView } from "./api/types";

export type Screen = "projects" | "classes" | "subjects" | "teachers" | "assignments" | "settings" | "timetable" | "validation" | "help";

export interface Toast {
  id: number;
  kind: "error" | "info" | "success";
  text: string;
  details?: Issue[];
}

interface ConfirmRequest {
  message: string;
  confirmLabel: string;
  danger: boolean;
  resolve: (ok: boolean) => void;
}

interface Store {
  state: StateView | null;
  setState: (s: StateView | null) => void;
  screen: Screen;
  setScreen: (s: Screen) => void;
  toasts: Toast[];
  notify: (kind: Toast["kind"], text: string, details?: Issue[]) => void;
  dismiss: (id: number) => void;
  /** Exécute une commande qui renvoie le nouvel état ; affiche l'erreur éventuelle. */
  run: (f: () => Promise<StateView>, success?: string) => Promise<boolean>;
  /** Exécute une commande quelconque ; affiche l'erreur éventuelle. */
  attempt: <T>(f: () => Promise<T>) => Promise<T | undefined>;
  confirm: (message: string, confirmLabel?: string, danger?: boolean) => Promise<boolean>;
  confirmRequest: ConfirmRequest | null;
  answerConfirm: (ok: boolean) => void;
  selectedClassId: number | null;
  setSelectedClassId: (id: number | null) => void;
  job: JobStatus | null;
  setJob: (j: JobStatus | null) => void;
}

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("StoreProvider manquant");
  return s;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<StateView | null>(null);
  const [screen, setScreen] = useState<Screen>("projects");
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);
  const [selectedClassId, setSelectedClassId] = useState<number | null>(null);
  const [job, setJob] = useState<JobStatus | null>(null);
  const nextId = useRef(1);

  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);

  const notify = useCallback(
    (kind: Toast["kind"], text: string, details?: Issue[]) => {
      const id = nextId.current++;
      setToasts((t) => [...t.slice(-3), { id, kind, text, details }]);
      setTimeout(() => dismiss(id), kind === "error" ? 12000 : 4000);
    },
    [dismiss],
  );

  const showError = useCallback(
    (e: unknown) => {
      if (e instanceof BackendError) notify("error", e.message, e.issues);
      else notify("error", String(e));
    },
    [notify],
  );

  const run = useCallback(
    async (f: () => Promise<StateView>, success?: string) => {
      try {
        const s = await f();
        setState(s);
        if (success) notify("success", success);
        return true;
      } catch (e) {
        showError(e);
        return false;
      }
    },
    [notify, showError],
  );

  const attempt = useCallback(
    async <T,>(f: () => Promise<T>) => {
      try {
        return await f();
      } catch (e) {
        showError(e);
        return undefined;
      }
    },
    [showError],
  );

  const confirm = useCallback(
    (message: string, confirmLabel = "Confirmer", danger = false) =>
      new Promise<boolean>((resolve) => setConfirmRequest({ message, confirmLabel, danger, resolve })),
    [],
  );

  const answerConfirm = useCallback(
    (ok: boolean) => {
      confirmRequest?.resolve(ok);
      setConfirmRequest(null);
    },
    [confirmRequest],
  );

  // Reprend l'état si le moteur a déjà un projet ouvert (rechargement de la page).
  useEffect(() => {
    api
      .getState()
      .then((s) => {
        if (s) {
          setState(s);
          setScreen("timetable");
        }
      })
      .catch(() => {});
  }, []);

  // Garde une classe sélectionnée valide.
  useEffect(() => {
    if (!state) return;
    if (selectedClassId === null || !state.project.classes.some((c) => c.id === selectedClassId)) {
      setSelectedClassId(state.project.classes[0]?.id ?? null);
    }
  }, [state, selectedClassId]);

  const value = useMemo<Store>(
    () => ({
      state,
      setState,
      screen,
      setScreen,
      toasts,
      notify,
      dismiss,
      run,
      attempt,
      confirm,
      confirmRequest,
      answerConfirm,
      selectedClassId,
      setSelectedClassId,
      job,
      setJob,
    }),
    [state, screen, toasts, notify, dismiss, run, attempt, confirm, confirmRequest, answerConfirm, selectedClassId, job],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
