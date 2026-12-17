# KONE development status

The persistent record of what is built, what is verified, and what is not. Update it after every
meaningful milestone. Never mark a module complete without saying how it was verified.

**Current overall status: CI fully green on `arena/bdacb22c-kone`; 0.1.0 plus the startup-folder
milestone; not yet run on a physical Windows PC.** Last updated: 2026-12-12.

## How to verify (what "tested" means here)

| Level | Means | Where it runs |
|---|---|---|
| unit | Rust/vitest test passed | `cargo test --workspace`, `npm test` |
| UI | React screen renders real command replies and gates apply behind confirmation | `npm test` |
| CI | GitHub Actions windows job: fmt, clippy, all tests, ignored round-trip test, release build, 15 s smoke start | every push |
| PC | Physical Windows 10/11 machine, human observed | nobody yet |

This development sandbox is Linux without a Rust toolchain (rustup and crates.io are
network-blocked), so all Rust verification happens in GitHub Actions. CI failures are readable
as check-run annotations via `.github/report.sh` because direct log downloads are blocked.

## Module status

| Module | Status | Verified by |
|---|---|---|
| Change engine (backup → write → verify → undo) | complete | unit (5 tests) + CI + Windows round-trip test |
| Optimization catalog (11 tweaks, 5 presets, recommendation) | complete | unit (3 tests) + Windows round-trip test |
| Game discovery (Steam, Epic, Roblox, Minecraft, VALORANT, GOG, EA, Origin, Ubisoft, Rockstar) | complete | unit (3 tests) + CI |
| Game profiles (per-game GPU preference only; globals live on the Tweaks screen) | complete | UI test + Windows round-trip test |
| Network (ping/jitter/loss, DNS bench, DNS change, diagnostics) | complete | unit (4 tests) + Windows round-trip test (DNS) |
| Input (report-rate estimate, Input tweaks) | complete | UI test; report-rate itself observed only manually |
| Processes (list, end, protected rules) | complete | unit (1 test) + UI test |
| Startup apps (Run keys) with per-entry undo | complete | unit + UI test + Windows round-trip test |
| Startup folder entries (journal-backed file backup) | complete | unit (listing) + UI test + Windows round-trip test (file apply/restore on CI runner) |
| Scheduled-task startup entries | not started | ROADMAP |
| Performance Lab (30 s sample, PresentMon import, compare) | complete | unit (PresentMon parser) + UI test; capture not bundled |
| Restore Center (undo one, undo all, log, restore point) | complete | unit + UI test + Windows round-trip test |
| Temp cleaner | complete | unit (age, symlink) + UI test |
| Hardware/monitoring (CPU, RAM, GPU, disks, adapters) | complete | CI + UI test; GPU memory fallback caveat in handoff §8.6 |
| Admin elevation flow | complete (code) | UI test only; UAC prompt never observed outside CI |
| Frontend suite (2 tests) | complete | green locally and in CI |
| CI workflows | green on this branch (frontend, windows, audit jobs) | Actions run 49076871679 (latest; 48962029670 was the first full green) |
| IPv6 DNS, adapter settings, PresentMon bundling, code signing | not started | ROADMAP |

## Verified results — 2026-12-12 (branch `arena/bdacb22c-kone`)

- Local (Linux, Node 22): `npm ci` ✅ · `npm test` 2/2 ✅ · `npm run lint` ✅ ·
  `npm run format:check` ✅ · `npm run build` ✅.
- GitHub Actions run `48962029670` — **every step green**:
  - frontend: format:check, lint, test, build, npm audit ✅
  - windows: cargo fmt ✅ · clippy `-D warnings` ✅ · `cargo test --workspace` (16 unit tests
    plus the windows.rs read-only queries) ✅ · **the ignored round-trip test** — every tweak
    applied and rolled back on the real runner, plus GPU preference, startup approval, file
    backup/restore and the DNS change ✅ · `npx tauri build` (NSIS installer) ✅ · 15 s smoke
    start ✅ · artifact upload ✅
  - audit: `cargo audit` ✅ (after the rusqlite 0.43 bump moved bundled SQLite to
    libsqlite3-sys 0.40.0, fixing RUSTSEC-2026-0459)
