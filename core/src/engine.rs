//! Every change KONE makes goes through here: read, back up, write, verify, undo.
use anyhow::{anyhow, bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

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
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

fn write_verified(sys: &dyn System, target: &Target, value: &Value) -> Result<()> {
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

    fn t(n: &str) -> Target {
        reg(Hive::Hkcu, "k", n)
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
}
