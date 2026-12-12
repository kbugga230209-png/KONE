import { useEffect, useState } from "react";
import { describeTarget } from "../describe";
import type { Process, Target } from "../types";
import { Button, gb, invoke, Panel, Status, useActions, useLoad } from "../ui";

type Startup = { name: string; command: string; enabled: boolean; machine: boolean; approval: Target };

export default function Processes() {
  const procs = useLoad<Process[]>("processes");
  const startup = useLoad<Startup[]>("startup_apps");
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
            <Button disabled={busy} onClick={() => flip(a)}>
              {a.enabled ? "Disable" : "Enable"}
            </Button>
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
