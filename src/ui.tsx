import { invoke } from "@tauri-apps/api/core";
import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";

export { invoke };

export const gb = (bytes: number) => `${(bytes / 1024 ** 3).toFixed(bytes < 1024 ** 3 ? 2 : 1)} GB`;
export const num = (v: number | null | undefined, unit = "", digits = 0) =>
  v == null ? "n/a" : `${v.toFixed(digits)}${unit}`;
export const when = (unix: number) => new Date(unix * 1000).toLocaleString();

/** Load on mount; `reload` refetches and keeps old data on screen meanwhile. */
export function useLoad<T>(command: string, args?: Record<string, unknown>) {
  const [state, set] = useState<{ data?: T; error?: string; loading: boolean }>({ loading: true });
  const key = JSON.stringify(args ?? {});
  const reload = useCallback(async () => {
    set((s) => ({ ...s, loading: true }));
    try {
      set({ data: await invoke<T>(command, JSON.parse(key)), loading: false });
    } catch (e) {
      set((s) => ({ ...s, error: String(e), loading: false }));
    }
  }, [command, key]);
  useEffect(() => {
    void reload();
  }, [reload]);
  return { ...state, reload };
}

export function Status({ error, loading, empty }: { error?: string; loading?: boolean; empty?: string }) {
  if (error)
    return (
      <p role="alert" className="text-bad py-3">
        {error}
      </p>
    );
  if (loading) return <p className="text-mute py-3">Loading…</p>;
  return empty ? <p className="text-mute py-3">{empty}</p> : null;
}

export function Button(props: React.ButtonHTMLAttributes<HTMLButtonElement> & { primary?: boolean }) {
  const { primary, className = "", ...rest } = props;
  const look = primary ? "bg-lime text-ink border-lime font-semibold" : "border-line hover:border-mute";
  return (
    <button
      type="button"
      className={`rounded border px-3 py-1.5 transition-colors ${look} ${className}`}
      {...rest}
    />
  );
}

export function Panel({
  title,
  action,
  children,
}: {
  title: string;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="bg-panel border border-line rounded-lg p-4 mb-4">
      <div className="flex justify-between items-center gap-3 mb-2">
        <h2 className="text-base">{title}</h2>
        {action}
      </div>
      {children}
    </section>
  );
}

type Ask = (title: string, detail: ReactNode) => Promise<boolean>;
type Run = (task: () => Promise<string | void>) => Promise<void>;
const Context = createContext<{ ask: Ask; run: Run; busy: boolean }>(null!);
export const useActions = () => useContext(Context);

/** Confirmation dialog, busy state and result messages shared by every screen. */
export function Actions({ children }: { children: ReactNode }) {
  const [pending, setPending] = useState<{ title: string; detail: ReactNode; done: (ok: boolean) => void }>();
  const [note, setNote] = useState<{ text: string; bad?: boolean }>();
  const [busy, setBusy] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const ask: Ask = (title, detail) => new Promise((done) => setPending({ title, detail, done }));
  const run: Run = async (task) => {
    setBusy(true);
    setNote(undefined);
    try {
      const text = await task();
      if (text) setNote({ text });
    } catch (e) {
      setNote({ text: String(e), bad: true });
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    if (pending) dialog.current?.showModal?.();
  }, [pending]);
  const answer = (ok: boolean) => {
    pending?.done(ok);
    setPending(undefined);
  };
  return (
    <Context.Provider value={{ ask, run, busy }}>
      {children}
      {(busy || note) && (
        <div
          role="status"
          className={`fixed bottom-4 right-4 max-w-md rounded-lg border bg-panel px-4 py-3 whitespace-pre-line ${note?.bad ? "border-bad" : "border-lime"}`}
        >
          {busy ? "Working…" : note?.text}
          {!busy && (
            <button className="ml-3 text-mute" onClick={() => setNote(undefined)}>
              Close
            </button>
          )}
        </div>
      )}
      {pending && (
        <dialog
          ref={dialog}
          onCancel={() => answer(false)}
          className="m-auto w-full max-w-lg rounded-lg border border-line bg-panel text-text p-5 backdrop:bg-black/70"
        >
          <h2 className="text-lg mb-2">{pending.title}</h2>
          <div className="text-mute max-h-72 overflow-auto mb-4">{pending.detail}</div>
          <div className="flex justify-end gap-2">
            <Button onClick={() => answer(false)}>Cancel</Button>
            <Button primary onClick={() => answer(true)}>
              Confirm
            </Button>
          </div>
        </dialog>
      )}
    </Context.Provider>
  );
}
