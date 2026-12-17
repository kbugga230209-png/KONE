# ARENA handoff — KONE

Written 2026-12-12 by the Arena continuation agent, after reading every source file in the
repository and running every test that this environment allows. Nothing here is assumed: each
claim says how it was verified. Updated as milestones completed the same day (§5, §6, §10).
The persistent per-milestone record lives in [DEVELOPMENT_STATUS.md](DEVELOPMENT_STATUS.md).

## 1. Repository architecture

```
core/         kone-core crate: all logic, testable without a window.
  src/engine.rs    Target/Value model, SQLite Journal: apply → backup → write → verify → undo
  src/tweaks.rs    11 optimization presets catalog + 5 presets + PC recommendation
  src/games.rs     Steam/Epic/Roblox/Minecraft/VALORANT discovery from launcher files
  src/net.rs       ping/jitter/loss, DNS timing, adapter listing, DNS input validation
  src/system.rs    hardware query, startup (Run key) apps, temp cleaning, restore points,
                   PresentMon CSV parser, protected-process rules
  src/win.rs       real Windows System impl: registry (WOW64-aware), powercfg, DNS writes
  tests/windows.rs ignored round-trip test: applies and restores every change on a real PC
src-tauri/    thin command layer (~33 Tauri commands): validation, admin checks, JSON glue
src/          React 19 + Tailwind 4 screens (9 pages), shared dialog/busy/toast system
.github/      CI (frontend, windows, audit jobs) and release (tag → draft NSIS installer)
docs/         ARCHITECTURE, ROADMAP, HONE_RESEARCH, DEVELOPMENT_STATUS (this file's sibling)
```

Frontend never talks to Windows directly: every screen calls a Tauri command, commands live in
`src-tauri/src/main.rs`, logic lives in `kone-core`. Data is one SQLite file
(`%APPDATA%\io.github.kone.app\kone.db`) holding the change journal, log, kv settings and
benchmarks. Full detail: [ARCHITECTURE.md](ARCHITECTURE.md).

## 2. Existing application functionality (as implemented in source)

| Screen | What it does | Backend |
|---|---|---|
| Overview | live CPU/RAM/GPU meters, hardware table, suggested preset, interrupted-change recovery | `overview`, `usage`, `gpu_usage`, `gpus`, `adapters`, `rollback` |
| Optimizations | 11 tweaks with exact writes shown before confirm; 5 presets + custom; per-tweak undo | `list_tweaks`, `apply_tweaks`, `presets`, `get/set_setting`, `rollback` |
| Gaming | game discovery, per-game profile (GPU preference + tweaks), launch, add custom game | `list_games`, `add_game`, `apply_profile`, `launch_game` |
| Network | adapters, DNS change with backup, DNS benchmark, ping/jitter/loss, 3-hop diagnostics | `adapters`, `set_dns`, `dns_bench`, `ping` |
| Input | mouse report-rate estimate, Input-category tweaks | `list_tweaks` (category filter in UI) |
| Processes | live process list with protected-process rules, end process, Run-key startup toggles | `processes`, `kill_process`, `startup_apps`, `set_startup` |
| Performance Lab | 30 s measured sample (CPU/RAM/GPU/ping), PresentMon CSV import, 2-run comparison | `bench_run`, `bench_import`, `bench_list`, `bench_delete` |
| Restore Center | per-change undo, undo all, operation log, Windows restore point | `history`, `logs`, `rollback`, `rollback_all`, `restore_point` |
| Settings | admin check + restart elevated, temp scan/clean, about | `overview`, `temp_files`, `relaunch_admin` |

No screen shows a number that was not read from the machine or measured; there is no
simulated FPS/optimization data anywhere in the codebase (verified by reading all sources).

## 3. Completed modules (with verification)

- **Reversible change engine** — `core/src/engine.rs`, 5 unit tests (apply/rollback round trip,
  partial-failure restore, ordering guard, interrupted-op recovery, no-op apply). Verified by
  reading; executed in CI's `cargo test` job (see §6 for CI state).
- **Optimization catalog** — 11 tweaks, 5 presets, build-number gating, admin/reboot flags;
  3 unit tests (presets reference real tweaks, every tweak round-trips on a fake system,
  recommendation logic).
- **Game discovery** — Steam VDF + Epic JSON + Roblox/Minecraft/VALORANT, 1 unit test with a
  fake directory tree.
