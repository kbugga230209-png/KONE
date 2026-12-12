# KONE

Free, open-source Windows 10/11 gaming optimizer. No ads, no account, no premium tier, no telemetry.

**Status: early (0.1.0).** Read [what is tested and what is not](docs/DEVELOPMENT_STATUS.md) before using it.

## What it does

- **Optimizations**: 11 documented settings, 5 presets plus your own. Each shows the exact writes, asks first, backs up, verifies, and can be undone.
- **Gaming**: finds Steam, Epic, GOG, EA, Origin, Ubisoft, Rockstar, Roblox, Minecraft and
  VALORANT installs; per-game profiles.
- **Network**: DNS timing and switching, ping, jitter, packet loss, router/internet/DNS diagnostics.
- **Input**: mouse acceleration, USB selective suspend, Sticky Keys prompt, report-rate check.
- **Processes**: live CPU and memory, startup app toggles, protected system processes.
- **Performance Lab**: measured before/after comparison; FPS from PresentMon captures.
- **Restore Center**: undo one change or all; recovers interrupted changes; restore points.

It makes no FPS or ping promises. Measure on your own PC.

## Build

Needs Windows, [Rust](https://rustup.rs), Node 22 and WebView2.

```
npm ci
npm run tauri dev      # run
npm run tauri build    # installer in target/release/bundle/nsis
npm test && cargo test --workspace
```

The installer is not code-signed, so SmartScreen will warn.

## Docs

[Architecture](docs/ARCHITECTURE.md) · [Roadmap](docs/ROADMAP.md) · [Hone research](docs/HONE_RESEARCH.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

MIT licensed. Not affiliated with Hone or any game publisher.
