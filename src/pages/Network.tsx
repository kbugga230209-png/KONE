import { useState } from "react";
import type { Adapter, Stats } from "../types";
import { Button, invoke, num, Panel, Status, useActions, useLoad } from "../ui";

type Dns = { name: string; ip: string; stats?: Stats; error?: string };

const line = (s: Stats) =>
  `avg ${num(s.avg_ms, " ms", 1)} · min ${num(s.min_ms, " ms")} · max ${num(s.max_ms, " ms")} · jitter ${num(s.jitter_ms, " ms", 1)} · loss ${num(s.loss_pct, "%")}`;

/// DNS results are lookup times, not packet movement: no jitter, and a
/// "failed" count instead of packet loss.
const dnsLine = (s: Stats) =>
  `avg ${num(s.avg_ms, " ms", 1)} · min ${num(s.min_ms, " ms")} · max ${num(s.max_ms, " ms")} · failed ${s.sent - s.received}`;

export default function Network() {
  const adapters = useLoad<Adapter[]>("adapters");
  const [host, setHost] = useState("1.1.1.1");
  const [ping, setPing] = useState<string>();
  const [dns, setDns] = useState<Dns[]>();
  const [diag, setDiag] = useState<string[]>();
  const [servers, setServers] = useState("1.1.1.1, 1.0.0.1");
  const { ask, run, busy } = useActions();

  const setAdapter = (a: Adapter, value: string) =>
    run(async () => {
      const ok = await ask(
        `Change DNS of ${a.name}?`,
        `${a.dns.join(", ") || "automatic"} → ${value || "automatic"}. The current setting is backed up and can be restored.`,
      );
      if (!ok) return;
      await invoke("set_dns", { guid: a.guid, servers: value });
      await adapters.reload();
      return "DNS changed and verified";
    });

  const diagnose = () =>
    run(async () => {
      const gateway = adapters.data?.find((a) => a.status === "Up" && a.gateway)?.gateway;
      const out: string[] = [];
      // Router and Internet are ICMP; name lookup is DNS on purpose, so a
      // failure names the layer that actually failed. Each step stands alone.
      const steps: [string, string | undefined, "icmp" | "dns"][] = [
        ["Router", gateway, "icmp"],
        ["Internet", "1.1.1.1", "icmp"],
        ["Name lookup", "example.com", "dns"],
      ];
      for (const [label, target, layer] of steps) {
        if (!target) {
          out.push(`${label}: no gateway found`);
          continue;
        }
        try {
          const s =
            layer === "dns"
              ? await invoke<Stats>("lookup", { domain: target })
              : await invoke<Stats>("ping", { host: target, count: 4 });
          const shown = layer === "dns" ? dnsLine(s) : line(s);
          out.push(`${label} (${target}): ${s.received ? shown : "no reply"}`);
        } catch (e) {
          out.push(`${label} (${target}): ${String(e)}`);
        }
      }
      setDiag(out);
    });

  return (
    <>
      <Panel title="Adapters" action={<Button onClick={() => adapters.reload()}>Refresh</Button>}>
        <Status
          error={adapters.error}
          loading={adapters.loading && !adapters.data}
          empty={adapters.data?.length === 0 ? "No physical adapters found" : undefined}
        />
        <label className="text-mute">
          DNS to set (IPv4): <input value={servers} onChange={(e) => setServers(e.target.value)} />
        </label>
        {adapters.data?.map((a) => (
          <div key={a.guid} className="border-t border-line py-2 mt-2 flex gap-3 items-center">
            <div className="grow">
              <div>
                {a.name}{" "}
                <span className="text-mute">
                  {a.status} · {a.speed}
                </span>
              </div>
              <div className="text-mute">
                {a.description} · DNS {a.dns.join(", ") || "automatic"}
              </div>
            </div>
            <Button disabled={busy || !servers.trim()} onClick={() => setAdapter(a, servers)}>
              Set DNS
            </Button>
            <Button disabled={busy} onClick={() => setAdapter(a, "")}>
              Automatic
            </Button>
          </div>
        ))}
        <p className="text-mute mt-2">A faster DNS shortens name lookups. It does not lower in-game ping.</p>
      </Panel>
      <Panel
        title="DNS response time"
        action={
          <Button
            disabled={busy}
            onClick={() =>
              run(async () =>
                setDns(
                  await invoke<Dns[]>("dns_bench", {
                    current: adapters.data?.find((a) => a.status === "Up")?.dns ?? [],
                  }),
                ),
              )
            }
          >
            Test
          </Button>
        }
      >
        <Status empty={dns ? undefined : "Not tested yet"} />
        {dns?.map((d) => (
          <div key={d.name} className="border-t border-line py-1">
            {d.name} <span className="text-mute">{d.ip}</span>: {d.stats ? dnsLine(d.stats) : d.error}
          </div>
        ))}
      </Panel>
      <Panel title="Ping and packet loss">
        <div className="flex gap-2">
          <input aria-label="Host" value={host} onChange={(e) => setHost(e.target.value)} />
          <Button
            disabled={busy}
            onClick={() => run(async () => setPing(line(await invoke<Stats>("ping", { host, count: 20 }))))}
          >
            Ping 20 times
          </Button>
        </div>
        <Status empty={ping ?? "Not tested yet"} />
      </Panel>
      <Panel
        title="Connection diagnostics"
        action={
          <Button disabled={busy} onClick={diagnose}>
            Run
          </Button>
        }
      >
        <Status empty={diag ? undefined : "Checks your router, the internet and name lookup in turn"} />
        {diag?.map((d) => (
          <div key={d}>{d}</div>
        ))}
      </Panel>
    </>
  );
}