- GitHub Actions run `48966866568` — **all jobs green again (4m37s with warm caches)** after
  the game-detection feature: fmt, clippy, unit tests (now including the three games tests),
  the ignored round-trip, Tauri build + smoke, cargo audit, frontend suite.
- The CI runner is a clean Windows VM — it is not a gaming PC. Nothing has been run on a
  physical Windows 10/11 machine by anyone yet.

## Milestones

- **2026-12-12 — Claude: 0.1.0 build** (`a78cf9b`): entire codebase — engine, catalog, discovery,
  network, processes, lab, restore, 9 screens, tests, CI, docs. CI then failed at clippy + audit;
  development stopped at first CI triage.
- **2026-12-12 — Arena: handoff + CI diagnostics**: `docs/ARENA_HANDOFF.md`, this file,
  `.github/report.sh`, per-step log capture in `ci.yml` — failing CI steps now publish their
  logs as annotations.
- **2026-12-12 — Arena: CI green**: fixed the clippy `useless_conversion` in `win.rs`, applied
  the CI-resolved `Cargo.lock` (rusqlite 0.43 / libsqlite3-sys 0.40, audit advisory fixed),
  hardened `net::adapters()` against adapters with no IPv4 interface (this was crashing the
  read-only test and would have errored the Overview and Network screens on such machines),
  fixed test-side adapter selection for the DNS round-trip.
- **2026-12-12 — Arena: startup-folder milestone**: `Target::File` goes through the same
  backup → write → verify → undo path as every other change; new `startup_folder_apps` and
  `disable_startup_folder` commands; Startup folder panel with Disable/Enable confirmations;
  per-entry Undo for Run-key toggles; unit test, UI coverage and a Windows round-trip on CI.
- **2026-12-12 — Arena: game detection (GOG, EA, Origin, Ubisoft, Rockstar)**: default
  library-folder scans plus documented registry keys (`GOG.com\Games` PATH, `EA Games`
  `Install Dir`, `Rockstar Games` InstallFolder), funnelled through one merge step that drops
  vanished folders, launcher/uninstall/redist names and duplicates; retail `GTA5.exe` folders
  get an exe so the GPU profile applies. `discover()` takes the registry pairs as a parameter
  so tests stay hermetic. Three games tests green in CI together with the whole pipeline.
- **2026-12-12 — Arena: P0, journal tamper-proofing** (audit repair): the journal lives in the
  user's AppData while KONE may run elevated, so its rows were untrusted input — a forged row
  could aim the elevated undo at any registry key or file. Every write (apply and undo) now
  passes `engine::validate`: a registry allowlist of exactly the (hive, key, value) triples
  KONE produces with expected value kinds, file targets confined to the Startup folders with
  lexical `..` resolution and the 64 KB cap, GUID checks for DNS/power targets. `operations()`
  drops rows whose targets fail validation, so a forged row is never listed, shown or undone.
  Tests: forged Winlogon row refused and invisible, allowlist accept/reject table, file escape
  and traversal attempts. New writes must be added to the allowlist deliberately.
  Residual risk (documented, not fixed): the journal file itself is not ACL'd or signed —
  validation bounds what a tampered row can do, it does not detect tampering.
- **2026-12-13 — Arena: P1, profile semantics** (audit repair): a game profile now holds only
  the per-app GPU preference — global optimizations stay on the Optimizations screen — and it
  lands as one journal entry, so undoing that entry restores the whole profile. Older saved
  profiles carrying a `tweaks` list load fine (serde ignores the field); the Gaming screen
  lost its per-game tweak checkboxes and says where the global ones live.
