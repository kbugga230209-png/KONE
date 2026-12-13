//! Every change KONE makes goes through here: read, back up, write, verify, undo.
use crate::system::{startup_folder_dirs, STARTUP_MAX_BYTES};
use anyhow::{anyhow, bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    /// The setting does not exist. Restoring this deletes it.
    Absent,
    Dword(u32),
    Str(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Hive {
    Hkcu,
    Hklm,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Reg {
        hive: Hive,
        path: String,
        name: String,
    },
    /// Active power plan GUID.
    PowerPlan,
    /// AC value of one power setting inside one plan.
    PowerSetting {
        scheme: String,
        sub: String,
        setting: String,
    },
    /// IPv4 DNS servers of an adapter, comma separated. Empty means automatic (DHCP).
    Dns {
        guid: String,
    },
    /// A file KONE may remove (for example a Startup-folder shortcut).
    /// Reading returns its bytes; restoring `Value::Absent` deletes it.
    File {
        path: String,
    },
}

pub fn reg(hive: Hive, path: &str, name: &str) -> Target {
    Target::Reg {
        hive,
        path: path.into(),
        name: name.into(),
    }
}

pub trait System {
    fn build(&self) -> u32;
    fn read(&self, target: &Target) -> Result<Value>;
    fn write(&self, target: &Target, value: &Value) -> Result<()>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub target: Target,
    pub before: Value,
    pub after: Value,
}

#[derive(Debug, Serialize)]
pub struct Operation {
    pub id: i64,
    pub at: i64,
    pub key: String,
    pub title: String,
    /// pending | applied | reverted | failed | restore_failed
    pub status: String,
    pub changes: Vec<Change>,
}

pub struct Journal(pub Connection);

impl Journal {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(c: Connection) -> Result<Self> {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS ops(id INTEGER PRIMARY KEY, at INTEGER NOT NULL DEFAULT (unixepoch()),
                key TEXT NOT NULL, title TEXT NOT NULL, status TEXT NOT NULL, changes TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS log(id INTEGER PRIMARY KEY, at INTEGER NOT NULL DEFAULT (unixepoch()), message TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS bench(id INTEGER PRIMARY KEY, at INTEGER NOT NULL DEFAULT (unixepoch()),
                label TEXT NOT NULL, data TEXT NOT NULL);",
        )?;
        Ok(Self(c))
    }

    pub fn log(&self, message: &str) -> Result<()> {
        self.0.execute("INSERT INTO log(message) VALUES(?1)", [message])?;
        Ok(())
    }

    pub fn logs(&self) -> Result<Vec<(i64, String)>> {
        let mut q = self
            .0
            .prepare("SELECT at, message FROM log ORDER BY id DESC LIMIT 500")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0
            .execute("INSERT OR REPLACE INTO kv VALUES(?1,?2)", [key, value])?;
        Ok(())
    }

    /// Newest first.
    pub fn operations(&self) -> Result<Vec<Operation>> {
        let mut q = self
            .0
            .prepare("SELECT id, at, key, title, status, changes FROM ops ORDER BY id DESC")?;
        let rows = q.query_map([], |r| {
            let json: String = r.get(5)?;
            let changes = serde_json::from_str(&json)
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e)))?;
            Ok(Operation {
                id: r.get(0)?,
                at: r.get(1)?,
                key: r.get(2)?,
                title: r.get(3)?,
                status: r.get(4)?,
                changes,
            })
        })?;
        let mut ops: Vec<Operation> = rows.collect::<rusqlite::Result<_>>()?;
        // A row whose targets are not on the allowlist was forged: leave it
        // out entirely, so it is never listed, never shown and never undone.
        // write_verified would refuse it anyway; this keeps the UI honest too.
        ops.retain(|o| {
            o.changes
                .iter()
                .all(|c| validate(&c.target, &c.before).is_ok() && validate(&c.target, &c.after).is_ok())
        });
        Ok(ops)
    }

    fn status(&self, id: i64, status: &str) -> Result<()> {
        self.0
            .execute("UPDATE ops SET status=?1 WHERE id=?2", params![status, id])?;
        Ok(())
    }

    /// Returns None when everything was already in the wanted state.
    pub fn apply(&self, sys: &dyn System, key: &str, title: &str, wanted: Vec<(Target, Value)>) -> Result<Option<i64>> {
        let mut changes = Vec::new();
        // Read everything before writing anything: an unreadable setting cannot be backed up.
        for (target, after) in wanted {
            let before = sys.read(&target)?;
            if before != after {
                changes.push(Change { target, before, after });
            }
        }
        if changes.is_empty() {
            return Ok(None);
        }
        // The backup is committed before the first write, so a crash stays recoverable.
        self.0.execute(
            "INSERT INTO ops(key, title, status, changes) VALUES(?1, ?2, 'pending', ?3)",
            params![key, title, serde_json::to_string(&changes)?],
        )?;
        let id = self.0.last_insert_rowid();
        for c in &changes {
            if let Err(e) = write_verified(sys, &c.target, &c.after) {
                match restore(sys, &changes) {
                    Ok(()) => self.status(id, "failed")?,
                    Err(_) => self.status(id, "restore_failed")?,
                }
                self.log(&format!("Failed: {title}: {e}"))?;
                return Err(anyhow!("{title}: {e}"));
            }
        }
        self.status(id, "applied")?;
        self.log(&format!("Applied: {title}"))?;
        Ok(Some(id))
    }

    pub fn rollback(&self, sys: &dyn System, id: i64) -> Result<()> {
        let ops = self.operations()?;
        let op = ops
            .iter()
            .find(|o| o.id == id)
            .ok_or_else(|| anyhow!("No such operation"))?;
        if !active(&op.status) {
            bail!("Nothing to undo");
        }
        // Undoing out of order would overwrite a newer change and later bring the old one back.
        if let Some(newer) = ops.iter().find(|n| {
            n.id > id
                && active(&n.status)
                && n.changes
                    .iter()
                    .any(|a| op.changes.iter().any(|b| a.target == b.target))
        }) {
            bail!("Undo the newer change \"{}\" first", newer.title);
        }
        if let Err(e) = restore(sys, &op.changes) {
            self.log(&format!("Undo failed: {}: {e}", op.title))?;
            return Err(e);
        }
        self.status(id, "reverted")?;
        self.log(&format!("Reverted: {}", op.title))
    }

    /// Newest first. Keeps going past errors and returns them.
    pub fn rollback_all(&self, sys: &dyn System) -> Result<Vec<String>> {
        let mut errors = Vec::new();
        for op in self.operations()?.into_iter().filter(|o| active(&o.status)) {
            if let Err(e) = self.rollback(sys, op.id) {
                errors.push(format!("{}: {e}", op.title));
            }
        }
        Ok(errors)
    }
}

