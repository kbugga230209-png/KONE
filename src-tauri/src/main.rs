#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Thin command layer. Logic lives in kone-core.
use kone_core::engine::{active, reg, Hive, Journal, Operation, System, Target, Value};
use kone_core::{games, net, system, tweaks};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Manager, State};

#[cfg(windows)]
fn os() -> kone_core::win::Windows {
    kone_core::win::Windows
}

#[cfg(not(windows))]
struct Unsupported;
#[cfg(not(windows))]
impl System for Unsupported {
    fn build(&self) -> u32 {
        0
    }
    fn read(&self, _: &Target) -> anyhow::Result<Value> {
        anyhow::bail!("KONE changes settings on Windows only")
    }
    fn write(&self, _: &Target, _: &Value) -> anyhow::Result<()> {
        anyhow::bail!("KONE changes settings on Windows only")
    }
}
#[cfg(not(windows))]
fn os() -> Unsupported {
    Unsupported
}

fn is_admin() -> bool {
    #[cfg(windows)]
    return kone_core::win::is_admin();
    #[cfg(not(windows))]
    false
}

struct App {
    journal: Mutex<Journal>,
    sys: Mutex<sysinfo::System>,
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl App {
    fn journal(&self) -> Res<std::sync::MutexGuard<'_, Journal>> {
        self.journal.lock().map_err(err)
    }

    /// (cpu %, ram used, ram total). CPU needs two calls spaced apart, so the first reads 0.
    fn usage(&self) -> Res<(f32, u64, u64)> {
        let mut s = self.sys.lock().map_err(err)?;
        s.refresh_cpu_usage();
        s.refresh_memory();
        Ok((s.global_cpu_usage(), s.used_memory(), s.total_memory()))
    }
}

fn ram_gb(total: u64) -> f64 {
    total as f64 / 1_073_741_824.0
}

