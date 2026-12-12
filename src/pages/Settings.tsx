import type { Overview } from "../types";
import { Button, gb, invoke, Panel, Status, useActions, useLoad } from "../ui";

type Temp = { files: number; bytes: number; skipped: number };

export default function Settings() {
  const info = useLoad<Overview>("overview");
  const { ask, run, busy } = useActions();

  const clean = () =>
    run(async () => {
      const found = await invoke<Temp>("temp_files", { delete: false });
      if (!found.files) return "No temporary files older than 24 hours";
      if (
        !(await ask(
          "Delete temporary files?",
          `${found.files} files (${gb(found.bytes)}) older than 24 hours in your temp folder. This cannot be undone.`,
        ))
      )
        return;
      const done = await invoke<Temp>("temp_files", { delete: true });
      return `Deleted ${done.files} files (${gb(done.bytes)}). ${done.skipped} in use.`;
    });

  return (
    <>
      <Panel title="Permissions">
        <Status error={info.error} loading={info.loading} />
        {info.data &&
          (info.data.admin ? (
            <p>Running as administrator.</p>
          ) : (
            <>
              <p className="text-mute mb-2">
                Running without administrator rights. Only items marked “admin”, DNS changes and restore
                points need them.
              </p>
              <Button
                disabled={busy}
                onClick={() =>
                  run(async () => {
                    if (
                      await ask(
                        "Restart as administrator?",
                        "Use the same Windows account at the prompt, or per-user settings will go to the other account.",
                      )
                    )
                      await invoke("relaunch_admin");
                  })
                }
              >
                Restart as administrator
              </Button>
            </>
          ))}
      </Panel>
      <Panel title="Temporary files">
        <Button disabled={busy} onClick={clean}>
          Scan and clean
        </Button>
      </Panel>
      <Panel title="About">
        <p>KONE {info.data?.version}. Free and open source (MIT). No ads, no account, no telemetry.</p>
        <p className="text-mute">Network traffic happens only when you run a ping, DNS or benchmark test.</p>
      </Panel>
    </>
  );
}