/// Operations that may still have changes on the system.
pub fn active(status: &str) -> bool {
    matches!(status, "applied" | "pending" | "restore_failed")
}

/// The journal is a plain file in the user's AppData, so every row is
/// untrusted input: anything running as that user can edit it while KONE
/// holds administrator rights. Before any write — applying or undoing — the
/// target must be one KONE itself produces. This is what stops a tampered
/// row from steering an elevated process at arbitrary registry keys or
/// files; extend this table deliberately when a new write is added.
pub fn validate(target: &Target, value: &Value) -> Result<()> {
    match target {
        Target::Reg { hive, path, name } => {
            if !reg_allowed(*hive, path, name, value) {
                bail!("registry target is not on KONE's allowlist: {hive:?} {path} {name}");
            }
        }
        Target::File { path } => {
            if !matches!(value, Value::Bytes(_) | Value::Absent) {
                bail!("a file change holds bytes or nothing");
            }
            if let Value::Bytes(b) = value {
                if b.len() as u64 > STARTUP_MAX_BYTES {
                    bail!("file backup larger than {STARTUP_MAX_BYTES} bytes");
                }
            }
            if !inside_startup(path) {
                bail!("file target is outside the Startup folders: {path}");
            }
        }
        // Absent is allowed everywhere: restoring "this setting did not
        // exist" deletes it. The Windows writer still refuses kinds a
        // target cannot hold, so this only widens what undo may attempt.
        Target::Dns { guid } => {
            if !is_guid(guid.trim_matches(['{', '}'])) {
                bail!("not a GUID: {guid}");
            }
            if !matches!(value, Value::Str(_) | Value::Absent) {
                bail!("DNS servers are a string");
            }
        }
        Target::PowerPlan => match value {
            Value::Str(id) if is_guid(id.trim_matches(['{', '}'])) => {}
            Value::Absent => {}
            _ => bail!("a power plan id is a GUID"),
        },
        Target::PowerSetting { scheme, sub, setting } => {
            for guid in [scheme, sub, setting] {
                if !is_guid(guid.trim_matches(['{', '}'])) {
                    bail!("not a GUID: {guid}");
                }
            }
            if !matches!(value, Value::Dword(_) | Value::Absent) {
                bail!("a power setting value is a number");
            }
        }
    }
    Ok(())
}

