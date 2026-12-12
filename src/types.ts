export type Overview = {
  cpu?: string;
  cores: number;
  threads: number;
  ram: number;
  os?: string;
  build: number;
  arch: string;
  disks: { mount: string; kind: string; total: number; free: number }[];
  battery: boolean;
  admin: boolean;
  powerPlan?: string;
  version: string;
  interrupted: number[];
  recommended: { preset: string; reason: string };
};
export type Value = "Absent" | { Dword: number } | { Str: string } | { Bytes: number[] };
export type Target =
  | { Reg: { hive: string; path: string; name: string } }
  | "PowerPlan"
  | { PowerSetting: { scheme: string; sub: string; setting: string } }
  | { Dns: { guid: string } }
  | { File: { path: string } };
export type Change = { target: Target; before: Value; after: Value };
export type Tweak = {
  id: string;
  title: string;
  description: string;
  category: string;
  admin: boolean;
  reboot: boolean;
  state: "on" | "off" | "unsupported";
  reason?: string;
  undo?: number;
  changes: Change[];
};
export type Preset = { id: string; title: string; description: string; tweaks: string[] };
export type Outcome = { title: string; ok: boolean; message: string };
export type Operation = { id: number; at: number; title: string; status: string; changes: Change[] };
export type Adapter = {
  name: string;
  description: string;
  status: string;
  speed: string;
  guid: string;
  gateway?: string;
  dns: string[];
};
export type Stats = {
  sent: number;
  received: number;
  loss_pct: number;
  min_ms?: number;
  avg_ms?: number;
  max_ms?: number;
  jitter_ms?: number;
};
export type Game = { name: string; source: string; dir: string; exe?: string; launch?: string; tip?: string };
export type Profile = { exe: string; high_gpu: boolean; tweaks: string[] };
export type Process = {
  pid: number;
  name: string;
  path?: string;
  cpu: number;
  memory: number;
  started: number;
  protected: boolean;
};
export type Sample = Record<string, number | null>;
export type Bench = { id: number; at: number; label: string; data: Sample };
