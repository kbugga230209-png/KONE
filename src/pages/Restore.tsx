import { Changes } from "../describe";
import type { Operation } from "../types";
import { Button, invoke, Panel, Status, useActions, useLoad, when } from "../ui";

export const canUndo = (status: string) => ["applied", "pending", "restore_failed"].includes(status);

export default function Restore() {
  const history = useLoad<Operation[]>("history");
  const logs = useLoad<[number, string][]>("logs");
  const { ask, run, busy } = useActions();
  const refresh = () => Promise.all([history.reload(), logs.reload()]);
  const live = history.data?.filter((o) => canUndo(o.status)) ?? [];

  const undoAll = () =>
    run(async () => {
      if (!(await ask("Undo everything?", `${live.length} change(s) will be restored, newest first.`)))
        return;
      const errors = await invoke<string[]>("rollback_all");
      await refresh();
      if (errors.length) throw errors.join("\n");
      return "All changes restored";
    });

  return (
    <>
      <Panel
        title="Changes"
        action={
          <div className="flex gap-2">
            <Button
              disabled={busy}
              onClick={() =>
                run(async () => {
                  await invoke("restore_point");
                  await refresh();
                  return "Restore point created";
                })
              }
            >
              Create Windows restore point
            </Button>
            <Button primary disabled={busy || !live.length} onClick={undoAll}>
              Undo all
            </Button>
          </div>
        }
      >
        <Status
          error={history.error}
          loading={history.loading && !history.data}
          empty={history.data?.length === 0 ? "KONE has not changed anything" : undefined}
        />
        {history.data?.map((o) => (
          <details key={o.id} className="border-t border-line py-2">
            <summary className="cursor-pointer">
              {o.title}{" "}
              <span className="text-mute text-xs">
                {when(o.at)} · {o.status.replace("_", " ")}
              </span>
            </summary>
            <div className="pl-4 pt-2">
              <Changes changes={o.changes} />
              {canUndo(o.status) && (
                <Button
                  disabled={busy}
                  onClick={() =>
                    run(async () => {
                      if (!(await ask(`Undo “${o.title}”?`, "The backed-up values will be restored.")))
                        return;
                      await invoke("rollback", { id: o.id });
                      await refresh();
                      return "Previous values restored";
                    })
                  }
                >
                  Undo
                </Button>
              )}
            </div>
          </details>
        ))}
      </Panel>
      <Panel title="Operation log">
        <Status error={logs.error} empty={logs.data?.length === 0 ? "Empty" : undefined} />
        {logs.data?.map(([at, message], i) => (
          <div key={i} className="font-mono text-xs">
            {when(at)} {message}
          </div>
        ))}
      </Panel>
    </>
  );
}