/// Every (hive, key, value) triple KONE ever writes: the tweak catalog, the
/// per-app GPU preference and the startup approved flags. Value kinds are
/// part of the rule so a forged row cannot change the type either.
fn reg_allowed(hive: Hive, path: &str, name: &str, value: &Value) -> bool {
    let p = path.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    let dword = matches!(value, Value::Dword(_) | Value::Absent);
    let string = matches!(value, Value::Str(_) | Value::Absent);
    // StartupApproved flags are 12-byte records; 16 leaves room for what
    // Windows itself stores without letting a forged row carry a payload.
    let flag = match value {
        Value::Absent => true,
        Value::Bytes(b) => b.len() <= 16,
        _ => false,
    };
    let is = |wanted: &str| n == wanted;
    match p.as_str() {
        r"software\microsoft\gamebar" => hive == Hive::Hkcu && dword && is("autogamemodeenabled"),
        r"system\gameconfigstore" => hive == Hive::Hkcu && dword && is("gamedvr_enabled"),
        r"software\microsoft\windows\currentversion\gamedvr" => hive == Hive::Hkcu && dword && is("appcaptureenabled"),
        r"system\currentcontrolset\control\graphicsdrivers" => hive == Hive::Hklm && dword && is("hwschmode"),
        r"control panel\mouse" => {
            hive == Hive::Hkcu && string && matches!(n.as_str(), "mousespeed" | "mousethreshold1" | "mousethreshold2")
        }
        r"control panel\accessibility\stickykeys" => hive == Hive::Hkcu && string && is("flags"),
        r"software\microsoft\windows\currentversion\themes\personalize" => {
            hive == Hive::Hkcu && dword && is("enabletransparency")
        }
        r"software\microsoft\windows\currentversion\backgroundaccessapplications" => {
            hive == Hive::Hkcu && dword && is("globaluserdisabled")
        }
        r"software\policies\microsoft\windows\deliveryoptimization" => {
            hive == Hive::Hklm && dword && is("dodownloadmode")
        }
        r"system\currentcontrolset\services\sysmain" => hive == Hive::Hklm && dword && is("start"),
        r"software\microsoft\directx\usergpupreferences" => hive == Hive::Hkcu && string && is_exe_path(name),
        r"software\microsoft\windows\currentversion\explorer\startupapproved\run" => {
            (hive == Hive::Hkcu || hive == Hive::Hklm) && flag
        }
        r"software\microsoft\windows\currentversion\explorer\startupapproved\run32" => hive == Hive::Hklm && flag,
        _ => false,
    }
}

fn is_exe_path(s: &str) -> bool {
    let p = Path::new(s);
    p.is_absolute() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Lexically resolves `.` and `..`; returns None when the path climbs above
/// its own root, which no legitimate Startup-folder path ever does.
fn normalize(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => out.push(c.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None; // climbed above the root: not a real path
                }
            }
            Component::Normal(n) => out.push(n),
        }
    }
    Some(out)
}

fn starts_with_ci(path: &Path, root: &Path) -> bool {
    let mut a = path.components();
    let mut b = root.components();
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            // The path ended before the root did: it is an ancestor of the
            // Startup folder, not inside it.
            (None, Some(_)) => return false,
            (Some(_), None) => return true,
            (Some(x), Some(y)) => {
                if !x
                    .as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&y.as_os_str().to_string_lossy())
                {
                    return false;
                }
            }
        }
    }
}

/// File targets may only ever point inside the two Startup folders.
fn inside_startup(path: &str) -> bool {
    let Some(p) = normalize(Path::new(path)) else {
        return false;
    };
    let (user, common) = startup_folder_dirs();
    [user, common].iter().any(|root| {
        // An empty root (no APPDATA on this machine) must not match everything.
        root.is_absolute() && normalize(root).is_some_and(|r| starts_with_ci(&p, &r))
    })
}