- **Network tools** — ping parsing (localized Windows output), jitter/loss stats, raw UDP DNS
  timing with a local-server test, DNS list input-injection test.
- **System tools** — protected-process rules, temp cleaner (age + symlink safety, unit test),
  PresentMon parser (unit test), startup Run-key enumeration.
- **Tauri command layer** — all 33 commands implemented and registered (counted in `main.rs`);
  no command is a stub.
- **Frontend** — all 9 screens render real command replies; confirm-before-apply enforced by
  test; shared Actions (dialog/busy/toast) system.
- **Frontend test suite** — 2 tests in `tests/app.test.tsx` against fixture replies.
- **Startup-folder changes through the journal** — `Target::File` (backup → remove → verify →
  undo), listing with a 64 KB backup cap, disable/enable commands with listing-based path
  validation, Processes panel, per-entry Undo for Run-key toggles; verified by a unit test, the
  UI test and the Windows round-trip test on CI.
- **Docs** — ARCHITECTURE, ROADMAP, HONE_RESEARCH, CONTRIBUTING, SECURITY, README.
- **CI/release workflows** — present and structurally complete (see §6 for pass/fail).

## 4. Incomplete modules

- **Scheduled-task startup entries** — Run keys and Startup-folder files are covered now;
  scheduled tasks are not (ROADMAP).
- **IPv6 DNS** — `Target::Dns` reads/writes the IPv4 `NameServer` value only (ROADMAP).
- **Adapter-level settings** (power saving, interrupt moderation) — not started (ROADMAP).
- **Game detection beyond Steam/Epic/Roblox/Minecraft/VALORANT** — GOG, EA, Ubisoft, Rockstar
  not started (ROADMAP).
- **PresentMon bundling / one-click capture** — CSV import exists; capture does not (ROADMAP).
- **Code-signed installer** — not started; SmartScreen warns by design (README).
- ~~docs/DEVELOPMENT_STATUS.md~~ — created by this handoff; README link works again.
- ~~Per-entry undo in the Processes page~~ — done: Run-key toggles and Startup-folder entries
  both show Undo/Enable from their journal op.
- ~~Startup folder entries~~ — done (see §10): `Target::File` through the journal, listing and
  disable/enable commands, Processes panel, Windows round-trip on CI.

## 5. Broken functionality (as found, and current state)

At handoff, CI on `main` (run 48954833847, commit `a78cf9b`) was red in two jobs — clippy
`-D warnings` in the windows job, `cargo audit` in the audit job — and the job logs were
unreadable from outside the runner (log downloads go through blocked hosts). Both root causes
are now identified and fixed on this branch:

1. `clippy::useless_conversion` in `core/src/win.rs` (`b.clone().into()` → `b.clone()`), plus
   later `unnecessary_sort_by` and a missing `Debug` derive found as the pipeline advanced;
2. `libsqlite3-sys 0.30.1` (RUSTSEC-2026-0459) — fixed by rusqlite 0.43 → libsqlite3-sys
   0.40.0 with the CI-resolved `Cargo.lock`;
3. two latent test/runtime bugs the first real test run exposed: `net::adapters()` crashed on
   adapters without IPv4 interface configuration (this would also have errored the Overview
   and Network screens), and the DNS round-trip picked a virtual adapter that cannot take DNS
   writes.

All three CI jobs are green on this branch (run 48962029670, all steps in §6).

- **Ten open Dependabot PRs** (actions v4→v7, eslint 10, TypeScript 7, sysinfo 0.40, rusqlite
  0.43, winreg 0.56, windows-sys 0.61 …) were red only because of the shared root causes above.
  They are still major-version bumps and should be merged one at a time with full CI and manual
  verification — the rusqlite one has effectively been applied by hand as part of the audit fix.
