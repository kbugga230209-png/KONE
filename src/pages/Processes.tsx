import { useEffect, useState } from "react";
import { describeTarget } from "../describe";
import type { Process, Target } from "../types";
import { Button, gb, invoke, Panel, Status, useActions, useLoad } from "../ui";

type Startup = {
  name: string;
  command: string;
  enabled: boolean;
  machine: boolean;
  approval: Target;
  undo?: number | null;
};
type FolderEntry = {
  name: string;
  path: string;
  size: number;
  machine: boolean;
  toggleable: boolean;
  enabled: boolean;
  undo?: number | null;
};

export default function Processes() {
  const procs = useLoad<Process[]>("processes");
  const startup = useLoad<Startup[]>("startup_apps");
  const folder = useLoad<FolderEntry[]>("startup_folder_apps");
  const [filter, setFilter] = useState("");
  const { ask, run, busy } = useActions();
  const { reload } = procs;
  useEffect(() => {
    const t = setInterval(reload, 3000);
    return () => clearInterval(t);
  }, [reload]);

  const end = (p: Process) =>
    run(async () => {
      if (!(await ask(`End ${p.name}?`, "Unsaved work in this program will be lost. This cannot be undone.")))
        return;
      await invoke("kill_process", { pid: p.pid, started: p.started });
      await reload();
      return `${p.name} ended`;
    });

  const flip = (a: Startup) =>
    run(async () => {
      const verb = a.enabled ? "Disable" : "Enable";
      if (
        !(await ask(
          `${verb} ${a.name} at startup?`,
          <span className="break-all">{describeTarget(a.approval)}</span>,
        ))
      )
        return;
      await invoke("set_startup", { approval: a.approval, enabled: !a.enabled });
      await startup.reload();
      return `${a.name} ${verb.toLowerCase()}d`;
    });

  const undoStartup = (a: Startup) =>
    run(async () => {
      if (!(await ask(`Undo “${a.name}”?`, "The previous enabled or disabled state is restored."))) return;
      await invoke("rollback", { id: a.undo });
      await Promise.all([startup.reload(), folder.reload()]);
      return `${a.name} restored`;
    });

  const disableFolder = (e: FolderEntry) =>
    run(async () => {
      if (
        !(await ask(
          `Disable ${e.name}?`,
          <>
            The file is copied into KONE&apos;s journal and removed from the Startup folder, so it will not
            run at sign-in. <span className="break-all">{describeTarget({ File: { path: e.path } })}</span>{" "}
            Undo restores it byte-for-byte.
          </>,
        ))
      )
        return;
      await invoke("disable_startup_folder", { path: e.path });
      await folder.reload();
      return `${e.name} disabled`;
    });

  const enableFolder = (e: FolderEntry) =>
    run(async () => {
      if (!(await ask(`Enable ${e.name}?`, "The backed-up file is written back into the Startup folder.")))
        return;
      await invoke("rollback", { id: e.undo });
      await folder.reload();
      return `${e.name} enabled`;
    });

  const shown = procs.data?.filter((p) => p.name.toLowerCase().includes(filter.toLowerCase()));
  const heavy = procs.data?.filter((p) => !p.protected && p.memory > 1024 ** 3);

  return (
    <>
      <Panel title="Startup apps">
        <Status
          error={startup.error}
          loading={startup.loading && !startup.data}
          empty={startup.data?.length === 0 ? "No startup entries" : undefined}
        />
        {startup.data?.map((a) => (
          <div key={describeTarget(a.approval)} className="border-t border-line py-2 flex gap-3 items-center">
            <div className="grow min-w-0">
              <div>
                {a.name}{" "}
                <span className="text-mute text-xs">
                  {a.machine ? "all users" : "you"} · {a.enabled ? "enabled" : "disabled"}
                </span>
              </div>
              <div className="text-mute font-mono text-xs truncate">{a.command}</div>
            </div>
            {a.undo != null ? (
              <Button disabled={busy} onClick={() => undoStartup(a)}>
                Undo
              </Button>
            ) : (
              <Button disabled={busy} onClick={() => flip(a)}>
                {a.enabled ? "Disable" : "Enable"}
              </Button>
            )}
          </div>
        ))}
      </Panel>
      <Panel title="Startup folder" action={<Button onClick={() => folder.reload()}>Refresh</Button>}>
        <p className="text-mute">
          Shortcuts here run at sign-in. Disabling copies the file into KONE&apos;s journal first; Undo puts
          it back exactly.
        </p>
        <Status
          error={folder.error}
          loading={folder.loading && !folder.data}
          empty={folder.data?.length === 0 ? "No startup folder entries" : undefined}
        />
        {folder.data?.map((e) => (
          <div key={e.path} className="border-t border-line py-2 flex gap-3 items-center">
            <div className="grow min-w-0">
              <div>
                {e.name}{" "}
                <span className="text-mute text-xs">
                  {e.machine ? "all users" : "you"} · {e.enabled ? "enabled" : "disabled"}
                  {e.size > 0 && ` · ${e.size} bytes`}
                </span>
              </div>
              <div className="text-mute font-mono text-xs truncate" title={e.path}>
                {e.path}
              </div>
              {!e.toggleable && (
                <div className="text-warn text-xs">Too large to back up; not changeable from KONE.</div>
              )}
            </div>
            {e.enabled ? (
              <Button disabled={busy || !e.toggleable} onClick={() => disableFolder(e)}>
                Disable
              </Button>
            ) : e.undo != null ? (
              <Button disabled={busy} onClick={() => enableFolder(e)}>
                Enable
              </Button>
            ) : null}
          </div>
        ))}
      </Panel>
      <Panel
        title="Processes"
        action={
          <input
            aria-label="Filter processes"
            placeholder="Filter"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        }
      >
        {!!heavy?.length && (
          <p className="text-warn">Using over 1 GB: {[...new Set(heavy.map((p) => p.name))].join(", ")}</p>
        )}
        <Status
          error={procs.error}
          loading={!procs.data && procs.loading}
          empty={shown?.length === 0 ? "No match" : undefined}
        />
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>PID</th>
              <th>CPU</th>
              <th>Memory</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {shown?.slice(0, 80).map((p) => (
              <tr key={p.pid}>
                <td title={p.path}>{p.name}</td>
                <td>{p.pid}</td>
                <td>{p.cpu.toFixed(1)}%</td>
                <td>{gb(p.memory)}</td>
                <td className="text-right">
                  {p.protected ? (
                    <span className="text-mute text-xs">protected</span>
                  ) : (
                    <Button disabled={busy} onClick={() => end(p)}>
                      End
                    </Button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
    </>
  );
}
