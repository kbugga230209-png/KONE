import type { Change, Target, Value } from "./types";

export function describeTarget(t: Target): string {
  if (t === "PowerPlan") return "Active power plan";
  if ("Reg" in t) return `${t.Reg.hive.toUpperCase()}\\${t.Reg.path}\\${t.Reg.name}`;
  if ("PowerSetting" in t) return `Power setting ${t.PowerSetting.setting}`;
  if ("File" in t) return t.File.path;
  return `DNS servers of adapter ${t.Dns.guid}`;
}

export function describeValue(v: Value): string {
  if (v === "Absent") return "not set";
  if ("Dword" in v) return String(v.Dword);
  if ("Str" in v) return v.Str || "automatic";
  // A backed-up file is shown by size, not as kilobytes of hex.
  if (v.Bytes.length > 32) return `${v.Bytes.length} bytes`;
  return v.Bytes.map((b) => b.toString(16).padStart(2, "0")).join(" ");
}

/** The exact writes, shown before the user confirms. */
export function Changes({ changes }: { changes: Change[] }) {
  return (
    <ul className="font-mono text-xs break-all">
      {changes.map((c, i) => (
        <li key={i} className="mb-1">
          {describeTarget(c.target)}: {describeValue(c.before)} →{" "}
          <span className="text-text">{describeValue(c.after)}</span>
        </li>
      ))}
    </ul>
  );
}
