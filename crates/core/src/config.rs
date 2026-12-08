use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Ru,
    En,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Language::Ru => "ru",
            Language::En => "en",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("en") {
            Language::En
        } else {
            Language::Ru
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("light") {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FishVoice {
    pub name: String,
    pub reference_id: String,
    pub culture: String,
    pub gender: String,
}

impl FishVoice {
    pub fn display_line(&self) -> String {
        format!("{}   [{}, {}]   •   {}", self.name, self.culture, self.gender, self.reference_id)
    }
}

#[derive(Debug, Clone)]
pub struct FishConfig {
    pub api_key: String,
    pub model: String,
    pub fallback_voice: String,
    pub npc_voice: String,
    pub game_dir: String,
    pub timeout_ms: u64,
    pub language: Language,
    pub theme: ThemeMode,
    pub cache_enabled: bool,
    pub voices: Vec<FishVoice>,
}

impl Default for FishConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: "s2.1-pro-free".to_string(),
            fallback_voice: String::new(),
            npc_voice: String::new(),
            game_dir: String::new(),
            timeout_ms: 12000,
            language: Language::Ru,
            theme: ThemeMode::Dark,
            cache_enabled: true,
            voices: Vec::new(),
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("DungeonBox_SileroFix")
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("fish_audio.ini")
}

pub fn sanitize_ini_part(value: &str) -> String {
    value
        .replace('|', "-")
        .replace(':', "-")
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string()
}

pub fn parse_voice_line(val: &str) -> Option<FishVoice> {
    let parts: Vec<&str> = val.split('|').collect();
    if parts.len() < 2 {
        return None;
    }
    let name = parts[0].trim();
    let ref_id = parts[1].trim();
    if name.is_empty() || ref_id.is_empty() {
        return None;
    }
    let culture = parts
        .get(2)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("ru-RU");
    let gender = parts
        .get(3)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Neutral");

    Some(FishVoice {
        name: name.to_string(),
        reference_id: ref_id.to_string(),
        culture: culture.to_string(),
        gender: gender.to_string(),
    })
}

pub fn load_config() -> FishConfig {
    let mut cfg = FishConfig::default();
    let path = config_path();
    let Ok(bytes) = fs::read(&path) else {
        return cfg;
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');

    for raw_line in text.lines() {
        let raw = raw_line.trim();
        if raw.is_empty() || raw.starts_with('#') || raw.starts_with(';') {
            continue;
        }
        let Some((k, v)) = raw.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();

        match key.as_str() {
            "api_key" => cfg.api_key = val.to_string(),
            "model" if !val.is_empty() => cfg.model = val.to_string(),
            "fallback_voice" => cfg.fallback_voice = val.to_string(),
            "npc_voice" => cfg.npc_voice = val.to_string(),
            "game_dir" => cfg.game_dir = val.to_string(),
            "timeout_ms" => {
                if let Ok(t) = val.parse::<u64>() {
                    cfg.timeout_ms = t.clamp(1000, 30000);
                }
            }
            "language" => cfg.language = Language::from_str(val),
            "theme" => cfg.theme = ThemeMode::from_str(val),
            "cache_enabled" => {
                cfg.cache_enabled = val != "0" && !val.eq_ignore_ascii_case("false");
            }
            "voice" => {
                if let Some(entry) = parse_voice_line(val) {
                    cfg.voices.push(entry);
                }
            }
            _ => {}
        }
    }

    cfg
}

pub fn save_config(cfg: &FishConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }

    let model = if cfg.model.trim().is_empty() {
        "s2.1-pro-free"
    } else {
        cfg.model.trim()
    };

    let mut out = String::new();
    out.push_str("# Fish Audio configuration for DungeonBox RTVoiceTTSWrapper\r\n");
    out.push_str(&format!("api_key={}\r\n", cfg.api_key.trim()));
    out.push_str(&format!("model={model}\r\n"));
    out.push_str(&format!(
        "fallback_voice={}\r\n",
        sanitize_ini_part(&cfg.fallback_voice)
    ));
    out.push_str(&format!(
        "npc_voice={}\r\n",
        sanitize_ini_part(&cfg.npc_voice)
    ));
    if !cfg.game_dir.trim().is_empty() {
        out.push_str(&format!("game_dir={}\r\n", cfg.game_dir.trim()));
    }
    out.push_str(&format!(
        "timeout_ms={}\r\n",
        cfg.timeout_ms.clamp(1000, 30000)
    ));
    out.push_str(&format!("language={}\r\n", cfg.language.as_str()));
    out.push_str(&format!("theme={}\r\n", cfg.theme.as_str()));
    out.push_str(&format!(
        "cache_enabled={}\r\n",
        if cfg.cache_enabled { "1" } else { "0" }
    ));
    out.push_str("# voice=DisplayName|ReferenceId|Culture|Gender\r\n");

    for v in &cfg.voices {
        let culture = if v.culture.trim().is_empty() {
            "ru-RU".to_string()
        } else {
            sanitize_ini_part(&v.culture)
        };
        let gender = if v.gender.trim().is_empty() {
            "Neutral".to_string()
        } else {
            sanitize_ini_part(&v.gender)
        };
        out.push_str(&format!(
            "voice={}|{}|{}|{}\r\n",
            sanitize_ini_part(&v.name),
            sanitize_ini_part(&v.reference_id),
            culture,
            gender
        ));
    }

    fs::write(&path, out.as_bytes()).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

pub fn export_voices(path: &Path, voices: &[FishVoice]) -> Result<(), String> {
    let mut out = String::new();
    out.push_str("# DungeonBox Fish Audio Voice Pack (API key is NOT included)\r\n");
    out.push_str("# Format: voice=DisplayName|ReferenceId|Culture|Gender\r\n");
    for v in voices {
        let culture = if v.culture.trim().is_empty() {
            "ru-RU".to_string()
        } else {
            sanitize_ini_part(&v.culture)
        };
        let gender = if v.gender.trim().is_empty() {
            "Neutral".to_string()
        } else {
            sanitize_ini_part(&v.gender)
        };
        out.push_str(&format!(
            "voice={}|{}|{}|{}\r\n",
            sanitize_ini_part(&v.name),
            sanitize_ini_part(&v.reference_id),
            culture,
            gender
        ));
    }
    fs::write(path, out.as_bytes()).map_err(|e| format!("Export failed: {e}"))
}

pub fn import_voices(path: &Path, target: &mut Vec<FishVoice>) -> Result<usize, String> {
    let bytes = fs::read(path).map_err(|e| format!("Import failed: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');

    let mut seen: HashSet<String> = target
        .iter()
        .map(|v| v.name.to_ascii_lowercase())
        .collect();
    let mut added = 0;

    for raw_line in text.lines() {
        let raw = raw_line.trim();
        if raw.is_empty() || raw.starts_with('#') || raw.starts_with(';') {
            continue;
        }
        let val = if let Some((k, v)) = raw.split_once('=') {
            if !k.trim().eq_ignore_ascii_case("voice") {
                continue;
            }
            v.trim()
        } else {
            raw
        };

        if let Some(entry) = parse_voice_line(val) {
            let key = entry.name.to_ascii_lowercase();
            if seen.insert(key) {
                target.push(entry);
                added += 1;
            }
        }
    }

    Ok(added)
}
