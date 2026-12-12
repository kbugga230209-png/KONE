//! The optimization catalog and presets. Add a tweak only with a reason a user can read.
use crate::engine::{reg, Hive::*, System, Target, Value};
use anyhow::{bail, Result};
use serde::Serialize;

pub const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const USB_SUB: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const USB_SUSPEND: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";

#[derive(Serialize)]
pub struct Tweak {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub admin: bool,
    pub reboot: bool,
    #[serde(skip)]
    builds: (u32, u32),
}

const ANY: (u32, u32) = (10240, u32::MAX);

macro_rules! tweak {
    ($id:literal, $cat:literal, $title:literal, $desc:literal, $admin:expr, $reboot:expr, $builds:expr) => {
        Tweak {
            id: $id,
            category: $cat,
            title: $title,
            description: $desc,
            admin: $admin,
            reboot: $reboot,
            builds: $builds,
        }
    };
}

pub const TWEAKS: &[Tweak] = &[
    tweak!("game_mode", "Gaming", "Turn on Game Mode", "Windows gives the foreground game priority and holds back driver installs while you play.", false, false, ANY),
    tweak!("game_dvr", "Gaming", "Turn off background recording", "Stops Xbox Game Bar capture. Frees some GPU and disk work. You lose clip recording.", false, false, ANY),
    tweak!("hags", "Graphics", "Hardware-accelerated GPU scheduling", "Lets the GPU manage its own queue. Needs a supported GPU and driver. Results differ per game, so measure it.", true, true, (19041, u32::MAX)),
    tweak!("power_plan", "Power", "High performance power plan", "Keeps the CPU from downclocking as eagerly. Uses more power and heat; costly on battery.", false, false, ANY),
    tweak!("usb_suspend", "Input", "Turn off USB selective suspend", "Stops Windows powering down idle USB devices while plugged in. Helps only if a mouse or keyboard drops out or wakes slowly.", false, false, ANY),
    tweak!("mouse_accel", "Input", "Turn off mouse acceleration", "Pointer distance follows hand distance, not hand speed.", false, false, ANY),
    tweak!("sticky_keys", "Input", "No Sticky Keys popup", "Stops five Shift presses opening the Sticky Keys prompt mid-game. Takes effect after sign-in.", false, false, ANY),
    tweak!("transparency", "Appearance", "Turn off transparency", "Small GPU saving on weak graphics.", false, false, ANY),
    tweak!("background_apps", "Background", "Stop Store apps running in background", "Windows 10 only. Mail and similar apps stop updating until opened.", false, false, (10240, 21999)),
    tweak!("delivery_opt", "Network", "No peer-to-peer update uploads", "Windows Update still works; it just does not upload to other PCs.", true, false, ANY),
    tweak!("sysmain", "Services", "Set SysMain to manual", "Only for PCs that show constant disk use from SysMain. Apps may open slower.", true, true, ANY),
];

pub fn find(id: &str) -> Option<&'static Tweak> {
    TWEAKS.iter().find(|t| t.id == id)
}

