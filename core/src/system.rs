//! Hardware, processes, startup apps, temp files, benchmarks.
use crate::engine::{reg, Hive, System, Target, Value};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c
}

/// Output of a command, whatever its exit code.
pub fn run_any(program: &str, args: &[&str]) -> Result<String> {
    let out = command(program)
        .args(args)
        .output()
        .with_context(|| format!("Cannot run {program}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = command(program)
        .args(args)
        .output()
        .with_context(|| format!("Cannot run {program}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(if out.stderr.is_empty() {
            &out.stdout
        } else {
            &out.stderr
        });
        bail!("{program}: {}", err.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn powershell(script: &str) -> Result<String> {
    let script = format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}");
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script])
}

pub fn powershell_json(expr: &str) -> Result<serde_json::Value> {
    let out = powershell(&format!("ConvertTo-Json -Depth 4 -Compress -InputObject ({expr})"))?;
    Ok(serde_json::from_str(out.trim()).unwrap_or(serde_json::Value::Null))
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex(s: &str) -> Result<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        bail!("odd-length hex string");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(Into::into))
        .collect()
}

/// C# shim for DPAPI, added to PowerShell on demand. The journal's HMAC key
/// is sealed with the user scope: other local users cannot unprotect it, and
/// it never travels as plaintext.
const DPAPI: &str = r#"Add-Type -Namespace Kone -Name Dpapi -MemberDefinition @'
// Add-Type wraps this snippet inside a class: no `using` directives are
// allowed, so every framework type is spelled in full and the members are
// public where PowerShell calls them ([Kone.Dpapi]::Seal / ::Unseal).
[System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
public struct BLOB { public int cbData; public System.IntPtr pbData; }
[System.Runtime.InteropServices.DllImport("crypt32.dll", SetLastError=true)] private static extern bool CryptProtectData(ref BLOB i, string d, System.IntPtr e, System.IntPtr r, System.IntPtr p, int f, ref BLOB o);
[System.Runtime.InteropServices.DllImport("crypt32.dll", SetLastError=true)] private static extern bool CryptUnprotectData(ref BLOB i, System.IntPtr d, System.IntPtr e, System.IntPtr r, System.IntPtr p, int f, ref BLOB o);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] private static extern System.IntPtr LocalFree(System.IntPtr h);
private static BLOB Wrap(byte[] b) { var x = new BLOB { cbData = b.Length, pbData = System.Runtime.InteropServices.Marshal.AllocHGlobal(b.Length); System.Runtime.InteropServices.Marshal.Copy(b, 0, x.pbData, b.Length); return x; }
private static byte[] Take(ref BLOB b) { var r = new byte[b.cbData]; System.Runtime.InteropServices.Marshal.Copy(b.pbData, r, 0, b.cbData); LocalFree(b.pbData); return r; }
public static byte[] Seal(byte[] data) { var i = Wrap(data); var o = new BLOB(); if (!CryptProtectData(ref i, "kone-journal", System.IntPtr.Zero, System.IntPtr.Zero, System.IntPtr.Zero, 1, ref o)) { System.Runtime.InteropServices.Marshal.FreeHGlobal(i.pbData); throw new System.Exception("protect " + System.Runtime.InteropServices.Marshal.GetLastWin32Error()); } System.Runtime.InteropServices.Marshal.FreeHGlobal(i.pbData); return Take(ref o); }
public static byte[] Unseal(byte[] data) { var i = Wrap(data); var o = new BLOB(); if (!CryptUnprotectData(ref i, System.IntPtr.Zero, System.IntPtr.Zero, System.IntPtr.Zero, System.IntPtr.Zero, 1, ref o)) { System.Runtime.InteropServices.Marshal.FreeHGlobal(i.pbData); throw new System.Exception("unprotect " + System.Runtime.InteropServices.Marshal.GetLastWin32Error()); } System.Runtime.InteropServices.Marshal.FreeHGlobal(i.pbData); return Take(ref o); }
'@"#;

/// A fresh random journal key as hex.
pub fn random_journal_key() -> Result<String> {
    let out = powershell(
        "$r=[Security.Cryptography.RandomNumberGenerator]::Create(); \
         $b=New-Object byte[] 32; $r.GetBytes($b); \
         ([BitConverter]::ToString($b)).Replace('-','')",
    )?;
    let hex = out.trim().to_string();
    from_hex(&hex)?; // validate before anyone stores it
    Ok(hex)
}

/// Seals a hex key with DPAPI (user scope); returns the sealed blob, base64.
pub fn seal_journal_key(key_hex: &str) -> Result<String> {
    from_hex(key_hex)?; // refuse anything that is not the key's own format
    let out = powershell(&format!(
        "{DPAPI}; $h='{key_hex}'; $b=New-Object byte[] ($h.Length/2); \
         for($i=0;$i -lt $b.Length;$i++){{ $b[$i]=[Convert]::ToByte($h.Substring($i*2,2),16) }}; \
         [Convert]::ToBase64String([Kone.Dpapi]::Seal($b))"
    ))?;
    Ok(out.trim().to_string())
}

/// Reverses [`seal_journal_key`]; the hex key, or an error when the blob was
/// sealed for another user or has been tampered with.
pub fn unseal_journal_key(sealed: &str) -> Result<String> {
    let out = powershell(&format!(
        "{DPAPI}; $b=[Convert]::FromBase64String('{sealed}'); \
         ([BitConverter]::ToString([Kone.Dpapi]::Unseal($b))).Replace('-','')"
    ))?;
    let hex = out.trim().to_string();
    from_hex(&hex)?;
    Ok(hex.to_lowercase())
}

/// Narrows a file (or folder) to the current user, Administrators and
/// SYSTEM, dropping every other ACE, inherited or not.
pub fn restrict_to_admins(path: &Path) -> Result<()> {
    let p = path.display().to_string().replace('\'', "''");
    powershell(&format!(
        "$u=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value; \
         icacls '{p}' /inheritance:r /grant:r \"*${{u}}:(F)\" '*S-1-5-32-544:(F)' '*S-1-5-18:(F)' | Out-Null; \
         if ($LASTEXITCODE -ne 0) {{ throw \"icacls failed: $LASTEXITCODE\" }}"
    ))?;
    Ok(())
}

/// GPU names and dedicated memory. AdapterRAM caps at 4 GB, so prefer the driver's 64-bit value.
pub fn gpus() -> Result<serde_json::Value> {
    powershell_json(
        "@(Get-CimInstance Win32_VideoController | ForEach-Object { $n=$_.Name; \
          $q = Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0*' -ErrorAction SilentlyContinue | \
               Where-Object DriverDesc -eq $n | Select-Object -First 1 -ExpandProperty 'HardwareInformation.qwMemorySize' -ErrorAction SilentlyContinue; \
          [pscustomobject]@{ name=$n; driver=$_.DriverVersion; memory=$(if ($q) { [int64]$q } else { [int64]$_.AdapterRAM }) } })",
    )
}

/// Busiest GPU engine type in percent, summed across processes. None when Windows exposes no counter.
pub fn gpu_usage() -> Option<f64> {
    let out = powershell(
        "$s = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine | \
           Group-Object { $_.Name -replace '^pid_\\d+_','' -replace '_eng_\\d+','' } | \
           ForEach-Object { ($_.Group | Measure-Object UtilizationPercentage -Sum).Sum }; \
         [int]($s | Measure-Object -Maximum).Maximum",
    )
    .ok()?;
    out.trim().parse::<f64>().ok().map(|v| v.min(100.0))
}

const CRITICAL: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "memory compression",
    "secure system",
    "msmpeng.exe",
    "audiodg.exe",
];

