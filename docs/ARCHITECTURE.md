# Architecture

```
src/          React screens. Calls commands only.
src-tauri/    Thin Tauri command layer: validation, admin checks.
core/         All logic, testable without a window.
```

Every setting is a `Target` (registry value, active power plan, power setting, adapter DNS) with a `Value`.
`Journal::apply` reads all old values, commits them to SQLite as `pending`, writes, reads back, and restores on any
failure. A `pending` entry at startup means KONE died mid-change and the Overview screen offers to restore it.
An older change cannot be undone while a newer one touches the same setting.

Data: one SQLite file (backups, log, benchmarks, profiles and presets as JSON).

Admin: the app starts unelevated. HKLM and DNS changes require "Restart as administrator".
