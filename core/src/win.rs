//! Real Windows access: registry, powercfg, DNS.
use crate::engine::{Hive, System, Target, Value};
use crate::net::parse_dns_list;
use crate::system::{powershell, run};
use anyhow::{anyhow, bail, Context, Result};
use std::io::ErrorKind::NotFound;
use winreg::{enums::*, RegKey, RegValue};

pub struct Windows;

fn root(hive: Hive) -> RegKey {
    RegKey::predef(match hive {
        Hive::Hkcu => HKEY_CURRENT_USER,
        Hive::Hklm => HKEY_LOCAL_MACHINE,
    })
}

pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

fn read_reg(hive: Hive, path: &str, name: &str) -> Result<Value> {
    let key = match root(hive).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY) {
        Ok(k) => k,
        Err(e) if e.kind() == NotFound => return Ok(Value::Absent),
        Err(e) => return Err(e.into()),
    };
    let raw = match key.get_raw_value(name) {
        Ok(v) => v,
        Err(e) if e.kind() == NotFound => return Ok(Value::Absent),
        Err(e) => return Err(e.into()),
    };
    Ok(match raw.vtype {
        REG_DWORD => Value::Dword(u32::from_le_bytes(
            raw.bytes.as_slice().try_into().context("bad DWORD")?,
        )),
        REG_SZ => Value::Str(key.get_value(name)?),
        REG_BINARY => Value::Bytes(raw.bytes.to_vec()),
        // Refuse what we cannot restore byte for byte.
        other => bail!("{path}\\{name} has unsupported type {other:?}"),
    })
}

fn write_reg(hive: Hive, path: &str, name: &str, value: &Value) -> Result<()> {
    let root = root(hive);
    if *value == Value::Absent {
        return match root
            .open_subkey_with_flags(path, KEY_SET_VALUE | KEY_WOW64_64KEY)
            .and_then(|k| k.delete_value(name))
        {
            Err(e) if e.kind() != NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    let (key, _) = root.create_subkey_with_flags(path, KEY_SET_VALUE | KEY_WOW64_64KEY)?;
    match value {
        Value::Dword(d) => key.set_value(name, d)?,
        Value::Str(s) => key.set_value(name, s)?,
        Value::Bytes(b) => key.set_raw_value(
            name,
            &RegValue {
                bytes: b.clone(),
                vtype: REG_BINARY,
            },
        )?,
        Value::Absent => unreachable!(),
    }
    Ok(())
}

/// Tells the running session about new mouse settings; otherwise they wait for sign-out.
fn refresh_mouse() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETMOUSE};
    let get = |n| match read_reg(Hive::Hkcu, r"Control Panel\Mouse", n) {
        Ok(Value::Str(s)) => s.parse::<i32>().ok(),
        _ => None,
    };
    if let (Some(t1), Some(t2), Some(speed)) = (get("MouseThreshold1"), get("MouseThreshold2"), get("MouseSpeed")) {
        let mut params = [t1, t2, speed];
        unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, params.as_mut_ptr().cast(), SPIF_SENDCHANGE) };
    }
}

fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn guid(s: &str) -> Result<&str> {
    let s = s.trim_matches(['{', '}']);
    if !is_guid(s) {
        bail!("Not a GUID: {s}");
    }
    Ok(s)
}

impl System for Windows {
    fn build(&self) -> u32 {
        sysinfo::System::kernel_version()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    fn read(&self, target: &Target) -> Result<Value> {
        match target {
            Target::Reg { hive, path, name } => read_reg(*hive, path, name),
            Target::PowerPlan => {
                let out = run("powercfg", &["/getactivescheme"])?;
                let id = out
                    .split_whitespace()
                    .find(|w| is_guid(w))
                    .ok_or_else(|| anyhow!("No active power plan"))?;
                Ok(Value::Str(id.to_lowercase()))
            }
            Target::PowerSetting { scheme, sub, setting } => {
                let out = run("powercfg", &["/query", guid(scheme)?, guid(sub)?, guid(setting)?])?;
                // Labels are localized; the last two hex numbers are always AC then DC.
                let hex: Vec<u32> = out
                    .split_whitespace()
                    .filter_map(|w| u32::from_str_radix(w.strip_prefix("0x")?, 16).ok())
                    .collect();
                let ac = hex
                    .len()
                    .checked_sub(2)
                    .map(|i| hex[i])
                    .ok_or_else(|| anyhow!("Power setting not available"))?;
                Ok(Value::Dword(ac))
            }
            Target::Dns { guid: g } => {
                let path = format!(
                    r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{{{}}}",
                    guid(g)?
                );
                Ok(match read_reg(Hive::Hklm, &path, "NameServer")? {
                    Value::Str(s) => Value::Str(parse_dns_list(&s)?.join(",")),
                    _ => Value::Str(String::new()),
                })
            }
            Target::File { path } => match std::fs::read(path) {
                Ok(bytes) => Ok(Value::Bytes(bytes)),
                Err(e) if e.kind() == NotFound => Ok(Value::Absent),
                Err(e) => Err(e.into()),
            },
        }
    }

    fn write(&self, target: &Target, value: &Value) -> Result<()> {
        match (target, value) {
            (Target::Reg { hive, path, name }, v) => {
                write_reg(*hive, path, name, v)?;
                if path == r"Control Panel\Mouse" {
                    refresh_mouse();
                }
            }
            (Target::PowerPlan, Value::Str(id)) => {
                run("powercfg", &["/setactive", guid(id)?])?;
            }
            (Target::PowerSetting { scheme, sub, setting }, Value::Dword(v)) => {
                run(
                    "powercfg",
                    &[
                        "/setacvalueindex",
                        guid(scheme)?,
                        guid(sub)?,
                        guid(setting)?,
                        &v.to_string(),
                    ],
                )?;
                // Re-activating makes a change to the current plan take effect.
                if self.read(&Target::PowerPlan)? == Value::Str(scheme.clone()) {
                    run("powercfg", &["/setactive", guid(scheme)?])?;
                }
            }
            (Target::Dns { guid: g }, Value::Str(list)) => {
                let servers = parse_dns_list(list)?;
                let action = if servers.is_empty() {
                    "-ResetServerAddresses".to_string()
                } else {
                    format!("-ServerAddresses '{}'", servers.join("','"))
                };
                powershell(&format!(
                    "$a = Get-NetAdapter | Where-Object InterfaceGuid -eq '{{{}}}'; if (-not $a) {{ throw 'Adapter not found' }}; \
                     Set-DnsClientServerAddress -InterfaceIndex $a.ifIndex {action}",
                    guid(g)?.to_uppercase()
                ))?;
            }
            (Target::File { path }, value) => match value {
                Value::Bytes(bytes) => std::fs::write(path, bytes)?,
                Value::Absent => match std::fs::remove_file(path) {
                    Err(e) if e.kind() != NotFound => return Err(e.into()),
                    _ => {}
                },
                _ => bail!("Value does not fit this setting"),
            },
            _ => bail!("Value does not fit this setting"),
        }
        Ok(())
    }
}
