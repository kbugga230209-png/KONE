//! Changes real settings and puts them back. Ignored by default; CI runs it on a throwaway Windows machine.
#![cfg(windows)]
use kone_core::engine::{reg, Hive, Journal, System, Target, Value};
use kone_core::win::{is_admin, Windows};
use kone_core::{net, system, tweaks};

fn round_trip(journal: &Journal, key: &str, changes: Vec<(Target, Value)>) {
    let before: Vec<Value> = changes.iter().map(|c| Windows.read(&c.0).unwrap()).collect();
    let id = journal.apply(&Windows, key, key, changes.clone()).unwrap();
    for (target, wanted) in &changes {
        assert_eq!(&Windows.read(target).unwrap(), wanted, "{key} not applied");
    }
    if let Some(id) = id {
        journal.rollback(&Windows, id).unwrap();
    }
    for (c, old) in changes.iter().zip(before) {
        assert_eq!(Windows.read(&c.0).unwrap(), old, "{key} not restored");
    }
    println!("OK {key}");
}

#[test]
#[ignore = "modifies the machine; run with --ignored on a test PC"]
fn every_change_applies_and_restores() {
    let journal = Journal::memory().unwrap();
    for t in tweaks::TWEAKS {
        if t.admin && !is_admin() {
            println!("SKIP {} (needs admin)", t.id);
            continue;
        }
        match t.changes(&Windows) {
            Ok(c) => round_trip(&journal, t.id, c),
            Err(e) => println!("SKIP {}: {e}", t.id),
        }
    }
    let gpu = reg(
        Hive::Hkcu,
        r"Software\Microsoft\DirectX\UserGpuPreferences",
        r"C:\kone-test\game.exe",
    );
    round_trip(&journal, "gpu", vec![(gpu, Value::Str("GpuPreference=2;".into()))]);
    let startup = system::startup_approval(Hive::Hkcu, false, "kone-test");
    round_trip(&journal, "startup", vec![(startup, system::startup_value(false))]);

    // File targets are validated to the Startup folders, so the fixture
    // lives there: a real shortcut-shaped file, backed up, deleted, and
    // restored by the journal like any user's entry would be.
    let (startup_dir, _) = system::startup_folder_dirs();
    let file = startup_dir.join("kone-roundtrip-test.lnk");
    std::fs::write(&file, b"kone-backup-bytes").unwrap();
    round_trip(
        &journal,
        "file",
        vec![(
            Target::File {
                path: file.display().to_string(),
            },
            Value::Absent,
        )],
    );
    let _ = std::fs::remove_file(&file);

    let adapters = net::adapters().unwrap();
    println!("adapters: {adapters}");
    let list = adapters.as_array().unwrap();
    // Prefer an adapter with a gateway: some virtual adapters report "Up" but
    // expose no IPv4 DNS configuration, which Set-DnsClientServerAddress
    // rejects outright.
    let up = list
        .iter()
        .find(|a| a["status"] == "Up" && a["gateway"].is_string())
        .or_else(|| list.iter().find(|a| a["status"] == "Up"));
    match up.and_then(|a| a["guid"].as_str()) {
        Some(guid) if is_admin() => round_trip(
            &journal,
            "dns",
            vec![(Target::Dns { guid: guid.into() }, Value::Str("1.1.1.1,1.0.0.1".into()))],
        ),
        _ => println!("SKIP dns (no adapter or not admin)"),
    }
}

#[test]
fn read_only_queries_work() {
    assert!(Windows.build() >= 10240);
    system::startup_apps(&Windows).unwrap();
    let (user, common) = system::startup_folder_dirs();
    println!("startup folder: {:?}", system::startup_folder_entries(&user, &common));
    println!("gpus: {}", system::gpus().unwrap());
    println!("gpu usage: {:?}", system::gpu_usage());
    println!("adapters: {}", net::adapters().unwrap());
}