fn write_verified(sys: &dyn System, target: &Target, value: &Value) -> Result<()> {
    validate(target, value)?;
    sys.write(target, value)?;
    let got = sys.read(target)?;
    if got != *value {
        bail!("verification failed: wrote {value:?}, read {got:?}");
    }
    Ok(())
}

fn restore(sys: &dyn System, changes: &[Change]) -> Result<()> {
    let mut first_error = None;
    for c in changes.iter().rev() {
        // Skip untouched settings: a failed apply must not need rights for writes that never happened.
        if sys.read(&c.target).ok().as_ref() == Some(&c.before) {
            continue;
        }
        if let Err(e) = write_verified(sys, &c.target, &c.before) {
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Fake {
        pub values: RefCell<Vec<(Target, Value)>>,
        pub fail_on: Option<Target>,
    }

    impl System for Fake {
        fn build(&self) -> u32 {
            22631
        }
        fn read(&self, t: &Target) -> Result<Value> {
            Ok(self
                .values
                .borrow()
                .iter()
                .find(|v| v.0 == *t)
                .map_or(Value::Absent, |v| v.1.clone()))
        }
        fn write(&self, t: &Target, value: &Value) -> Result<()> {
            if self.fail_on.as_ref() == Some(t) {
                bail!("access denied");
            }
            let mut v = self.values.borrow_mut();
            v.retain(|x| x.0 != *t);
            if *value != Value::Absent {
                v.push((t.clone(), value.clone()));
            }
            Ok(())
        }
    }

    /// Points at one of the three registry values the Fake tests toggle; the
    /// journal validates targets, so fixtures must use real KONE targets too.
    fn t(n: &str) -> Target {
        let (path, name) = match n {
            "a" => (r"Software\Microsoft\GameBar", "AutoGameModeEnabled"),
            "b" => (r"System\GameConfigStore", "GameDVR_Enabled"),
            _ => (
                r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
                "AppCaptureEnabled",
            ),
        };
        reg(Hive::Hkcu, path, name)
    }

    #[test]
    fn apply_then_rollback_restores_exactly() {
        let (sys, j) = (Fake::default(), Journal::memory().unwrap());
        sys.write(&t("a"), &Value::Dword(7)).unwrap();
        let id = j
            .apply(
                &sys,
                "x",
                "X",
                vec![(t("a"), Value::Dword(1)), (t("b"), Value::Dword(2))],
            )
            .unwrap()
            .unwrap();
        assert_eq!(sys.read(&t("b")).unwrap(), Value::Dword(2));
        j.rollback(&sys, id).unwrap();
        assert_eq!(sys.read(&t("a")).unwrap(), Value::Dword(7));
        assert_eq!(sys.read(&t("b")).unwrap(), Value::Absent);
        assert!(j.rollback(&sys, id).is_err());
    }

    #[test]
    fn failed_apply_undoes_partial_writes() {
        let sys = Fake {
            fail_on: Some(t("b")),
            ..Default::default()
        };
        let j = Journal::memory().unwrap();
        assert!(j
            .apply(
                &sys,
                "x",
                "X",
                vec![(t("a"), Value::Dword(1)), (t("b"), Value::Dword(1))]
            )
            .is_err());
        assert_eq!(sys.read(&t("a")).unwrap(), Value::Absent);
        assert_eq!(j.operations().unwrap()[0].status, "failed");
    }

    #[test]
    fn older_change_cannot_be_undone_before_newer_one() {
        let (sys, j) = (Fake::default(), Journal::memory().unwrap());
        let a = j
            .apply(&sys, "a", "A", vec![(t("v"), Value::Dword(1))])
            .unwrap()
            .unwrap();
        j.apply(&sys, "b", "B", vec![(t("v"), Value::Dword(2))]).unwrap();
        assert!(j.rollback(&sys, a).is_err());
        assert!(j.rollback_all(&sys).unwrap().is_empty());
        assert_eq!(sys.read(&t("v")).unwrap(), Value::Absent);
    }

    #[test]
    fn interrupted_operation_is_recoverable() {
        let (sys, j) = (Fake::default(), Journal::memory().unwrap());
        let id = j
            .apply(&sys, "x", "X", vec![(t("a"), Value::Dword(1))])
            .unwrap()
            .unwrap();
        j.status(id, "pending").unwrap(); // as if the app died mid-apply
        j.rollback(&sys, id).unwrap();
        assert_eq!(sys.read(&t("a")).unwrap(), Value::Absent);
    }

    #[test]
    fn already_applied_records_nothing() {
        let (sys, j) = (Fake::default(), Journal::memory().unwrap());
        assert!(j
            .apply(&sys, "x", "X", vec![(t("a"), Value::Absent)])
            .unwrap()
            .is_none());
        assert!(j.operations().unwrap().is_empty());
    }

    #[test]
    fn forged_targets_are_refused_before_any_write() {
        let (sys, j) = (Fake::default(), Journal::memory().unwrap());
        let id = j
            .apply(&sys, "x", "X", vec![(t("a"), Value::Dword(1))])
            .unwrap()
            .unwrap();
        // What an attacker would plant in the database file: a well-formed
        // row that points an elevated undo at an arbitrary key.
        let forged = vec![Change {
            target: reg(
                Hive::Hklm,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon",
                "Shell",
            ),
            before: Value::Str("explorer.exe".into()),
            after: Value::Str(r"C:\evil\payload.exe".into()),
        }];
        assert!(validate(&forged[0].target, &forged[0].after).is_err());
        assert!(write_verified(&sys, &forged[0].target, &forged[0].after).is_err());
        let json = serde_json::to_string(&forged).unwrap();
        j.0.execute("UPDATE ops SET changes=?1 WHERE id=?2", params![json, id])
            .unwrap();
        // The forged row never surfaces, so it is never listed and never
        // undone; nothing was written for it either way.
        assert!(j.operations().unwrap().is_empty());
        assert!(j.rollback(&sys, id).is_err());
        assert!(!sys.values.borrow().iter().any(|(t, _)| match t {
            Target::Reg { path, .. } => path.contains("Winlogon"),
            _ => false,
        }));
    }

    #[test]
    fn registry_writes_are_allowlisted() {
        let ok = [
            (
                Hive::Hklm,
                r"SYSTEM\CurrentControlSet\Services\SysMain",
                "Start",
                Value::Dword(3),
            ),
            (Hive::Hkcu, r"Control Panel\Mouse", "MouseSpeed", Value::Str("0".into())),
        ];
        for (h, p, n, v) in ok {
            assert!(validate(&reg(h, p, n), &v).is_ok(), "{p} {n}");
        }
        let bad = [
            // Keys KONE never writes.
            (
                Hive::Hklm,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon",
                "Shell",
                Value::Str("x".into()),
            ),
            (
                Hive::Hkcu,
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                "evil",
                Value::Str("x".into()),
            ),
            (
                Hive::Hklm,
                r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters",
                "Start",
                Value::Dword(4),
            ),
            // Right key, wrong value name or kind.
            (
                Hive::Hkcu,
                r"Control Panel\Mouse",
                "MouseThreshold9",
                Value::Str("0".into()),
            ),
            (Hive::Hkcu, r"Control Panel\Mouse", "MouseSpeed", Value::Bytes(vec![1])),
            (
                Hive::Hklm,
                r"SYSTEM\CurrentControlSet\Services\SysMain",
                "Start",
                Value::Str("3".into()),
            ),
        ];
        for (h, p, n, v) in bad {
            assert!(validate(&reg(h, p, n), &v).is_err(), "{p} {n}");
        }
    }

    #[test]
    fn file_targets_stay_in_the_startup_folders() {
        let escape = Target::File {
            path: std::env::temp_dir().join("kone-escape.lnk").display().to_string(),
        };
        assert!(validate(&escape, &Value::Bytes(b"lnk".to_vec())).is_err());
        assert!(validate(&escape, &Value::Absent).is_err());

        let (user, _) = startup_folder_dirs();
        assert!(user.is_absolute(), "APPDATA must be set for this test");
        let inside = Target::File {
            path: user.join("kone-test.lnk").display().to_string(),
        };
        assert!(validate(&inside, &Value::Bytes(vec![0; 16])).is_ok());
        assert!(validate(&inside, &Value::Dword(1)).is_err());
        assert!(validate(&inside, &Value::Bytes(vec![0; STARTUP_MAX_BYTES as usize + 1])).is_err());
        // ".." cannot climb out of the folder either.
        let climb = Target::File {
            path: user.join(r"..\..\kone-escape.lnk").display().to_string(),
        };
        assert!(validate(&climb, &Value::Bytes(b"lnk".to_vec())).is_err());
    }
}
