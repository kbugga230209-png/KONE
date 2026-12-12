//! Finds installed games by reading launcher files. Never writes into game folders.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub source: String,
    pub dir: String,
    /// Known executable; needed for the per-game graphics preference.
    pub exe: Option<String>,
    /// steam://, or empty when KONE cannot launch it.
    pub launch: Option<String>,
    /// Advice to copy into the launcher. KONE does not edit launcher settings.
    pub tip: Option<String>,
}

/// All values for `"key" "value"` lines in Valve's text format.
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let mut q = l.split('"').skip(1).step_by(2);
            (q.next()?.eq_ignore_ascii_case(key)).then(|| q.next().map(|v| v.replace(r"\\", r"\")))?
        })
        .collect()
}

fn steam(root: &Path, out: &mut Vec<Game>) {
    let Ok(libs) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) else {
        return;
    };
    let mut roots: Vec<PathBuf> = vdf_values(&libs, "path").into_iter().map(PathBuf::from).collect();
    roots.push(root.to_path_buf());
    roots.sort();
    roots.dedup();
    for lib in roots {
        let apps = lib.join("steamapps");
        for e in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path()) else {
                continue;
            };
            let first = |k| vdf_values(&text, k).into_iter().next();
            let (Some(id), Some(name), Some(dir)) = (first("appid"), first("name"), first("installdir")) else {
                continue;
            };
            // 228980 is Steamworks redistributables, not a game.
            if id == "228980" || !id.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let dir = apps.join("common").join(dir);
            let (exe, tip) = match id.as_str() {
                "730" => (
                    Some(dir.join(r"game\bin\win64\cs2.exe")),
                    Some("Steam launch option to try: +fps_max 0. Measure before keeping it."),
                ),
                "271590" => (Some(dir.join("GTA5.exe")), None),
                _ => (None, None),
            };
            out.push(Game {
                name,
                source: "Steam".into(),
                exe: exe.filter(|p| p.exists()).map(|p| p.display().to_string()),
                dir: dir.display().to_string(),
                launch: Some(format!("steam://rungameid/{id}")),
                tip: tip.map(Into::into),
            });
        }
    }
}

fn epic(manifests: &Path, out: &mut Vec<Game>) {
    for e in std::fs::read_dir(manifests).into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let s = |k: &str| v[k].as_str().filter(|x| !x.is_empty());
        let (Some(name), Some(dir)) = (s("DisplayName"), s("InstallLocation")) else {
            continue;
        };
        // The Fortnite manifest points at a bootstrapper; the game renders from the shipping exe.
        let exe = if name == "Fortnite" {
            Some(Path::new(dir).join(r"FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe"))
        } else {
            s("LaunchExecutable").map(|x| Path::new(dir).join(x))
        };
        out.push(Game {
            name: name.into(),
            source: "Epic".into(),
            dir: dir.into(),
            exe: exe.filter(|p| p.exists()).map(|p| p.display().to_string()),
            launch: None,
            tip: None,
        });
    }
}

pub fn minecraft_tip(ram_gb: f64) -> String {
    let heap = if ram_gb >= 15.0 {
        6
    } else if ram_gb >= 7.0 {
        4
    } else {
        2
    };
    format!("Java arguments for the Minecraft launcher: -Xmx{heap}G -Xms{heap}G. More is not better; heavy modpacks may need more.")
}

pub struct Roots {
    pub steam: PathBuf,
    pub epic: PathBuf,
    pub local_appdata: PathBuf,
    pub appdata: PathBuf,
    pub riot: PathBuf,
}

impl Roots {
    pub fn from_env() -> Self {
        let var = |k: &str, d: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
        Roots {
            steam: var("ProgramFiles(x86)", r"C:\Program Files (x86)").join("Steam"),
            epic: var("ProgramData", r"C:\ProgramData").join(r"Epic\EpicGamesLauncher\Data\Manifests"),
            local_appdata: var("LOCALAPPDATA", ""),
            appdata: var("APPDATA", ""),
            riot: PathBuf::from(r"C:\Riot Games"),
        }
    }
}

pub fn discover(r: &Roots, ram_gb: f64) -> Vec<Game> {
    let mut out = Vec::new();
    steam(&r.steam, &mut out);
    epic(&r.epic, &mut out);
    let mut found = |name: &str, source: &str, dir: PathBuf, exe: Option<PathBuf>, tip: Option<String>| {
        if dir.exists() {
            out.push(Game {
                name: name.into(),
                source: source.into(),
                dir: dir.display().to_string(),
                exe: exe.filter(|p| p.exists()).map(|p| p.display().to_string()),
                launch: None,
                tip,
            });
        }
    };
    let roblox = r.local_appdata.join("Roblox").join("Versions");
    let player = std::fs::read_dir(&roblox)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("RobloxPlayerBeta.exe"))
        .find(|p| p.exists());
    if let Some(p) = player {
        found(
            "Roblox",
            "Roblox",
            roblox,
            Some(p),
            Some("Roblox updates move this file; re-apply the profile after an update.".into()),
        );
    }
    found(
        "Minecraft Java Edition",
        "Mojang",
        r.appdata.join(".minecraft"),
        None,
        Some(minecraft_tip(ram_gb)),
    );
    let valorant = r.riot.join("VALORANT").join("live");
    let exe = valorant.join(r"ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe");
    found("VALORANT", "Riot", valorant, Some(exe), None);
    out.sort_by_key(|g| g.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_steam_epic_and_minecraft() {
        let root = std::env::temp_dir().join(format!("kone-games-{}", std::process::id()));
        let apps = root.join("Steam/steamapps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::create_dir_all(root.join("epic")).unwrap();
        std::fs::create_dir_all(root.join("roaming/.minecraft")).unwrap();
        std::fs::write(apps.join("libraryfolders.vdf"), "\"libraryfolders\"\n{\n}\n").unwrap();
        std::fs::write(
            apps.join("appmanifest_730.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"730\"\n\t\"name\"\t\"Counter-Strike 2\"\n\t\"installdir\"\t\"cs2\"\n}",
        )
        .unwrap();
        std::fs::write(
            root.join("epic/a.item"),
            r#"{"DisplayName":"Fortnite","InstallLocation":"C:\\x"}"#,
        )
        .unwrap();
        let games = discover(
            &Roots {
                steam: root.join("Steam"),
                epic: root.join("epic"),
                local_appdata: root.join("local"),
                appdata: root.join("roaming"),
                riot: root.join("riot"),
            },
            16.0,
        );
        let names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Counter-Strike 2", "Fortnite", "Minecraft Java Edition"]);
        assert_eq!(games[0].launch.as_deref(), Some("steam://rungameid/730"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