#[tauri::command(async)]
fn overview(app: State<App>) -> Res<Json> {
    let mut s = sysinfo::System::new();
    s.refresh_cpu_usage();
    s.refresh_memory();
    let cores = sysinfo::System::new().physical_core_count().unwrap_or(s.cpus().len());
    #[cfg(windows)]
    let battery = system::powershell("@(Get-CimInstance Win32_Battery).Count").is_ok_and(|o| o.trim() != "0");
    #[cfg(not(windows))]
    let battery = false;
    let (preset, reason) = tweaks::recommend(ram_gb(s.total_memory()), cores, battery);
    let disks: Vec<Json> = sysinfo::Disks::new_with_refreshed_list()
        .iter()
        .map(|d| json!({"mount": d.mount_point(), "kind": d.kind().to_string(), "total": d.total_space(), "free": d.available_space()}))
        .collect();
    let plan = match os().read(&Target::PowerPlan) {
        Ok(Value::Str(p)) => Some(p),
        _ => None,
    };
    let interrupted = app
        .journal()?
        .operations()
        .map_err(err)?
        .into_iter()
        .filter(|o| o.status == "pending" || o.status == "restore_failed")
        .map(|o| o.id)
        .collect::<Vec<_>>();
    Ok(json!({
        "cpu": s.cpus().first().map(|c| c.brand().trim()),
        "cores": cores,
        "threads": s.cpus().len(),
        "ram": s.total_memory(),
        "os": sysinfo::System::long_os_version(),
        "build": os().build(),
        "arch": std::env::consts::ARCH,
        "disks": disks,
        "battery": battery,
        "admin": is_admin(),
        "powerPlan": plan,
        "recommended": {"preset": preset, "reason": reason},
        "interrupted": interrupted,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

#[tauri::command(async)]
fn usage(app: State<App>) -> Res<Json> {
    let (cpu, used, total) = app.usage()?;
    Ok(json!({"cpu": cpu, "ramUsed": used, "ramTotal": total}))
}

#[tauri::command(async)]
fn gpu_usage() -> Option<f64> {
    system::gpu_usage()
}

#[tauri::command(async)]
fn gpus() -> Res<Json> {
    system::gpus().map_err(err)
}

#[tauri::command(async)]
fn adapters() -> Res<Json> {
    net::adapters().map_err(err)
}

#[derive(Serialize)]
struct TweakState {
    #[serde(flatten)]
    tweak: &'static tweaks::Tweak,
    /// on | off | unsupported
    state: &'static str,
    reason: Option<String>,
    /// Active journal entry that can undo this tweak.
    undo: Option<i64>,
    /// What applying would write.
    changes: Vec<Json>,
}

#[tauri::command(async)]
fn list_tweaks(app: State<App>) -> Res<Vec<TweakState>> {
    let ops = app.journal()?.operations().map_err(err)?;
    let sys = os();
    Ok(tweaks::TWEAKS
        .iter()
        .map(|tweak| {
            let undo = ops
                .iter()
                .find(|o| o.key == tweak.id && active(&o.status))
                .map(|o| o.id);
            let read = tweak.changes(&sys).and_then(|c| {
                c.into_iter()
                    .map(|(t, after)| Ok((sys.read(&t)?, t, after)))
                    .collect::<anyhow::Result<Vec<_>>>()
            });
            match read {
                Ok(rows) => {
                    let changes: Vec<Json> = rows
                        .iter()
                        .filter(|(before, _, after)| before != after)
                        .map(|(before, target, after)| json!({"target": target, "before": before, "after": after}))
                        .collect();
                    let state = if changes.is_empty() { "on" } else { "off" };
                    TweakState {
                        tweak,
                        state,
                        reason: None,
                        undo,
                        changes,
                    }
                }
                Err(e) => TweakState {
                    tweak,
                    state: "unsupported",
                    reason: Some(e.to_string()),
                    undo,
                    changes: vec![],
                },
            }
        })
        .collect())
}

fn apply_one(journal: &Journal, id: &str) -> Res<Option<i64>> {
    let tweak = tweaks::find(id).ok_or("Unknown tweak")?;
    if tweak.admin && !is_admin() {
        return Err("Needs administrator. Use Settings, Restart as administrator.".into());
    }
    let sys = os();
    let changes = tweak.changes(&sys).map_err(err)?;
    journal.apply(&sys, tweak.id, tweak.title, changes).map_err(err)
}

#[derive(Serialize)]
struct Outcome {
    title: String,
    ok: bool,
    message: String,
}

/// Each tweak is its own journal entry, so each can be undone alone.
#[tauri::command(async)]
fn apply_tweaks(app: State<App>, ids: Vec<String>) -> Res<Vec<Outcome>> {
    let journal = app.journal()?;
    Ok(ids
        .iter()
        .map(|id| {
            let title = tweaks::find(id).map_or_else(|| id.clone(), |t| t.title.into());
            match apply_one(&journal, id) {
                Ok(Some(_)) => Outcome {
                    title,
                    ok: true,
                    message: "Applied and verified".into(),
                },
                Ok(None) => Outcome {
                    title,
                    ok: true,
                    message: "Already set".into(),
                },
                Err(message) => Outcome {
                    title,
                    ok: false,
                    message,
                },
            }
        })
        .collect())
}

#[tauri::command]
fn presets() -> &'static [tweaks::Preset] {
    tweaks::PRESETS
}

#[tauri::command(async)]
fn get_setting(app: State<App>, key: String) -> Res<Option<String>> {
    app.journal()?.get(&key).map_err(err)
}

#[tauri::command(async)]
fn set_setting(app: State<App>, key: String, value: String) -> Res<()> {
    app.journal()?.set(&key, &value).map_err(err)
}

#[tauri::command(async)]
fn history(app: State<App>) -> Res<Vec<Operation>> {
    app.journal()?.operations().map_err(err)
}

#[tauri::command(async)]
fn logs(app: State<App>) -> Res<Vec<(i64, String)>> {
    app.journal()?.logs().map_err(err)
}

#[tauri::command(async)]
fn rollback(app: State<App>, id: i64) -> Res<()> {
    app.journal()?.rollback(&os(), id).map_err(err)
}

#[tauri::command(async)]
fn rollback_all(app: State<App>) -> Res<Vec<String>> {
    app.journal()?.rollback_all(&os()).map_err(err)
}

#[tauri::command(async)]
fn restore_point(app: State<App>) -> Res<()> {
    system::create_restore_point().map_err(err)?;
    app.journal()?.log("Created Windows restore point").map_err(err)
}

#[tauri::command(async)]
fn startup_apps(app: State<App>) -> Res<Vec<Json>> {
    let apps = system::startup_apps(&os()).map_err(err)?;
    let ops = app.journal()?.operations().map_err(err)?;
    Ok(apps
        .into_iter()
        .map(|a| {
            // The journal entry that would undo this entry's last toggle.
            let undo = ops
                .iter()
                .find(|o| active(&o.status) && o.changes.iter().any(|c| c.target == a.approval))
                .map(|o| o.id);
            json!({"name": a.name, "command": a.command, "enabled": a.enabled,
                   "machine": a.machine, "approval": a.approval, "undo": undo})
        })
        .collect())
}

/// Both Startup folders, plus entries KONE disabled (their file lives in the
/// journal until the change is undone).
#[tauri::command(async)]
fn startup_folder_apps(app: State<App>) -> Res<Vec<Json>> {
    let (user, common) = system::startup_folder_dirs();
    let listed = system::startup_folder_entries(&user, &common);
    let ops = app.journal()?.operations().map_err(err)?;
    let mut out: Vec<Json> = listed
        .iter()
        .map(|e| {
            let undo = ops
                .iter()
                .find(|o| {
                    active(&o.status)
                        && o.key == "startup_folder"
                        && o.changes.iter().any(|c| {
                            matches!(&c.target, Target::File { path } if *path == e.path) && c.after == Value::Absent
                        })
                })
                .map(|o| o.id);
            json!({"name": e.name.clone(), "path": e.path.clone(), "size": e.size,
                   "machine": e.machine, "toggleable": e.toggleable,
                   "enabled": true, "undo": undo})
        })
        .collect();
    let present: Vec<&str> = listed.iter().map(|e| e.path.as_str()).collect();
    let mut gone: Vec<&str> = Vec::new();
    for o in ops.iter().filter(|o| active(&o.status) && o.key == "startup_folder") {
        for c in &o.changes {
            let Target::File { path } = &c.target else { continue };
            if c.after != Value::Absent || present.contains(&path.as_str()) || gone.contains(&path.as_str()) {
                continue;
            }
            gone.push(path);
            let name = std::path::Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());
            out.push(json!({"name": name, "path": path.clone(), "size": 0,
                           "machine": std::path::Path::new(path).starts_with(&common),
                           "toggleable": true, "enabled": false, "undo": o.id}));
        }
    }
    Ok(out)
}

/// Removes a Startup-folder file after the journal has copied its bytes.
/// Only paths from a fresh listing may be written, never arbitrary input.
#[tauri::command(async)]
fn disable_startup_folder(app: State<App>, path: String) -> Res<()> {
    let (user, common) = system::startup_folder_dirs();
    let item = system::startup_folder_entries(&user, &common)
        .into_iter()
        .find(|e| e.path == path)
        .ok_or("Startup entry not found")?;
    if !item.toggleable {
        return Err("This file is too large to back up into the journal.".into());
    }
    if item.machine && !is_admin() {
        return Err("This entry applies to all users and needs administrator.".into());
    }
    app.journal()?
        .apply(
            &os(),
            "startup_folder",
            &format!("Disable startup entry {}", item.name),
            vec![(Target::File { path: item.path }, Value::Absent)],
        )
        .map(drop)
        .map_err(err)
}

#[tauri::command(async)]
fn set_startup(app: State<App>, approval: Target, enabled: bool) -> Res<()> {
    let sys = os();
    // Only entries we listed ourselves may be written.
    let item = system::startup_apps(&sys)
        .map_err(err)?
        .into_iter()
        .find(|a| a.approval == approval)
        .ok_or("Startup entry not found")?;
    if item.machine && !is_admin() {
        return Err("This entry applies to all users and needs administrator.".into());
    }
    let title = format!(
        "{} startup app {}",
        if enabled { "Enable" } else { "Disable" },
        item.name
    );
    app.journal()?
        .apply(
            &sys,
            "startup",
            &title,
            vec![(item.approval, system::startup_value(enabled))],
        )
        .map(drop)
        .map_err(err)
}

/// A profile holds only what is specific to one game. System-wide
/// optimizations belong to the Tweaks screen; older saved profiles may
/// still carry a `tweaks` list, which serde ignores.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Profile {
    exe: String,
    high_gpu: bool,
}

fn saved_games(journal: &Journal) -> Res<Vec<games::Game>> {
    Ok(journal
        .get("custom_games")
        .map_err(err)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

#[tauri::command(async)]
fn list_games(app: State<App>) -> Res<Vec<games::Game>> {
    let (_, _, total) = app.usage()?;
    let mut found = games::discover(&games::Roots::from_env(), ram_gb(total), &games::registry_pairs());
    found.extend(saved_games(&*app.journal()?)?);
    Ok(found)
}

fn check_exe(path: &str) -> Res<()> {
    let p = std::path::Path::new(path);
    let is_exe = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !p.is_absolute() || !is_exe || !p.is_file() {
        return Err("Enter the full path of an existing .exe file".into());
    }
    Ok(())
}

#[tauri::command(async)]
fn add_game(app: State<App>, name: String, exe: String) -> Res<()> {
    check_exe(&exe)?;
    let journal = app.journal()?;
    let mut list = saved_games(&journal)?;
    list.retain(|g| g.exe.as_deref() != Some(&exe));
    let dir = std::path::Path::new(&exe)
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    list.push(games::Game {
        name,
        source: "Custom".into(),
        dir,
        exe: Some(exe),
        launch: None,
        tip: None,
    });
    journal
        .set("custom_games", &serde_json::to_string(&list).map_err(err)?)
        .map_err(err)
}

/// Applies a game profile: the Windows per-app GPU preference. A profile
/// only ever holds per-game settings, and everything it changes lands as
/// one journal entry, so undoing that entry restores the whole profile.
#[tauri::command(async)]
fn apply_profile(app: State<App>, name: String, profile: Profile) -> Res<Vec<Outcome>> {
    let mut out = Vec::new();
    if profile.high_gpu {
        check_exe(&profile.exe)?;
        let target = reg(
            Hive::Hkcu,
            r"Software\Microsoft\DirectX\UserGpuPreferences",
            &profile.exe,
        );
        let title = format!("High performance GPU for {name}");
        let result = app.journal()?.apply(
            &os(),
            "gpu",
            &title,
            vec![(target, Value::Str("GpuPreference=2;".into()))],
        );
        out.push(match result {
            Ok(_) => Outcome {
                title,
                ok: true,
                message: "Set".into(),
            },
            Err(e) => Outcome {
                title,
                ok: false,
                message: e.to_string(),
            },
        });
    }
    Ok(out)
}

#[tauri::command(async)]
fn launch_game(url: String) -> Res<()> {
    let id = url
        .strip_prefix("steam://rungameid/")
        .ok_or("Unsupported launch link")?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("Unsupported launch link".into());
    }
    std::process::Command::new("explorer.exe")
        .arg(&url)
        .spawn()
        .map(drop)
        .map_err(err)
}

#[tauri::command(async)]
fn ping(host: String, count: u32) -> Res<net::Stats> {
    net::ping(&host, count).map_err(err)
}

/// Times system name resolution — the DNS half of the diagnostics, kept
/// separate from ICMP ping so a failure names the layer that failed.
#[tauri::command(async)]
fn lookup(domain: String) -> Res<net::Stats> {
    net::lookup(&domain).map_err(err)
}

#[tauri::command(async)]
fn dns_bench(current: Vec<String>) -> Vec<Json> {
    let mut servers: Vec<(String, String)> = current
        .into_iter()
        .take(2)
        .map(|ip| (format!("Current ({ip})"), ip))
        .collect();
    for (name, ip) in [
        ("Cloudflare", "1.1.1.1"),
        ("Google", "8.8.8.8"),
        ("Quad9", "9.9.9.9"),
        ("OpenDNS", "208.67.222.222"),
    ] {
        servers.push((name.into(), ip.into()));
    }
    servers
        .into_iter()
        .filter_map(|(name, ip)| {
            let addr = format!("{ip}:53").parse().ok()?;
            Some(match net::dns_test(addr) {
                Ok(stats) => json!({"name": name, "ip": ip, "stats": stats}),
                Err(e) => json!({"name": name, "ip": ip, "error": e.to_string()}),
            })
        })
        .collect()
}

#[tauri::command(async)]
fn set_dns(app: State<App>, guid: String, servers: String) -> Res<()> {
    if !is_admin() {
        return Err("Changing DNS needs administrator.".into());
    }
    let list = net::parse_dns_list(&servers).map_err(err)?.join(",");
    let title = if list.is_empty() {
        "Set DNS to automatic".into()
    } else {
        format!("Set DNS to {list}")
    };
    app.journal()?
        .apply(&os(), "dns", &title, vec![(Target::Dns { guid }, Value::Str(list))])
        .map(drop)
        .map_err(err)
}

#[tauri::command(async)]
fn processes(app: State<App>) -> Res<Vec<Json>> {
    let mut s = app.sys.lock().map_err(err)?;
    s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let windir = system::windir();
    let cpus = sysinfo::System::new_with_specifics(
        sysinfo::RefreshKind::nothing().with_cpu(sysinfo::CpuRefreshKind::nothing()),
    )
    .cpus()
    .len()
    .max(1) as f32;
    let mut list: Vec<_> = s.processes().values().filter(|p| p.thread_kind().is_none()).collect();
    list.sort_by(|a, b| {
        b.cpu_usage()
            .total_cmp(&a.cpu_usage())
            .then(b.memory().cmp(&a.memory()))
    });
    Ok(list
        .into_iter()
        .map(|p| {
            let name = p.name().to_string_lossy().into_owned();
            let protected = system::is_protected(p.pid().as_u32(), &name, p.exe(), &windir);
            json!({"pid": p.pid().as_u32(), "name": name, "path": p.exe(), "cpu": p.cpu_usage() / cpus,
                   "memory": p.memory(), "started": p.start_time(), "protected": protected})
        })
        .collect())
}

/// `started` guards against the pid having been reused since the list was drawn.
#[tauri::command(async)]
fn kill_process(app: State<App>, pid: u32, started: u64) -> Res<()> {
    let name = {
        let mut s = app.sys.lock().map_err(err)?;
        let id = sysinfo::Pid::from_u32(pid);
        s.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[id]), true);
        let p = s
            .process(id)
            .filter(|p| p.start_time() == started)
            .ok_or("Process already ended")?;
        let name = p.name().to_string_lossy().into_owned();
        if system::is_protected(pid, &name, p.exe(), &system::windir()) {
            return Err(format!("{name} is protected"));
        }
        if !p.kill() {
            return Err(format!("Windows refused to end {name}"));
        }
        name
    };
    app.journal()?
        .log(&format!("Ended process {name} ({pid})"))
        .map_err(err)
}