- No broken *product* functionality was identified beyond the adapter-listing bug above;
  nothing has yet been exercised on a physical Windows 10/11 PC by this project (only by
  GitHub's Windows runner).

## 6. Build and test results (2026-12-12)

Run in this environment (Linux sandbox, Node 22.22.3, npm 10.9.8):

| Command | Result |
|---|---|
| `npm ci` | ✅ |
| `npm test` (vitest, 2 tests) | ✅ 2/2 passed |
| `npm run lint` (eslint) | ✅ no findings |
| `npm run format:check` (prettier) | ✅ |
| `npm run build` (tsc --noEmit + vite build) | ✅ bundle built (245 kB JS) |

Run on GitHub Actions for commit `a78cf9b` (branch `main`):

| Job | Result |
|---|---|
| frontend (format, lint, test, build, npm audit) | ✅ success |
| windows (fmt, clippy, tests, round-trip, tauri build, smoke) | ❌ failed at `cargo clippy -D warnings`; all later steps skipped |
| audit (`cargo audit`) | ❌ failed (RUSTSEC-2026-0459, see §5) |

Run on GitHub Actions for this branch, run `48962029670` — **all green**:

| Job | Result |
|---|---|
| frontend | ✅ format, lint, test (2/2), build, npm audit |
| windows | ✅ fmt · clippy `-D warnings` · `cargo test --workspace` (16 unit tests + read-only Windows queries) · ignored round-trip test (every tweak applied and restored, GPU preference, startup approval, **file backup/restore**, DNS change) · `npx tauri build` (NSIS installer) · 15 s smoke start · artifact upload |
| audit | ✅ `cargo audit` after the rusqlite 0.43 bump |

**Not run, and why:** `cargo fmt/clippy/test` cannot run in this sandbox — there is no Rust
toolchain, and rustup/crates.io hosts are network-blocked (verified: connection refused).
All Rust verification therefore goes through GitHub Actions, which is why making CI failures
readable (`.github/report.sh`) was the first commit on this branch. The ignored
`core/tests/windows.rs` round-trip test *does* run on the Windows CI runner on every push
(and passed in run 48962029670).

**Not run, ever, by anyone yet:** the application on a real user PC (laptop/desktop,
AMD/Intel/NVIDIA). CI's Windows runner is a clean VM; it proves the code compiles, unit tests
pass, every change applies and rolls back, and the app starts — it does not prove behaviour on
driver stacks, real games, or elevated/unmanaged environments.

## 7. Existing dependencies

- Rust workspace: `tauri 2`, `kone-core` (path), `rusqlite 0.32` (bundled SQLite), `sysinfo 0.33`,
  `serde/serde_json`, `anyhow`; Windows-only: `winreg 0.55`, `windows-sys 0.59`.
- Frontend: `react 19`, `@tauri-apps/api 2.13`, dev: vite 8, typescript 6, tailwind 4,
  vitest 5, testing-library, eslint 9, prettier 3.
- Nothing exotic; versions are pinned in `package-lock.json` / `Cargo.lock`.
- Dependency updates are automated by Dependabot (weekly) but PRs must be merged manually.

## 8. Technical debt

1. ~~CI red at clippy/audit~~ — fixed on this branch (§5); `main` is still red until the PR
   merges.
2. `overview` runs blocking PowerShell + full sysinfo refresh per call; `usage()` returns 0 %
   for CPU on the first call (documented in code, handled by the UI loop).
3. `bench_run` occupies a command thread for up to 300 s (clamp) — acceptable now, but there is
   no cancel.
4. Every startup toggle journals under the single key `"startup"`; undo ordering is per-target
   so correctness holds, but key-based lookup (used for per-tweak undo) cannot address them.
5. `Target::Dns` is IPv4-only; `dns_bench` tests IPv4 resolvers only.
6. GPU dedicated memory falls back to `Win32_VideoController.AdapterRAM` (caps at 4 GB) when the
   64-bit driver value cannot be read — large GPUs may show 4 GB.
7. `list_tweaks` re-reads every tweak's targets on each call (O(catalog) registry/powercfg
   reads per poll); fine at 11 tweaks, worth revisiting if the catalog grows a lot.
8. Windows-only code paths (`win.rs`, startup enumeration, PowerShell queries) have no CI-less
   verification story for local development on non-Windows machines.
9. No CHANGELOG entry beyond the 0.1.0 stub; version is 0.1.0 everywhere (package.json,
   Cargo.toml, tauri.conf.json) — keep in sync when releasing.

## 9. Claude's last identifiable implementation progress

- One commit, `a78cf9b` "Build KONE 0.1.0: reversible optimization engine, Windows integration
  and UI" (2026-12-12 14:25 +0530), 64 files, +12,996 lines: essentially the entire current
  codebase, written as a single squashed drop.
