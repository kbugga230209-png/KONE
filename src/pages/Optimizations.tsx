import { useState } from "react";
import { Changes } from "../describe";
import type { Outcome, Preset, Tweak } from "../types";
import { Button, invoke, Panel, Status, useActions, useLoad } from "../ui";

export const summarize = (results: Outcome[]) =>
  results.map((r) => `${r.ok ? "✓" : "✗"} ${r.title}: ${r.message}`).join("\n") || "Nothing to change";

/** Also used by the Input screen with `category` set. */
export default function Optimizations({ category }: { category?: string }) {
  const tweaks = useLoad<Tweak[]>("list_tweaks");
  const presets = useLoad<Preset[]>("presets");
  const saved = useLoad<string | null>("get_setting", { key: "custom_preset" });
  const [picked, setPicked] = useState<string[]>();
  const { ask, run, busy } = useActions();
  const list = tweaks.data?.filter((t) => !category || t.category === category) ?? [];
  const custom: string[] = picked ?? JSON.parse(saved.data ?? "[]");

  const apply = (title: string, ids: string[]) =>
    run(async () => {
      const todo = (tweaks.data ?? []).filter((t) => ids.includes(t.id) && t.state === "off");
      if (!todo.length) return "Nothing to change: already set or not supported on this PC";
      const ok = await ask(
        title,
        todo.map((t) => (
          <div key={t.id} className="mb-3">
            <div className="text-text">
              {t.title}
              {t.reboot && " · restart needed"}
              {t.admin && " · administrator"}
            </div>
            <div>{t.description}</div>
            <Changes changes={t.changes} />
          </div>
        )),
      );
      if (!ok) return;
      const results = await invoke<Outcome[]>("apply_tweaks", { ids: todo.map((t) => t.id) });
      await tweaks.reload();
      return summarize(results);
    });

  const undo = (t: Tweak) =>
    run(async () => {
      if (!(await ask(`Undo “${t.title}”?`, "The values from before KONE changed them will be restored.")))
        return;
      await invoke("rollback", { id: t.undo });
      await tweaks.reload();
      return "Previous values restored";
    });

  const toggle = (id: string) => {
    const next = custom.includes(id) ? custom.filter((x) => x !== id) : [...custom, id];
    setPicked(next);
    void run(() => invoke("set_setting", { key: "custom_preset", value: JSON.stringify(next) }));
  };

  return (
    <>
      {!category && (
        <Panel title="Presets">
          <Status error={presets.error} loading={presets.loading} />
          <div className="grid grid-cols-3 gap-3">
            {[
              ...(presets.data ?? []),
              {
                id: "custom",
                title: "Custom",
                description: `Your ticked items (${custom.length}).`,
                tweaks: custom,
              },
            ].map((p) => (
              <div key={p.id} className="border border-line rounded p-3 flex flex-col gap-2">
                <div className="font-display">{p.title}</div>
                <div className="text-mute grow">{p.description}</div>
                <Button
                  disabled={busy || !p.tweaks.length}
                  onClick={() => apply(`Apply ${p.title} preset`, p.tweaks)}
                >
                  Apply
                </Button>
              </div>
            ))}
          </div>
        </Panel>
      )}
      <Panel title={category ? `${category} settings` : "All optimizations"}>
        <Status error={tweaks.error} loading={tweaks.loading && !tweaks.data} />
        {list.map((t) => (
          <div key={t.id} className="flex items-start gap-3 border-t border-line py-3">
            {!category && (
              <input
                type="checkbox"
                aria-label={`Include ${t.title} in Custom`}
                checked={custom.includes(t.id)}
                onChange={() => toggle(t.id)}
              />
            )}
            <div className="grow">
              <div>
                {t.title}{" "}
                <span className="text-mute text-xs">
                  {t.category}
                  {t.admin && " · admin"}
                  {t.reboot && " · restart"}
                </span>
              </div>
              <div className="text-mute">{t.description}</div>
              {t.reason && <div className="text-warn">{t.reason}</div>}
            </div>
            <span className={`text-xs w-20 text-right ${t.state === "on" ? "text-lime" : "text-mute"}`}>
              {t.state === "on" ? "Active" : t.state === "off" ? "Not set" : "Unavailable"}
            </span>
            <div className="w-20 text-right">
              {t.undo != null ? (
                <Button disabled={busy} onClick={() => undo(t)}>
                  Undo
                </Button>
              ) : (
                <Button
                  disabled={busy || t.state !== "off"}
                  onClick={() => apply("Apply this change?", [t.id])}
                >
                  Apply
                </Button>
              )}
            </div>
          </div>
        ))}
      </Panel>
    </>
  );
}