/// Anything critical, inside the Windows folder, or with a path we cannot see is off limits.
pub fn is_protected(pid: u32, name: &str, exe: Option<&Path>, windir: &str) -> bool {
    let Some(exe) = exe else { return true };
    let exe = exe.to_string_lossy().to_lowercase();
    pid <= 4
        || pid == std::process::id()
        || CRITICAL.contains(&name.to_lowercase().as_str())
        || exe.starts_with(&format!("{}\\", windir.to_lowercase()))
}

pub fn windir() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
}

const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Serialize)]
pub struct StartupApp {
    pub name: String,
    pub command: String,
    pub enabled: bool,
    pub machine: bool,
    /// Where Task Manager records on/off for this entry.
    pub approval: Target,
}

pub fn startup_value(enabled: bool) -> Value {
    let mut b = vec![0u8; 12];
    b[0] = if enabled { 2 } else { 3 };
    Value::Bytes(b)
}

pub fn startup_approval(hive: Hive, wow: bool, name: &str) -> Target {
    reg(
        hive,
        &format!(r"{APPROVED}\{}", if wow { "Run32" } else { "Run" }),
        name,
    )
}

/// Run-key entries. The Startup folder and scheduled tasks are not listed.
#[cfg(windows)]
pub fn startup_apps(sys: &dyn System) -> Result<Vec<StartupApp>> {
    use winreg::{enums::*, RegKey};
    let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let wow = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    let mut apps = Vec::new();
    for (hive, root, path, is_wow) in [
        (Hive::Hkcu, HKEY_CURRENT_USER, run, false),
        (Hive::Hklm, HKEY_LOCAL_MACHINE, run, false),
        (Hive::Hklm, HKEY_LOCAL_MACHINE, wow, true),
    ] {
        let Ok(key) = RegKey::predef(root).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY) else {
            continue;
        };
        for (name, value) in key.enum_values().flatten() {
            let approval = startup_approval(hive, is_wow, &name);
            let enabled = !matches!(sys.read(&approval)?, Value::Bytes(b) if b.first().is_some_and(|f| f & 1 == 1));
            apps.push(StartupApp {
                command: value.to_string(),
                machine: hive == Hive::Hklm,
                name,
                enabled,
                approval,
            });
        }
    }
    Ok(apps)
}

