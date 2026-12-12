import { useState } from "react";
import type { Bench } from "../types";
import { Button, invoke, num, Panel, Status, useActions, useLoad, when } from "../ui";

export const METRICS: [key: string, label: string, unit: string][] = [
  ["avg_fps", "Average FPS", ""],
  ["low_1pct_fps", "1% low FPS", ""],
  ["low_01pct_fps", "0.1% low FPS", ""],
  ["frame_ms", "Frame time", " ms"],
  ["cpu_pct", "CPU", "%"],
  ["ram_pct", "Memory", "%"],
  ["gpu_pct", "GPU (one reading)", "%"],
  ["ping_ms", "Ping to 1.1.1.1", " ms"],
  ["loss_pct", "Packet loss", "%"],
];

export default function Lab() {
  const list = useLoad<Bench[]>("bench_list");
  const [label, setLabel] = useState("Before");
  const [ids, setIds] = useState<number[]>([]);
  const { run, busy, ask } = useActions();
  const compare = ids
    .map((id) => list.data?.find((b) => b.id === id))
    .filter((b): b is Bench => !!b)
    .sort((a, b) => a.id - b.id);

  const record = () =>
    run(async () => {
      await invoke("bench_run", { label, seconds: 30 });
      await list.reload();
      return "Recorded";
    });

  const importCsv = (file?: File) =>
    file &&
    run(async () => {
      await invoke("bench_import", { label, csv: await file.text() });
      await list.reload();
      return "Capture imported";
    });

  return (
    <>
      <Panel title="Record a measurement">
        <p className="text-mute mb-2">
          Run the same scene before and after a change. Every number here is measured; nothing is estimated.
        </p>
        <div className="flex gap-2 flex-wrap items-center">
          <input aria-label="Label" value={label} onChange={(e) => setLabel(e.target.value)} />
          <Button primary disabled={busy || !label} onClick={record}>
            Measure system for 30 s
          </Button>
          <label className="text-mute">
            Or import a PresentMon CSV for FPS:{" "}
            <input
              type="file"
              accept=".csv"
              disabled={busy || !label}
              onChange={(e) => {
                void importCsv(e.target.files?.[0]);
                e.target.value = "";
              }}
            />
          </label>
        </div>
      </Panel>
      {compare.length === 2 && (
        <Panel title={`${compare[0].label} → ${compare[1].label}`}>
          <table>
            <tbody>
              {METRICS.filter(([k]) => compare.some((b) => b.data[k] != null)).map(([k, name, unit]) => {
                const [a, b] = compare.map((x) => x.data[k]);
                return (
                  <tr key={k}>
                    <td>{name}</td>
                    <td>{num(a, unit, 1)}</td>
                    <td>{num(b, unit, 1)}</td>
                    <td>
                      {a != null && b != null
                        ? `${b - a >= 0 ? "+" : ""}${(b - a).toFixed(1)}${unit}`
                        : "n/a"}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <p className="text-mute">One run each. Small differences are usually noise.</p>
        </Panel>
      )}
      <Panel title="History (tick two to compare)">
        <Status
          error={list.error}
          loading={list.loading && !list.data}
          empty={list.data?.length === 0 ? "No measurements yet" : undefined}
        />
        {list.data?.map((b) => (
          <div key={b.id} className="border-t border-line py-2 flex gap-3 items-start">
            <input
              type="checkbox"
              aria-label={`Compare ${b.label}`}
              checked={ids.includes(b.id)}
              onChange={() =>
                setIds((s) => (s.includes(b.id) ? s.filter((x) => x !== b.id) : [...s, b.id].slice(-2)))
              }
            />
            <div className="grow">
              <div>
                {b.label} <span className="text-mute text-xs">{when(b.at)}</span>
              </div>
              <div className="text-mute">
                {METRICS.filter(([k]) => b.data[k] != null)
                  .map(([k, n, u]) => `${n} ${num(b.data[k], u, 1)}`)
                  .join(" · ")}
              </div>
            </div>
            <Button
              disabled={busy}
              onClick={() =>
                run(async () => {
                  if (!(await ask(`Delete “${b.label}”?`, "The record is removed permanently."))) return;
                  await invoke("bench_delete", { id: b.id });
                  await list.reload();
                })
              }
            >
              Delete
            </Button>
          </div>
        ))}
      </Panel>
    </>
  );
}
