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
    /// Directories whose subfolders are installed games, as (folder, source).
    pub game_dirs: Vec<(PathBuf, &'static str)>,
}

impl Roots {
    pub fn from_env() -> Self {
        let var = |k: &str, d: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
        let program_files = var("ProgramFiles", r"C:\Program Files");
        let program_files_x86 = var("ProgramFiles(x86)", r"C:\Program Files (x86)");
        Roots {
            steam: steam_root(&program_files_x86.join("Steam")),
            epic: var("ProgramData", r"C:\ProgramData").join(r"Epic\EpicGamesLauncher\Data\Manifests"),
            local_appdata: var("LOCALAPPDATA", ""),
            appdata: var("APPDATA", ""),
            riot: riot_root(),
            // Default library folders; the registry covers custom install paths.
            game_dirs: vec![
                (program_files.join("EA Games"), "EA"),
                (program_files_x86.join("Origin Games"), "Origin"),
                (
                    program_files_x86.join(r"Ubisoft\Ubisoft Game Launcher\games"),
                    "Ubisoft",
                ),
                (program_files_x86.join(r"GOG Galaxy\Games"), "GOG"),
                (program_files.join("Rockstar Games"), "Rockstar"),
            ],
        }
    }
}

/// Steam records its real location in the registry; Program Files is only
/// the default, and SteamPath uses forward slashes.
fn steam_root(fallback: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let found = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|k| k.get_value::<String, _>("SteamPath"))
            .ok()
            .filter(|p| !p.is_empty());
        if let Some(p) = found {
            return PathBuf::from(p.replace('/', r"\"));
        }
    }
    fallback.to_path_buf()
}

/// Riot has no registry key for its install folder; probe the known ones.
fn riot_root() -> PathBuf {
    let mut candidates = vec![PathBuf::from(r"C:\Riot Games")];
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var(key).ok().filter(|v| !v.is_empty()) {
            candidates.push(PathBuf::from(pf).join("Riot Games"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from(r"C:\Riot Games"))
}

/// Folders that live next to games but are not games.
fn is_launcher_name(name: &str) -> bool {
    for n in ["launcher", "uninstall", "redist", "redistributables"] {
        if name.eq_ignore_ascii_case(n) {
            return true;
        }
    }
    false
}

/// An executable KONE can name for retail installs without a launcher manifest.
fn known_exe(dir: &Path) -> Option<String> {
    ["GTA5.exe"]
        .iter()
        .find(|e| dir.join(e).is_file())
        .map(|e| dir.join(e).display().to_string())
}

/// Adds (name, folder, source) triples that point at real folders KONE has not
/// already listed. Used for directory scans and registry installs alike, so a
/// game found by both appears once.
fn merge_pairs(out: &mut Vec<Game>, pairs: &[(String, String, &'static str)]) {
    for (name, dir, source) in pairs {
        if name.is_empty() || dir.is_empty() || is_launcher_name(name) {
            continue;
        }
        let path = Path::new(dir);
        if !path.is_dir() || out.iter().any(|g| g.dir.eq_ignore_ascii_case(dir)) {
            continue;
        }
        out.push(Game {
            name: name.clone(),
            source: (*source).into(),
            dir: dir.clone(),
            exe: known_exe(path),
            launch: None,
            tip: None,
        });
    }
}

/// Every subfolder of `root` as a game candidate (name, path, source).
fn games_in_dir(root: &Path, source: &'static str) -> Vec<(String, String, &'static str)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            if !e.file_type().ok()?.is_dir() {
                return None;
            }
            Some((
                e.file_name().to_string_lossy().into_owned(),
                e.path().display().to_string(),
                source,
            ))
        })
        .collect()
}

/// Install locations from the registry, for launchers that put games outside
/// their default folders. Keys verified against launcher documentation; a
/// missing key simply yields nothing. (name, folder, source)
#[cfg(windows)]
pub fn registry_pairs() -> Vec<(String, String, &'static str)> {
    use winreg::{enums::*, RegKey};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    let mut collect = |path: &str, value: &str, source: &'static str| {
        let Ok(key) = hklm.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY) else {
            return;
        };
        for name in key.enum_keys().flatten() {
            let Ok(sub) = key.open_subkey_with_flags(&name, KEY_READ | KEY_WOW64_64KEY) else {
                continue;
            };
            let dir: String = sub.get_value(value).unwrap_or_default();
            if dir.is_empty() {
                continue;
            }
            // GOG keys are numeric ids; the folder name is the game name.
            let name = if source == "GOG" {
                let folder = Path::new(&dir).file_name();
                folder.map(|n| n.to_string_lossy().into_owned()).unwrap_or(name)
            } else {
                name
            };
            out.push((name, dir, source));
        }
    };
    collect(r"SOFTWARE\WOW6432Node\GOG.com\Games", "PATH", "GOG");
    collect(r"SOFTWARE\GOG.com\Games", "PATH", "GOG");
    collect(r"SOFTWARE\EA Games", "Install Dir", "EA");
    collect(r"SOFTWARE\WOW6432Node\EA Games", "Install Dir", "EA");
    collect(r"SOFTWARE\WOW6432Node\Rockstar Games", "InstallFolder", "Rockstar");
    collect(r"SOFTWARE\Rockstar Games", "InstallFolder", "Rockstar");
    out
}