impl Tweak {
    /// The exact writes this tweak makes, or why this PC cannot take it.
    pub fn changes(&self, sys: &dyn System) -> Result<Vec<(Target, Value)>> {
        let build = sys.build();
        if build < self.builds.0 || build > self.builds.1 {
            bail!("Not supported on Windows build {build}");
        }
        let d = Value::Dword;
        let s = |v: &str| Value::Str(v.into());
        let explorer = r"Software\Microsoft\Windows\CurrentVersion";
        Ok(match self.id {
            "game_mode" => vec![(reg(Hkcu, r"Software\Microsoft\GameBar", "AutoGameModeEnabled"), d(1))],
            "game_dvr" => vec![
                (reg(Hkcu, r"System\GameConfigStore", "GameDVR_Enabled"), d(0)),
                (reg(Hkcu, &format!(r"{explorer}\GameDVR"), "AppCaptureEnabled"), d(0)),
            ],
            "hags" => vec![(
                reg(Hklm, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode"),
                d(2),
            )],
            "power_plan" => {
                let target = Target::PowerPlan;
                // Reading the plan's own USB setting fails when the plan does not exist.
                sys.read(&Target::PowerSetting {
                    scheme: HIGH_PERFORMANCE.into(),
                    sub: USB_SUB.into(),
                    setting: USB_SUSPEND.into(),
                })
                .map_err(|_| anyhow::anyhow!("This PC has no High performance plan"))?;
                vec![(target, s(HIGH_PERFORMANCE))]
            }
            "usb_suspend" => {
                let Value::Str(scheme) = sys.read(&Target::PowerPlan)? else {
                    bail!("No active power plan")
                };
                let target = Target::PowerSetting {
                    scheme,
                    sub: USB_SUB.into(),
                    setting: USB_SUSPEND.into(),
                };
                sys.read(&target)?;
                vec![(target, d(0))]
            }
            "mouse_accel" => ["MouseSpeed", "MouseThreshold1", "MouseThreshold2"]
                .iter()
                .map(|n| (reg(Hkcu, r"Control Panel\Mouse", n), s("0")))
                .collect(),
            "sticky_keys" => vec![(reg(Hkcu, r"Control Panel\Accessibility\StickyKeys", "Flags"), s("506"))],
            "transparency" => vec![(
                reg(Hkcu, &format!(r"{explorer}\Themes\Personalize"), "EnableTransparency"),
                d(0),
            )],
            "background_apps" => vec![(
                reg(
                    Hkcu,
                    &format!(r"{explorer}\BackgroundAccessApplications"),
                    "GlobalUserDisabled",
                ),
                d(1),
            )],
            "delivery_opt" => vec![(
                reg(
                    Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization",
                    "DODownloadMode",
                ),
                d(0),
            )],
            "sysmain" => {
                let target = reg(Hklm, r"SYSTEM\CurrentControlSet\Services\SysMain", "Start");
                if sys.read(&target)? == Value::Absent {
                    bail!("SysMain service is not installed");
                }
                vec![(target, d(3))]
            }
            other => bail!("Unknown tweak {other}"),
        })
    }
}

#[derive(Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub tweaks: &'static [&'static str],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "balanced",
        title: "Balanced",
        description: "Safe changes with little trade-off.",
        tweaks: &["game_mode", "sticky_keys"],
    },
    Preset {
        id: "gaming",
        title: "Gaming",
        description: "Balanced, plus no background recording.",
        tweaks: &["game_mode", "sticky_keys", "game_dvr", "delivery_opt"],
    },
    Preset {
        id: "competitive",
        title: "Competitive",
        description: "Raw mouse movement and a steady CPU clock.",
        tweaks: &[
            "game_mode",
            "sticky_keys",
            "game_dvr",
            "delivery_opt",
            "mouse_accel",
            "power_plan",
            "usb_suspend",
        ],
    },
    Preset {
        id: "low_end",
        title: "Low-end PC",
        description: "Cuts background and visual load.",
        tweaks: &[
            "game_mode",
            "game_dvr",
            "transparency",
            "background_apps",
            "delivery_opt",
        ],
    },
    Preset {
        id: "max",
        title: "Maximum performance",
        description: "Everything except SysMain. More power use; measure the result.",
        tweaks: &[
            "game_mode",
            "sticky_keys",
            "game_dvr",
            "delivery_opt",
            "mouse_accel",
            "power_plan",
            "usb_suspend",
            "hags",
            "transparency",
            "background_apps",
        ],
    },
];

/// Returns a preset id and the reason for it.
pub fn recommend(ram_gb: f64, cores: usize, has_battery: bool) -> (&'static str, &'static str) {
    if ram_gb < 7.5 || cores < 4 {
        ("low_end", "Under 8 GB RAM or fewer than 4 cores")
    } else if has_battery {
        ("balanced", "Laptop: high-power settings drain the battery and add heat")
    } else {
        ("gaming", "Desktop with enough RAM and cores")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{tests::Fake, Journal};

    #[test]
    fn presets_only_name_real_tweaks() {
        for p in PRESETS {
            assert!(p.tweaks.iter().all(|id| find(id).is_some()), "{}", p.id);
        }
    }

    #[test]
    fn every_supported_tweak_round_trips() {
        let sys = Fake::default();
        sys.write(
            &Target::PowerPlan,
            &Value::Str("381b4222-f694-41f0-9685-ff5bb260df2e".into()),
        )
        .unwrap();
        sys.write(
            &reg(Hklm, r"SYSTEM\CurrentControlSet\Services\SysMain", "Start"),
            &Value::Dword(2),
        )
        .unwrap();
        let before = sys.values.borrow().clone();
        let j = Journal::memory().unwrap();
        for t in TWEAKS {
            match t.changes(&sys) {
                Ok(c) => drop(j.apply(&sys, t.id, t.title, c).unwrap()),
                Err(e) => assert_eq!(t.id, "background_apps", "{e}"),
            }
        }
        assert!(j.rollback_all(&sys).unwrap().is_empty());
        let after = sys.values.borrow();
        assert_eq!(after.len(), before.len());
        assert!(before.iter().all(|v| after.contains(v)));
    }

    #[test]
    fn recommendation() {
        assert_eq!(recommend(4.0, 8, false).0, "low_end");
        assert_eq!(recommend(16.0, 8, true).0, "balanced");
        assert_eq!(recommend(16.0, 8, false).0, "gaming");
    }
}
