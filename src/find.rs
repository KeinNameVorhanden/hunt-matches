//! Finds the folders that may hold the game's logs. Every result is only a
//! candidate, the caller checks whether it has logs.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::{RegKey, HKEY};

/// Uninstall key Steam writes for the game (app id 594650).
const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall\Steam App 594650";

/// `"path" "D:\\SteamLibrary"` in libraryfolders.vdf
static LIBRARY: LazyLock<Regex> = LazyLock::new(|| crate::pattern(r#""path"\s+"([^"]+)""#));
/// `"installdir" "Hunt Showdown 1896"` in appmanifest_594650.acf
static INSTALLED_IN: LazyLock<Regex> =
    LazyLock::new(|| crate::pattern(r#""installdir"\s+"([^"]+)""#));

/// Accepts a log file, a folder of logs, the USER folder or the game folder.
pub fn logs_in(place: &Path) -> Vec<PathBuf> {
    if place.is_file() {
        return vec![place.to_path_buf()];
    }
    let user = place.join("USER");
    let mut logs = Vec::new();
    for folder in [
        place.to_path_buf(),
        place.join("LogBackups"),
        user.join("LogBackups"),
        user,
    ] {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        logs.extend(
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file() && is_game_log(path)),
        );
    }
    unique(logs)
}

/// Matches `Game.log` and `Game Build(41) 28 Sep 26 (13 39 06).log`.
fn is_game_log(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.starts_with("game") && name.ends_with(".log")
}

/// Case-insensitive dedupe.
pub fn unique(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    paths.dedup_by_key(|path| path.to_string_lossy().to_lowercase());
    paths
}

fn registry(hive: HKEY, key: &str, value: &str) -> Option<PathBuf> {
    let found: String = RegKey::predef(hive)
        .open_subkey(key)
        .ok()?
        .get_value(value)
        .ok()?;
    Some(PathBuf::from(found)).filter(|path| !path.as_os_str().is_empty())
}

/// Lossy, the vdf files are not guaranteed to be UTF-8.
fn read(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Possible game folders, most likely first.
pub fn candidates() -> Vec<PathBuf> {
    let mut places = Vec::new();
    // next to the exe, or the working directory
    places.extend(
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
    );
    places.extend(std::env::current_dir().ok());
    // running game: HuntGame.exe sits three levels below the game folder
    places.extend(
        crate::win::process_paths("HuntGame.exe")
            .iter()
            .filter_map(|exe| exe.ancestors().nth(3).map(Path::to_path_buf)),
    );
    // uninstall entry
    places.extend(registry(
        HKEY_LOCAL_MACHINE,
        &format!(r"SOFTWARE\{UNINSTALL}"),
        "InstallLocation",
    ));
    places.extend(registry(
        HKEY_LOCAL_MACHINE,
        &format!(r"SOFTWARE\WOW6432Node\{UNINSTALL}"),
        "InstallLocation",
    ));
    places.extend(registry(
        HKEY_CURRENT_USER,
        &format!(r"Software\{UNINSTALL}"),
        "InstallLocation",
    ));

    // Steam install, the libraries it lists, then common library folder names on each drive
    let mut steam = Vec::new();
    steam.extend(registry(
        HKEY_CURRENT_USER,
        r"Software\Valve\Steam",
        "SteamPath",
    ));
    steam.extend(registry(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\Valve\Steam",
        "InstallPath",
    ));
    steam.extend(registry(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Valve\Steam",
        "InstallPath",
    ));
    for programs in ["ProgramFiles(x86)", "ProgramFiles"] {
        steam.extend(std::env::var_os(programs).map(|folder| PathBuf::from(folder).join("Steam")));
    }
    let mut libraries = steam.clone();
    for root in &steam {
        for list in [
            r"steamapps\libraryfolders.vdf",
            r"config\libraryfolders.vdf",
        ] {
            let Some(text) = read(&root.join(list)) else {
                continue;
            };
            libraries.extend(
                LIBRARY
                    .captures_iter(&text)
                    .map(|found| PathBuf::from(found[1].replace(r"\\", r"\"))),
            );
        }
    }
    for drive in crate::win::drives() {
        for usual in [
            "SteamLibrary",
            "Steam",
            r"Games\SteamLibrary",
            r"Games\Steam",
            r"Program Files (x86)\Steam",
        ] {
            libraries.push(drive.join(usual));
        }
    }
    for library in libraries {
        let apps = library.join("steamapps");
        if !apps.is_dir() {
            continue;
        }
        // folder name from the manifest, plus the two names the game has had
        let named = read(&apps.join("appmanifest_594650.acf")).and_then(|manifest| {
            INSTALLED_IN
                .captures(&manifest)
                .map(|found| found[1].to_owned())
        });
        places.extend(named.map(|folder| apps.join("common").join(folder)));
        places.push(apps.join("common").join("Hunt Showdown 1896"));
        places.push(apps.join("common").join("Hunt Showdown"));
    }
    places
}
