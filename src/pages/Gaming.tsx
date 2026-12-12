import { useState } from "react";
import type { Game, Outcome, Profile, Tweak } from "../types";
import { Button, invoke, Panel, Status, useActions, useLoad } from "../ui";
import { summarize } from "./Optimizations";

export default function Gaming() {
  const games = useLoad<Game[]>("list_games");
  const tweaks = useLoad<Tweak[]>("list_tweaks");
  const saved = useLoad<string | null>("get_setting", { key: "profiles" });
  const [edits, setEdits] = useState<Record<string, Profile>>({});
  const [name, setName] = useState("");
  const [exe, setExe] = useState("");
  const { ask, run, busy } = useActions();
  const profiles: Record<string, Profile> = { ...JSON.parse(saved.data ?? "{}"), ...edits };
  const options = (tweaks.data ?? []).filter((t) => t.state !== "unsupported");

  const profileFor = (g: Game): Profile =>
    profiles[g.name] ?? { exe: g.exe ?? "", high_gpu: !!g.exe, tweaks: ["game_mode"] };

  const save = (g: Game, profile: Profile) => {
    setEdits((e) => ({ ...e, [g.name]: profile }));
    void run(() =>
      invoke("set_setting", { key: "profiles", value: JSON.stringify({ ...profiles, [g.name]: profile }) }),
    );
  };

  const apply = (g: Game) =>
    run(async () => {
      const p = { ...profileFor(g), exe: g.exe ?? "", high_gpu: !!g.exe && profileFor(g).high_gpu };
      const names = p.tweaks.map((id) => options.find((t) => t.id === id)?.title ?? id);
      const lines = [
        ...(p.high_gpu ? [`Set Windows graphics preference “High performance” for ${p.exe}`] : []),
        ...names,
      ];
      if (!lines.length) return "This profile has nothing to apply";
      if (
        !(await ask(
          `Apply profile for ${g.name}`,
          lines.map((l) => <div key={l}>{l}</div>),
        ))
      )
        return;
      const results = await invoke<Outcome[]>("apply_profile", { name: g.name, profile: p });
      await tweaks.reload();
      return summarize(results);
    });

  return (
    <>
      <Panel title="Installed games" action={<Button onClick={() => games.reload()}>Rescan</Button>}>
        <p className="text-mute">
          KONE reads launcher files only. It never edits game files or touches anti-cheat.
        </p>
        <Status
          error={games.error}
          loading={games.loading && !games.data}
          empty={games.data?.length === 0 ? "No games found. Add one below." : undefined}
        />
        {games.data?.map((g) => {
          const p = profileFor(g);
          return (
            <details key={`${g.source}-${g.name}`} className="border-t border-line py-2">
              <summary className="cursor-pointer">
                {g.name} <span className="text-mute text-xs">{g.source}</span>
              </summary>
              <div className="pl-4 pt-2 flex flex-col gap-2">
                <div className="text-mute font-mono text-xs break-all">{g.exe ?? g.dir}</div>
                {g.tip && <div className="text-mute">{g.tip}</div>}
                <label>
                  <input
                    type="checkbox"
                    disabled={!g.exe}
                    checked={!!g.exe && p.high_gpu}
                    onChange={(e) => save(g, { ...p, high_gpu: e.target.checked })}
                  />{" "}
                  Prefer high-performance GPU {!g.exe && "(executable not found)"}
                </label>
                <div className="flex flex-wrap gap-x-4">
                  {options.map((t) => (
                    <label key={t.id}>
                      <input
                        type="checkbox"
                        checked={p.tweaks.includes(t.id)}
                        onChange={(e) =>
                          save(g, {
                            ...p,
                            tweaks: e.target.checked
                              ? [...p.tweaks, t.id]
                              : p.tweaks.filter((x) => x !== t.id),
                          })
                        }
                      />{" "}
                      {t.title}
                    </label>
                  ))}
                </div>
                <div className="flex gap-2">
                  <Button primary disabled={busy} onClick={() => apply(g)}>
                    Apply profile
                  </Button>
                  {g.launch && (
                    <Button
                      disabled={busy}
                      onClick={() => run(() => invoke("launch_game", { url: g.launch }))}
                    >
                      Launch
                    </Button>
                  )}
                </div>
              </div>
            </details>
          );
        })}
      </Panel>
      <Panel title="Add a game">
        <div className="flex gap-2">
          <input
            aria-label="Game name"
            placeholder="Name"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <input
            aria-label="Path to exe"
            className="grow"
            placeholder="C:\Games\game.exe"
            value={exe}
            onChange={(e) => setExe(e.target.value)}
          />
          <Button
            disabled={busy || !name || !exe}
            onClick={() =>
              run(async () => {
                await invoke("add_game", { name, exe });
                setName("");
                setExe("");
                await games.reload();
              })
            }
          >
            Add
          </Button>
        </div>
      </Panel>
    </>
  );
}
