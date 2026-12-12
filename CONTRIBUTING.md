# Contributing

Before a pull request: `npm run format:check && npm run lint && npm test && npm run build`, then
`cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`.

A new tweak goes in `core/src/tweaks.rs` and must:

1. have a defensible technical reason and say its trade-off;
2. write only through `engine::Target`, so it is backed up and reversible;
3. never disable Defender, Firewall, Windows Update or a critical service;
4. pass the Windows apply/rollback test (`cargo test -p kone-core --test windows -- --ignored`, on a test PC or VM).

No telemetry, ads or paywalls.