- **2026-12-13 — Arena: P1, Steam/Riot/Roblox discovery** (audit repair): Steam's real path
  comes from `HKCU\Software\Valve\Steam\SteamPath` (Program Files is only the fallback);
  Riot roots are probed (`C:\Riot Games` plus the Program Files variants) and League of
  Legends is listed beside VALORANT; Roblox additionally checks the Microsoft Store package
  layout (`Packages\ROBLOXROBLOX_*\LocalCache`), first install with a player executable wins.
  Tests: second Steam library through `libraryfolders.vdf`, VALORANT + League of Legends with
  client exe, desktop Roblox exactly once, Store-only machine.
- **2026-12-13 — Arena: P2, diagnostics and benchmarking** (audit repair): "Name lookup" in
  Connection diagnostics timed an ICMP ping to example.com — a DNS failure and an ICMP
  failure looked identical. It now calls the new `lookup` command (real system name
  resolution; an unresolvable name is an error, not loss), each diagnose step reports its own
  failure instead of aborting the run, and DNS bench rows show lookup times with a `failed`
  count rather than ping's jitter/loss wording. `parse_presentmon` now counts only the
  busiest process when a capture mixes game and overlay, and drops >10 s stall artifacts
  before computing statistics (two tests pin this; the original fixture passes unchanged).
  The temp cleaner errors (with the path) on an unreadable top-level folder instead of
  reporting zero files, and counts per-entry problems as skipped.
- **2026-12-13 — Arena: P3, full Windows verification** (audit repair): GitHub Actions run
  `49076871679` — all jobs green: `cargo fmt`, `clippy -D warnings`, all unit tests (now 30),
  the ignored round-trip on the real runner (every tweak, GPU, startup approval, the new
  Startup-folder `Target::File` fixture, DNS), Tauri release build + smoke + artifact,
  `cargo audit`, full frontend suite (format, lint, tests, build, npm audit). This is the
  checklist the audit asked for; physical-PC verification by a human is still outstanding.
- **2026-12-13 — Arena: journal integrity + PC test hooks — VERIFIED** run `50078870422`
  (all jobs green): journal folder/file narrowed to user + Administrators + SYSTEM (icacls),
  every operation row HMAC-SHA256 signed with a DPAPI-sealed key (trust-on-first-use only
  when no signed rows exist, otherwise fail closed); edited rows drop out of
  `operations()`; target validation unchanged. The ignored tests **executed on the CI
  Windows runner**: `journal_integrity_and_permissions` (real DPAPI seal/unseal, real
  icacls, tamper detection) and
  `profiles_switch_between_games_and_restore_the_previous_preference` (registry switch,
  remove, restore) both passed, alongside the full unit suite, round-trip, Tauri build and
  smoke. New deps hmac/sha2 (audit green). Physical-performance run-book:
  `docs/PHYSICAL_TESTING.md` — still a human task.
- Next: per-game recommended settings (ROADMAP), then IPv6/adapter settings.

## Known gaps and blockers

1. **No physical Windows testing** — ROADMAP first bullet; needs a human with a Windows 10/11
   PC. Until then, no module may be marked "PC-verified". The run-book for the required
   matrix (low-end Intel iGPU, AMD iGPU, dedicated GPU; FPS/frame-time, input latency and
   network latency each measured separately) is `docs/PHYSICAL_TESTING.md` — **not
   executed**. The journal-integrity and profile switch/remove/restore tests have run green
   on the CI Windows runner (run `50078870422` — real DPAPI, icacls and registry); running
   `cargo test -- --ignored` again on a consumer Windows PC is recommended but the CI run
   is the recorded evidence for those two.
2. **No local Rust toolchain in the dev sandbox** — iterate via pushed CI runs; keep changes
   small so each run is attributable.
3. **SmartScreen warning** — installer is unsigned (code signing is a later roadmap item).
4. **Open Dependabot majors** — CI is green now; evaluate one at a time (they were all red only
   because of the shared root causes, which are fixed).
5. **`main` still carries the original red CI** — merge this branch (PR #11) to get main green.
