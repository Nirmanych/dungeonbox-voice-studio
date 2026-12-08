use std::fs;
use std::path::{Path, PathBuf};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::config::load_config;

pub fn is_valid_game_dir(dir: &Path) -> bool {
    dir.join("DungeonBox_Data")
        .join("Managed")
        .join("Foxtail.dll")
        .is_file()
}

pub fn resolve_game_directory() -> Option<PathBuf> {
    let cfg = load_config();
    if !cfg.game_dir.trim().is_empty() {
        let p = PathBuf::from(cfg.game_dir.trim());
        if is_valid_game_dir(&p) {
            return Some(p);
        }
    }

    let defaults = [
        r"C:\Program Files (x86)\Steam\steamapps\common\DungeonBox",
        r"C:\Program Files\Steam\steamapps\common\DungeonBox",
    ];
    for d in defaults {
        let p = PathBuf::from(d);
        if is_valid_game_dir(&p) {
            return Some(p);
        }
    }

    if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam") {
        if let Ok(steam_path) = hkcu.get_value::<String, _>("SteamPath") {
            let steam_dir = PathBuf::from(steam_path.replace('/', "\\"));
            let candidate = steam_dir.join("steamapps").join("common").join("DungeonBox");
            if is_valid_game_dir(&candidate) {
                return Some(candidate);
            }

            let vdf_path = steam_dir.join("steamapps").join("libraryfolders.vdf");
            if let Ok(vdf) = fs::read_to_string(&vdf_path) {
                for line in vdf.lines() {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("\"path\"") {
                        let rest = rest.trim();
                        if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                            let lib = PathBuf::from(inner.replace("\\\\", "\\"));
                            let lib_candidate = lib.join("steamapps").join("common").join("DungeonBox");
                            if is_valid_game_dir(&lib_candidate) {
                                return Some(lib_candidate);
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

pub fn get_foxtail_dll_path() -> Option<PathBuf> {
    resolve_game_directory().map(|d| d.join("DungeonBox_Data").join("Managed").join("Foxtail.dll"))
}

pub fn get_foxtail_dll_bak_path() -> Option<PathBuf> {
    get_foxtail_dll_path().map(|p| {
        let mut s = p.as_os_str().to_os_string();
        s.push(".bak");
        PathBuf::from(s)
    })
}