#[cfg(not(windows))]
pub fn registry_pairs() -> Vec<(String, String, &'static str)> {
    Vec::new()
}

/// `registry` keeps discovery hermetic: callers pass [`registry_pairs`], tests
/// pass nothing.
pub fn discover(r: &Roots, ram_gb: f64, registry: &[(String, String, &'static str)]) -> Vec<Game> {
    let mut out = Vec::new();
    steam(&r.steam, &mut out);
    epic(&r.epic, &mut out);
    for (dir, source) in &r.game_dirs {
        merge_pairs(&mut out, &games_in_dir(dir, source));
    }
    merge_pairs(&mut out, registry);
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
    // Desktop install first, then the Microsoft Store package layout.
    let mut roblox_roots = vec![r.local_appdata.join("Roblox").join("Versions")];
    if let Ok(pkgs) = std::fs::read_dir(r.local_appdata.join("Packages")) {
        for p in pkgs.flatten() {
            if p.file_name().to_string_lossy().starts_with("ROBLOXROBLOX") {
                let base = p.path().join("LocalCache");
                roblox_roots.push(base.join("Versions"));
                roblox_roots.push(base.join("Local").join("Roblox").join("Versions"));
            }
        }
    }
    let player = roblox_roots.iter().find_map(|roblox| {
        let p = std::fs::read_dir(roblox)
            .ok()?
            .flatten()
            .map(|e| e.path().join("RobloxPlayerBeta.exe"))
            .find(|p| p.exists())?;
        Some((roblox.clone(), p))
    });
    if let Some((roblox, p)) = player {
        found(
            "Roblox",
            "Roblox",
            roblox,
            Some(p),
            Some("Roblox updates move this file; re-apply the profile after an update.".into()),
        );
    }
    let lol = r.riot.join("League of Legends");
    let lol_exe = lol.join("LeagueClient.exe");
    found("League of Legends", "Riot", lol, Some(lol_exe), None);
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
        // A second library: the VDF path is the library root, which steam()
        // joins with steamapps itself.
        let lib2 = root.join("lib2");
        let lib2_apps = lib2.join("steamapps");
        std::fs::create_dir_all(&lib2_apps).unwrap();
        std::fs::write(
            apps.join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                lib2.display().to_string().replace('\\', r"\\")
            ),
        )
        .unwrap();
        std::fs::write(
            apps.join("appmanifest_730.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"730\"\n\t\"name\"\t\"Counter-Strike 2\"\n\t\"installdir\"\t\"cs2\"\n}",
        )
        .unwrap();
        std::fs::write(
            lib2_apps.join("appmanifest_4000.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"4000\"\n\t\"name\"\t\"Portal 2\"\n\t\"installdir\"\t\"Portal 2\"\n}",
        )
        .unwrap();
        std::fs::write(
            root.join("epic/a.item"),
            r#"{"DisplayName":"Fortnite","InstallLocation":"C:\\x"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("ea/Battlefield 2042")).unwrap();
        let games = discover(
            &Roots {
                steam: root.join("Steam"),
                epic: root.join("epic"),
                local_appdata: root.join("local"),
                appdata: root.join("roaming"),
                riot: root.join("riot"),
                game_dirs: vec![(root.join("ea"), "EA")],
            },
            16.0,
            &[],
        );
        let names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Battlefield 2042",
                "Counter-Strike 2",
                "Fortnite",
                "Minecraft Java Edition",
                "Portal 2"
            ]
        );
        assert_eq!(games[1].launch.as_deref(), Some("steam://rungameid/730"));
        assert_eq!(games[0].source, "EA");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_riot_and_roblox_including_the_store_layout() {
        let root = std::env::temp_dir().join(format!("kone-rr-{}", std::process::id()));
        std::fs::create_dir_all(root.join("riot/VALORANT/live")).unwrap();
        std::fs::create_dir_all(root.join("riot/League of Legends")).unwrap();
        std::fs::write(root.join("riot/League of Legends/LeagueClient.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(root.join("local/Roblox/Versions/version-1")).unwrap();
        std::fs::write(root.join("local/Roblox/Versions/version-1/RobloxPlayerBeta.exe"), b"MZ").unwrap();
        let make = |local: PathBuf| Roots {
            steam: root.join("Steam"),
            epic: root.join("epic"),
            local_appdata: local,
            appdata: root.join("roaming"),
            riot: root.join("riot"),
            game_dirs: vec![],
        };

        let games = discover(&make(root.join("local")), 16.0, &[]);
        let names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
        assert!(names.contains(&"VALORANT"), "{names:?}");
        assert!(names.contains(&"League of Legends"), "{names:?}");
        assert_eq!(names.iter().filter(|n| **n == "Roblox").count(), 1, "{names:?}");
        let lol = games.iter().find(|g| g.name == "League of Legends").unwrap();
        assert_eq!(lol.source, "Riot");
        assert!(lol.exe.as_deref().unwrap().ends_with("LeagueClient.exe"));

        // The Microsoft Store layout, with no desktop install present.
        let store = root.join("store/Packages/ROBLOXROBLOX_test/LocalCache/Versions/version-2");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join("RobloxPlayerBeta.exe"), b"MZ").unwrap();
        let games = discover(&make(root.join("store")), 16.0, &[]);
        assert!(
            games.iter().any(|g| g.name == "Roblox"),
            "store install not found: {games:?}"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn folder_scan_skips_files_and_launchers_and_dedups() {
        let root = std::env::temp_dir().join(format!("kone-lib-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Some Game")).unwrap();
        std::fs::create_dir_all(root.join("Launcher")).unwrap();
        std::fs::write(root.join("readme.txt"), b"x").unwrap();
        let mut out = Vec::new();
        merge_pairs(&mut out, &games_in_dir(&root, "Rockstar"));
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].name, "Some Game");
        assert_eq!(out[0].source, "Rockstar");
        // The same folder reported by another source is still one game.
        merge_pairs(
            &mut out,
            &[("Some Game".into(), root.join("Some GAME").display().to_string(), "GOG")],
        );
        assert_eq!(out.len(), 1, "{out:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn registry_pairs_need_a_real_folder_and_can_name_an_exe() {
        let root = std::env::temp_dir().join(format!("kone-reg-{}", std::process::id()));
        let dir = root.join("Retail GTA V");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("GTA5.exe"), b"MZ").unwrap();
        let mut out = Vec::new();
        merge_pairs(
            &mut out,
            &[
                ("Retail GTA V".into(), dir.display().to_string(), "Rockstar"),
                ("Gone".into(), root.join("missing").display().to_string(), "Rockstar"),
            ],
        );
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].exe.as_deref().unwrap().ends_with("GTA5.exe"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
