import { useEffect, useState } from "react";
import type { Overview as Info } from "../types";
import { Button, gb, invoke, num, Panel, Status, useActions, useLoad } from "../ui";

type Point = { cpu: number; ram: number; gpu: number | null };

function Meter({
  label,
  value,
  history,
}: {
  label: string;
  value: number | null;
  history: (number | null)[];
}) {
  const points = history.map((v, i) => (v == null ? "" : `${i * (100 / 59)},${40 - v * 0.4}`)).join(" ");
  return (
    <div className="bg-panel border border-line rounded-lg p-4">
      <div className="text-mute">{label}</div>
      <div className="font-display text-4xl">{num(value, "%")}</div>
      <svg viewBox="0 0 100 40" preserveAspectRatio="none" className="w-full h-12" aria-hidden>
        <polyline
          points={points}
          fill="none"
          stroke="var(--color-lime)"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    </div>
  );
}

function useUsage() {
  const [history, set] = useState<Point[]>([]);
  const [error, setError] = useState<string>();
  useEffect(() => {
    let live = true;
    let gpu: number | null = null;
    // The GPU query takes about a second, so it runs on its own slower loop.
    const loop = async (ms: number, step: () => Promise<void>) => {
      while (live) {
        await step().catch((e) => setError(String(e)));
        await new Promise((r) => setTimeout(r, ms));
      }
    };
    void loop(3000, async () => void (gpu = await invoke<number | null>("gpu_usage")));
    void loop(1000, async () => {
      const u = await invoke<{ cpu: number; ramUsed: number; ramTotal: number }>("usage");
      if (live) set((h) => [...h.slice(-59), { cpu: u.cpu, ram: (100 * u.ramUsed) / u.ramTotal, gpu }]);
    });
    return () => {
      live = false;
    };
  }, []);
  return { history, error };
}

export default function Overview({ go }: { go: (page: string) => void }) {
  const info = useLoad<Info>("overview");
  const gpus = useLoad<{ name: string; driver: string; memory: number }[]>("gpus");
  const adapters = useLoad<{ name: string; description: string }[]>("adapters");
  const { history, error } = useUsage();
  const { run } = useActions();
  const last = history.at(-1);
  const i = info.data;
  return (
    <>
      {!!i?.interrupted.length && (
        <Panel title="An earlier change did not finish">
          <p className="text-mute mb-2">KONE has the backup. Restore the previous values now?</p>
          <Button
            primary
            onClick={() =>
              run(async () => {
                for (const id of [...i.interrupted].sort((a, b) => b - a)) await invoke("rollback", { id });
                await info.reload();
                return "Previous values restored";
              })
            }
          >
            Restore
          </Button>
        </Panel>
      )}
      <div className="grid grid-cols-3 gap-4 mb-4">
        <Meter label="CPU" value={last?.cpu ?? null} history={history.map((p) => p.cpu)} />
        <Meter label="Memory" value={last?.ram ?? null} history={history.map((p) => p.ram)} />
        <Meter label="GPU" value={last?.gpu ?? null} history={history.map((p) => p.gpu)} />
      </div>
      <Status error={error} />
      {i && (
        <Panel
          title="Suggested for this PC"
          action={
            <Button primary onClick={() => go("Optimizations")}>
              Review
            </Button>
          }
        >
          <p className="text-mute">
            Preset “{i.recommended.preset.replace("_", "-")}”. {i.recommended.reason}.
          </p>
        </Panel>
      )}
      <Panel title="Hardware">
        <Status error={info.error} loading={info.loading && !i} />
        {i && (
          <table>
            <tbody>
              <tr>
                <td>Processor</td>
                <td>
                  {i.cpu} ({i.cores} cores, {i.threads} threads)
                </td>
              </tr>
              <tr>
                <td>Memory</td>
                <td>{gb(i.ram)}</td>
              </tr>
              <tr>
                <td>Graphics</td>
                <td>
                  <Status error={gpus.error} loading={gpus.loading} />
                  {gpus.data?.map((g) => (
                    <div key={g.name}>
                      {g.name} {g.memory > 0 && `· ${gb(g.memory)}`} · driver {g.driver}
                    </div>
                  ))}
                </td>
              </tr>
              <tr>
                <td>Storage</td>
                <td>
                  {i.disks.map((d) => (
                    <div key={d.mount}>
                      {d.mount} {d.kind} · {gb(d.free)} free of {gb(d.total)}
                    </div>
                  ))}
                </td>
              </tr>
              <tr>
                <td>Network</td>
                <td>
                  <Status error={adapters.error} loading={adapters.loading} />
                  {adapters.data?.map((a) => (
                    <div key={a.name}>
                      {a.name}: {a.description}
                    </div>
                  ))}
                </td>
              </tr>
              <tr>
                <td>System</td>
                <td>
                  {i.os} · build {i.build} · {i.arch}
                </td>
              </tr>
              <tr>
                <td>Power plan</td>
                <td className="font-mono text-xs">{i.powerPlan ?? "n/a"}</td>
              </tr>
            </tbody>
          </table>
        )}
      </Panel>
    </>
  );
}
