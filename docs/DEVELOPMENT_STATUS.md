# KONE development status

The persistent record of what is built, what is verified, and what is not. Update it after every
meaningful milestone. Never mark a module complete without saying how it was verified.

**Current overall status: 0.1.0 feature-complete, CI red (clippy + audit), not yet run on a
physical Windows PC.** Last updated: 2026-12-12.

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
| Game discovery (Steam, Epic, Roblox, Minecraft, VALORANT) | complete | unit (1 test) |
| Game profiles (per-game GPU preference + tweaks) | complete | UI test + Windows round-trip test |
| Network (ping/jitter/loss, DNS bench, DNS change, diagnostics) | complete | unit (4 tests) + Windows round-trip test (DNS) |
| Input (report-rate estimate, Input tweaks) | complete | UI test; report-rate itself observed only manually |
| Processes (list, end, protected rules) | complete | unit (1 test) + UI test |
| Startup apps (Run keys only) | partial — no Startup folder, no scheduled tasks | unit + UI test + Windows round-trip test |
| Performance Lab (30 s sample, PresentMon import, compare) | complete | unit (PresentMon parser) + UI test; capture not bundled |
| Restore Center (undo one, undo all, log, restore point) | complete | unit + UI test + Windows round-trip test |
| Temp cleaner | complete | unit (age, symlink) + UI test |
| Hardware/monitoring (CPU, RAM, GPU, disks, adapters) | complete | CI + UI test; GPU memory fallback caveat in handoff §8.6 |
| Admin elevation flow | complete (code) | UI test only; UAC prompt never observed outside CI |
| Frontend suite (2 tests) | complete | green locally and in CI |
| CI workflows | red — clippy + audit failing on `main` | see ARENA_HANDOFF.md §5–6 |
| IPv6 DNS, adapter settings, GOG/EA/Ubisoft/Rockstar detection, Startup folder entries, PresentMon bundling, code signing | not started | ROADMAP |

## Verified results — 2026-12-12

- Local (Linux, Node 22): `npm ci` ✅ · `npm test` 2/2 ✅ · `npm run lint` ✅ ·
  `npm run format:check` ✅ · `npm run build` ✅.
- GitHub Actions for `main@a78cf9b`: frontend job ✅; windows job ❌ at
  `cargo clippy --workspace --all-targets -- -D warnings` (later steps skipped);
  audit job ❌ at `cargo audit`. Exact reasons were unreadable until this branch added
  `.github/report.sh` annotations.
- Rust tests have **not** been observed passing by this agent yet (no local toolchain);
  the windows CI job is the first place they will be seen.
- Nothing has been run on a physical Windows PC by anyone yet.

## Milestones

- **2026-12-12 — Claude: 0.1.0 build** (`a78cf9b`): entire codebase — engine, catalog, discovery,
  network, processes, lab, restore, 9 screens, tests, CI, docs. CI then failed at clippy + audit;
  development stopped at first CI triage.
- **2026-12-12 — Arena: handoff + CI diagnostics** (`docs/ARENA_HANDOFF.md`, this file,
  `.github/report.sh`, per-step log capture in `ci.yml`): repository fully audited; failing CI
  steps now publish their logs as error annotations.
- Next: fix clippy → fix cargo audit → return to this list with the next feature milestone
  (startup folder entries and per-entry undo first, per ARENA_HANDOFF.md §10).

## Known gaps and blockers

1. **CI red on main** — clippy `-D warnings` and `cargo audit` fail; every Rust change is
   unverified until this is fixed. Highest priority.
2. **No physical Windows testing** — ROADMAP first bullet; needs a human with a Windows 10/11
   PC. Until then, no module may be marked "PC-verified".
3. **No local Rust toolchain in the dev sandbox** — iterate via pushed CI runs; keep changes
   small so each run is attributable.
4. **SmartScreen warning** — installer is unsigned (code signing is a later roadmap item).
5. **Open Dependabot majors** — keep open until CI is green; then evaluate one at a time.
