//! Changes real settings and puts them back. Ignored by default; CI runs it on a throwaway Windows machine.
#![cfg(windows)]
use kone_core::engine::{reg, Hive, Journal, MacKey, System, Target, Value};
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

/// Audit item: journal permissions plus row signing, on a real file with
/// real DPAPI and icacls. An edited row must vanish from every listing.
#[test]
#[ignore = "changes ACLs and one registry value; runs with the round-trip"]
fn journal_integrity_and_permissions() {
    let dir = std::env::temp_dir().join(format!("kone-journal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    system::restrict_to_admins(&dir).expect("icacls on the journal folder");
    let db = dir.join("kone.db");
    let journal = Journal::open(&db).expect("open with a DPAPI-sealed key");
    assert!(
        matches!(journal.1, MacKey::Live(_)),
        "Windows must load a live signing key"
    );
    system::restrict_to_admins(&db).expect("icacls on the journal file");

    // Its own fake-exe value: the round-trip test runs in parallel and
    // owns GameBar and C:\kone-test\game.exe, so never share those.
    let target = reg(
        Hive::Hkcu,
        r"Software\Microsoft\DirectX\UserGpuPreferences",
        r"C:\kone-integrity-test\game.exe",
    );
    let before = Windows.read(&target).unwrap();
    let after = Value::Str("GpuPreference=1;".into());
    let id = journal
        .apply(&Windows, "integrity", "integrity test", vec![(target.clone(), after)])
        .unwrap()
        .expect("a real change to sign");
    assert_eq!(journal.operations().unwrap().len(), 1, "signed row listed");
    journal
        .0
        .execute("UPDATE ops SET changes='[]' WHERE id=?1", [id])
        .unwrap();
    assert!(
        journal.operations().unwrap().is_empty(),
        "an edited row must not be listed"
    );

    // Put the machine back exactly as it was.
    journal.0.execute("DELETE FROM ops", []).unwrap();
    Windows.write(&target, &before).unwrap();
    assert_eq!(Windows.read(&target).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
    println!("OK journal integrity + permissions");
}

/// Audit item: switching profiles, removing one, and restoring the GPU
/// preference the game had before KONE touched it.
#[test]
#[ignore = "modifies the machine; run with --ignored on a test PC"]
fn profiles_switch_between_games_and_restore_the_previous_preference() {
    let journal = Journal::memory();
    let prefs = r"Software\Microsoft\DirectX\UserGpuPreferences";
    let a = reg(Hive::Hkcu, prefs, r"C:\kone-profile-test\a.exe");
    let b = reg(Hive::Hkcu, prefs, r"C:\kone-profile-test\b.exe");
    let before_a = Windows.read(&a).unwrap();
    let before_b = Windows.read(&b).unwrap();
    let set = || Value::Str("GpuPreference=2;".into());

    // Apply profile A, then switch to B: both live at once (different keys).
    let ida = journal
        .apply(
            &Windows,
            "gpu",
            "High performance GPU for A",
            vec![(a.clone(), set())],
        )
        .unwrap()
        .unwrap();
    let idb = journal
        .apply(
            &Windows,
            "gpu",
            "High performance GPU for B",
            vec![(b.clone(), set())],
        )
        .unwrap()
        .unwrap();
    assert_eq!(Windows.read(&a).unwrap(), set());
    assert_eq!(Windows.read(&b).unwrap(), set());

    // Removing profile B leaves A untouched and restores B's previous value.
    journal.rollback(&Windows, idb).unwrap();
    assert_eq!(Windows.read(&a).unwrap(), set(), "A survives B's removal");
    assert_eq!(Windows.read(&b).unwrap(), before_b);

    // Removing A puts the machine back exactly as it was.
    journal.rollback(&Windows, ida).unwrap();
    assert_eq!(Windows.read(&a).unwrap(), before_a);

    // Re-applying after removal works like a fresh profile, and undoes clean.
    let again = journal
        .apply(
            &Windows,
            "gpu",
            "High performance GPU for A",
            vec![(a.clone(), set())],
        )
        .unwrap()
        .expect("fresh apply after removal");
    journal.rollback(&Windows, again).unwrap();
    assert_eq!(Windows.read(&a).unwrap(), before_a);
    println!("OK profile switch / remove / restore");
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