- `docs/HONE_RESEARCH.md` is dated the same day and reads like the last planning artifact.
- GitHub Actions ran immediately after (main CI failure + 10 Dependabot PRs at 08:55–08:56 UTC);
  Claude stopped before reading/fixing those results, before writing the README-linked
  `docs/DEVELOPMENT_STATUS.md`, and before any roadmap item.
- Conclusion: Claude finished "0.1.0 feature build" and stopped at "first CI triage". Work
  continues exactly there: CI triage (§10.1–10.2), then docs (done in this handoff), then the
  next roadmap features.

## 10. Development tasks — status

Completed on this branch (each with CI verification):

1. ✅ **Make CI failures readable** — `.github/report.sh` + per-step tee in `ci.yml`; errors
   and lockfile diffs arrive as annotations.
2. ✅ **Fix `cargo clippy … -D warnings`** — three findings fixed in source (see §5).
3. ✅ **Fix `cargo audit`** — rusqlite 0.43 (libsqlite3-sys 0.40.0), lockfile taken verbatim
   from the CI resolution; audit green.
4. ✅ **Keep this file + DEVELOPMENT_STATUS.md updated** — done at each step.
5. ✅ **Startup folder entries** — `Target::File`, listing (user + all-users, 64 KB backup
   cap), `startup_folder_apps` / `disable_startup_folder` commands with listing-based path
   validation, Processes panel, Windows round-trip on CI.
6. ✅ **Per-entry Undo in the Processes screen** — for Run-key toggles and folder entries.
7. ✅ **More game detection** — GOG, EA, Origin, Ubisoft and Rockstar: default library-folder
   scans (`Roots::game_dirs`) plus documented registry keys via `registry_pairs()`, merged
   through `merge_pairs()` (vanished folders, launcher/uninstall/redist names and duplicates
   dropped; retail `GTA5.exe` gets an exe). `discover()` takes the registry pairs as a
   parameter so tests stay hermetic. Three games tests green with the whole pipeline
   (run 48966866568).

8. ✅ **Audit repairs P0–P3** (2026-12-12/13): P0 journal write-surface validation
   (`engine::validate` + forged-row filtering in `operations()`); P1 profiles hold only
   per-game settings with one-entry rollback; P1 Steam registry path, League of Legends,
   Store-layout Roblox; P2 diagnostics separate DNS from ICMP (`lookup` command, layered
   diagnose steps, DNS result wording), PresentMon busiest-process + stall filtering, temp
   cleaner errors instead of silent zeros; P3 full verification run `49076871679` green
   (fmt, clippy, all tests, round-trip, Tauri build + smoke, audit, frontend). Details in
   DEVELOPMENT_STATUS.md milestones.

9. ✅ **Journal integrity** (2026-12-13, verified run `50078870422`): folder + file ACLs via
   icacls (user, Administrators, SYSTEM — logged, never fatal), every row HMAC-SHA256 signed
   with a DPAPI-sealed key in `kv`; edited/forged rows vanish from `operations()`, apply
   fails closed if the key cannot be unsealed. Target validation stays in force as the
   boundary. The ignored `journal_integrity_and_permissions` test ran green on the CI
   Windows runner (real DPAPI + icacls + tamper detection). Deps hmac/sha2; the audit job
   refreshes Cargo.lock first.

Next tasks, in order:

10. **Merge this PR to main** so `main` carries the green CI, then evaluate the open
    Dependabot majors one at a time.
11. **Per-game recommended settings** (ROADMAP) for the detected titles, then
    **scheduled-task startup entries**, then **IPv6 DNS**, then adapter settings — each
    with a Windows round-trip test.
12. ~~Run the two ignored tests on a real PC~~ — **done on CI Windows** (run `50078870422`):
    `journal_integrity_and_permissions` and
    `profiles_switch_between_games_and_restore_the_previous_preference` both passed on the
    runner's real registry/DPAPI/icacls. Re-running them on a consumer Windows PC is
    optional belt-and-braces.
13. **Physical performance verification** by a human (ROADMAP first bullet): follow
    `docs/PHYSICAL_TESTING.md` across low-end Intel iGPU, AMD iGPU and a dedicated GPU,
    measuring FPS/frame-time consistency, input latency and network latency separately —
    nothing in CI replaces this; record results in DEVELOPMENT_STATUS.md.