#[tauri::command(async)]
fn temp_files(app: State<App>, delete: bool) -> Res<system::TempReport> {
    // An unreadable temp folder surfaces as an error instead of "0 files".
    let report = system::clean_temp(&std::env::temp_dir(), Duration::from_secs(24 * 3600), delete).map_err(err)?;
    if delete {
        app.journal()?
            .log(&format!(
                "Deleted {} temp files ({} bytes). Cannot be undone.",
                report.files, report.bytes
            ))
            .map_err(err)?;
    }
    Ok(report)
}

fn save_bench(journal: &Journal, label: &str, sample: &system::Sample) -> Res<()> {
    let data = serde_json::to_string(sample).map_err(err)?;
    journal
        .0
        .execute("INSERT INTO bench(label, data) VALUES(?1, ?2)", [label, &data])
        .map(drop)
        .map_err(err)
}

#[tauri::command(async)]
fn bench_run(app: State<App>, label: String, seconds: u64) -> Res<system::Sample> {
    let seconds = seconds.clamp(5, 300);
    let (mut cpu, mut ram) = (0.0, 0.0);
    app.usage()?;
    let network = std::thread::spawn(|| net::ping("1.1.1.1", 10).ok());
    let gpu = std::thread::spawn(system::gpu_usage);
    for _ in 0..seconds {
        std::thread::sleep(Duration::from_secs(1));
        let (c, used, total) = app.usage()?;
        cpu += f64::from(c);
        ram += 100.0 * used as f64 / total.max(1) as f64;
    }
    let network = network.join().ok().flatten();
    let sample = system::Sample {
        cpu_pct: Some(cpu / seconds as f64),
        ram_pct: Some(ram / seconds as f64),
        gpu_pct: gpu.join().ok().flatten(),
        ping_ms: network.as_ref().and_then(|n| n.avg_ms),
        loss_pct: network.as_ref().map(|n| n.loss_pct),
        ..Default::default()
    };
    save_bench(&*app.journal()?, &label, &sample)?;
    Ok(sample)
}