#[cfg(not(windows))]
pub fn startup_apps(_: &dyn System) -> Result<Vec<StartupApp>> {
    bail!("Startup apps are only available on Windows")
}

/// Largest Startup-folder file KONE will copy into its journal. Real shortcuts
/// are a few hundred bytes; anything bigger is listed but cannot be toggled.
pub const STARTUP_MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, Serialize)]
pub struct StartupFolderEntry {
    pub name: String,
    pub path: String,
    pub size: u64,
    /// In the all-users Startup folder, which needs administrator to change.
    pub machine: bool,
    /// False when the file is too large to back up into the journal.
    pub toggleable: bool,
}

/// The two Startup folders. Falls back to the standard locations when the
/// environment variables are missing (they exist on every Windows install).
pub fn startup_folder_dirs() -> (std::path::PathBuf, std::path::PathBuf) {
    let var = |k: &str, d: &str| std::path::PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
    (
        var("APPDATA", "").join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
        var("ProgramData", r"C:\ProgramData").join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
    )
}

/// Files in the given Startup folders that Windows will run at sign-in.
/// `desktop.ini` is Explorer bookkeeping, not a startup entry.
pub fn startup_folder_entries(user: &std::path::Path, common: &std::path::Path) -> Vec<StartupFolderEntry> {
    let mut out = Vec::new();
    for (dir, machine) in [(user, false), (common, true)] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if !kind.is_file() || name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            let size = meta.len();
            out.push(StartupFolderEntry {
                name,
                path: e.path().display().to_string(),
                size,
                machine,
                toggleable: size <= STARTUP_MAX_BYTES,
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

#[derive(Serialize, Default)]
pub struct TempReport {
    pub files: u64,
    pub bytes: u64,
    pub skipped: u64,
}

/// Counts, or with `delete` removes, files older than `min_age`. Never follows links or junctions.
/// The top-level folder must be readable: an unreadable folder is an error,
/// not a report of zero files. Per-entry problems (in use, unreadable
/// subfolders) are counted as `skipped` so they stay visible too.
pub fn clean_temp(dir: &Path, min_age: Duration, delete: bool) -> Result<TempReport> {
    scan_temp(dir, min_age, delete)
}

fn scan_temp(dir: &Path, min_age: Duration, delete: bool) -> Result<TempReport> {
    let entries = std::fs::read_dir(dir).with_context(|| format!("Cannot read {}", dir.display()))?;
    let mut r = TempReport::default();
    for e in entries {
        let Ok(e) = e else {
            r.skipped += 1;
            continue;
        };
        let Ok(kind) = e.file_type() else {
            r.skipped += 1;
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            match scan_temp(&e.path(), min_age, delete) {
                Ok(sub) => {
                    r.files += sub.files;
                    r.bytes += sub.bytes;
                    r.skipped += sub.skipped;
                }
                // An unreadable subfolder is counted, never swallowed.
                Err(_) => r.skipped += 1,
            }
            continue;
        }
        let Ok(meta) = e.metadata() else {
            r.skipped += 1;
            continue;
        };
        let old = meta
            .modified()
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_some_and(|a| a >= min_age);
        if !old {
            continue;
        }
        if delete && std::fs::remove_file(e.path()).is_err() {
            r.skipped += 1; // in use
        } else {
            r.files += 1;
            r.bytes += meta.len();
        }
    }
    Ok(r)
}

pub fn create_restore_point() -> Result<()> {
    // Windows allows one per 24 h and only warns about it, so treat the warning as failure.
    powershell("$WarningPreference='Stop'; Checkpoint-Computer -Description 'KONE' -RestorePointType MODIFY_SETTINGS")
        .map(drop)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sample {
    pub cpu_pct: Option<f64>,
    pub ram_pct: Option<f64>,
    pub gpu_pct: Option<f64>,
    pub ping_ms: Option<f64>,
    pub loss_pct: Option<f64>,
    pub avg_fps: Option<f64>,
    pub low_1pct_fps: Option<f64>,
    pub low_01pct_fps: Option<f64>,
    pub frame_ms: Option<f64>,
}

/// Frame statistics from a PresentMon CSV (column MsBetweenPresents or
/// FrameTime). A capture may hold several processes (game plus overlay);
/// only the busiest one is counted, and values that can only be artifacts —
/// stalls from an alt-tabbed or minimized window — are dropped before the
/// statistics are computed.
pub fn parse_presentmon(csv: &str) -> Result<Sample> {
    let mut lines = csv.lines();
    let header = lines.next().context("Empty file")?.trim_start_matches('\u{feff}');
    let cols: Vec<&str> = header.split(',').map(|h| h.trim().trim_matches('"')).collect();
    let find = |names: &[&str]| cols.iter().position(|h| names.contains(&h.to_lowercase().as_str()));
    let col = find(&["msbetweenpresents", "frametime"])
        .context("Not a PresentMon capture: no MsBetweenPresents or FrameTime column")?;
    let proc = find(&["processname", "application"]);
    let mut rows: Vec<(&str, f64)> = lines
        .filter_map(|l| {
            let fields: Vec<&str> = l.split(',').collect();
            let v: f64 = fields.get(col)?.trim().trim_matches('"').parse().ok()?;
            if !v.is_finite() || v <= 0.0 || v > 10_000.0 {
                return None;
            }
            let name = proc.and_then(|p| fields.get(p)).map(|s| s.trim().trim_matches('"'));
            Some((name.unwrap_or_default(), v))
        })
        .collect();
    if proc.is_some() {
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for (p, _) in &rows {
            match counts.iter_mut().find(|c| c.0 == *p) {
                Some(c) => c.1 += 1,
                None => counts.push((*p, 1)),
            }
        }
        if let Some(top) = counts.iter().max_by_key(|c| c.1).map(|c| c.0) {
            rows.retain(|(p, _)| *p == top);
        }
    }
    let mut ms: Vec<f64> = rows.into_iter().map(|(_, v)| v).collect();
    if ms.len() < 100 {
        bail!("Need at least 100 frames, found {}", ms.len());
    }
    let avg = ms.iter().sum::<f64>() / ms.len() as f64;
    ms.sort_by(|a, b| b.total_cmp(a));
    // "1% low" = FPS of the average of the slowest 1% of frames.
    let low = |share: f64| {
        let n = ((ms.len() as f64 * share).ceil() as usize).max(1);
        1000.0 / (ms[..n].iter().sum::<f64>() / n as f64)
    };
    Ok(Sample {
        avg_fps: Some(1000.0 / avg),
        low_1pct_fps: Some(low(0.01)),
        low_01pct_fps: Some(low(0.001)),
        frame_ms: Some(avg),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_system_processes() {
        let w = r"C:\Windows";
        let game = Path::new(r"D:\Games\game.exe");
        assert!(!is_protected(900, "game.exe", Some(game), w));
        assert!(is_protected(900, "lsass.exe", Some(game), w));
        assert!(is_protected(
            900,
            "x.exe",
            Some(Path::new(r"c:\windows\System32\x.exe")),
            w
        ));
        assert!(is_protected(900, "x.exe", None, w));
        assert!(is_protected(4, "game.exe", Some(game), w));
    }

    #[test]
    fn temp_cleaning_keeps_new_files_and_ignores_links() {
        let root = std::env::temp_dir().join(format!("kone-test-{}", std::process::id()));
        let (temp, outside) = (root.join("temp"), root.join("outside"));
        std::fs::create_dir_all(temp.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(temp.join("sub/a"), "1234").unwrap();
        std::fs::write(outside.join("keep"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, temp.join("link")).unwrap();
        assert_eq!(clean_temp(&temp, Duration::from_secs(3600), true).unwrap().files, 0);
        let r = clean_temp(&temp, Duration::ZERO, true).unwrap();
        assert_eq!((r.files, r.bytes), (1, 4));
        assert!(outside.join("keep").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unreadable_temp_folder_is_an_error_not_zero_files() {
        let missing = std::env::temp_dir().join(format!("kone-missing-{}", std::process::id()));
        assert!(clean_temp(&missing, Duration::ZERO, false).is_err());
    }

    #[test]
    fn startup_folder_listing_ignores_desktop_ini_and_flags_large_files() {
        let root = std::env::temp_dir().join(format!("kone-startup-{}", std::process::id()));
        let (user, common) = (root.join("user"), root.join("common"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&common).unwrap();
        std::fs::write(user.join("game.lnk"), b"lnk").unwrap();
        std::fs::write(user.join("desktop.ini"), b"x").unwrap();
        std::fs::write(common.join("Updater.url"), b"http://x").unwrap();
        std::fs::write(user.join("big.exe"), vec![0u8; STARTUP_MAX_BYTES as usize + 1]).unwrap();
        let entries = startup_folder_entries(&user, &common);
        assert_eq!(entries.len(), 3, "{entries:?}");
        let get = |n: &str| entries.iter().find(|e| e.name == n).unwrap();
        assert!(get("game.lnk").toggleable);
        assert!(!get("game.lnk").machine);
        assert!(get("Updater.url").machine);
        assert!(!get("big.exe").toggleable);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn presentmon_csv() {
        let mut csv = String::from("Application,MsBetweenPresents\n");
        for i in 0..1000 {
            csv += &format!("g.exe,{}\n", if i < 10 { 50.0 } else { 10.0 });
        }
        let s = parse_presentmon(&csv).unwrap();
        assert!((s.avg_fps.unwrap() - 96.15).abs() < 0.1);
        assert!((s.low_1pct_fps.unwrap() - 20.0).abs() < 0.01);
        assert!(parse_presentmon("a,b\n1,2").is_err());
    }

    #[test]
    fn presentmon_counts_only_the_busiest_process() {
        let mut csv = String::from("Application,MsBetweenPresents\n");
        for _ in 0..200 {
            csv += "game.exe,10\n";
        }
        for _ in 0..50 {
            csv += "overlay.exe,50\n";
        }
        let s = parse_presentmon(&csv).unwrap();
        assert!((s.avg_fps.unwrap() - 100.0).abs() < 0.1, "{s:?}");
    }

    #[test]
    fn presentmon_drops_stall_artifacts() {
        let mut csv = String::from("Application,MsBetweenPresents\n");
        for _ in 0..150 {
            csv += "g.exe,10\n";
        }
        csv += "g.exe,99999\n"; // an alt-tabbed window, not a frame
        let s = parse_presentmon(&csv).unwrap();
        assert!((s.avg_fps.unwrap() - 100.0).abs() < 0.1, "{s:?}");
    }
}