#[tauri::command(async)]
fn bench_import(app: State<App>, label: String, csv: String) -> Res<()> {
    let sample = system::parse_presentmon(&csv).map_err(err)?;
    save_bench(&*app.journal()?, &label, &sample)
}

#[tauri::command(async)]
fn bench_list(app: State<App>) -> Res<Vec<Json>> {
    let journal = app.journal()?;
    let mut q = journal
        .0
        .prepare("SELECT id, at, label, data FROM bench ORDER BY id DESC")
        .map_err(err)?;
    let rows = q
        .query_map([], |r| {
            let data: String = r.get(3)?;
            Ok(
                json!({"id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "label": r.get::<_, String>(2)?,
                      "data": serde_json::from_str::<Json>(&data).unwrap_or_default()}),
            )
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

#[tauri::command(async)]
fn bench_delete(app: State<App>, id: i64) -> Res<()> {
    app.journal()?
        .0
        .execute("DELETE FROM bench WHERE id=?1", [id])
        .map(drop)
        .map_err(err)
}

#[tauri::command]
fn relaunch_admin(handle: tauri::AppHandle) -> Res<()> {
    let exe = std::env::current_exe().map_err(err)?;
    let exe = exe.display().to_string().replace('\'', "''");
    system::powershell(&format!("Start-Process -FilePath '{exe}' -Verb RunAs")).map_err(err)?;
    handle.exit(0);
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            // Narrow the journal's folder to this user, Administrators and
            // SYSTEM before the database exists; the file inherits that and
            // is then restricted explicitly as well. Failures are logged,
            // never fatal — row signing and target validation hold either way.
            let dir_acl = system::restrict_to_admins(&dir);
            let db = dir.join("kone.db");
            let journal = Journal::open(&db)?;
            let file_acl = system::restrict_to_admins(&db);
            let perms = match (&dir_acl, &file_acl) {
                (Ok(()), Ok(())) => {
                    "restricted to this user, Administrators and SYSTEM".to_string()
                }
                (a, b) => format!(
                    "could not be fully applied (folder: {}; file: {})",
                    a.as_ref().err().map_or_else(|_| "ok".into(), ToString::to_string),
                    b.as_ref().err().map_or_else(|_| "ok".into(), ToString::to_string),
                ),
            };
            journal.log(&format!("Journal permissions: {perms}"))?;
            app.manage(App {
                journal: Mutex::new(journal),
                sys: Mutex::new(sysinfo::System::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            usage,
            gpu_usage,
            gpus,
            adapters,
            list_tweaks,
            apply_tweaks,
            presets,
            get_setting,
            set_setting,
            history,
            logs,
            rollback,
            rollback_all,
            restore_point,
            startup_apps,
            set_startup,
            startup_folder_apps,
            disable_startup_folder,
            list_games,
            add_game,
            apply_profile,
            launch_game,
            ping,
            lookup,
            dns_bench,
            set_dns,
            processes,
            kill_process,
            temp_files,
            bench_run,
            bench_import,
            bench_list,
            bench_delete,
            relaunch_admin
        ])
        .run(tauri::generate_context!())
        .expect("KONE failed to start");
}
