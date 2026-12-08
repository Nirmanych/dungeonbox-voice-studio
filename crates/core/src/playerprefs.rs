use winreg::enums::{HKEY_CURRENT_USER, REG_BINARY};
use winreg::{RegKey, RegValue};

const PLAYER_PREFS_PATH: &str = r"Software\Foxtail Games LLC\DungeonBox";
const USE_AI_TTS_KEY: &str = "USE_AI_TTS_h2453647709";
const VOICE_NAME_KEY: &str = "VOICE_NAME_h2060545579";
const VOICE_PROVIDER_KEY: &str = "VOICE_PROVIDER_h848025837";

pub fn get_current_narrator_voice() -> String {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(PLAYER_PREFS_PATH) else {
        return String::new();
    };
    let Ok(val) = key.get_raw_value(VOICE_NAME_KEY) else {
        return String::new();
    };
    let bytes = val.bytes.as_ref();
    let end = bytes
        .iter()
        .rposition(|&b| b != 0)
        .map(|i| i + 1)
        .unwrap_or(0);
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

pub fn set_narrator_voice(voice_name: &str) -> Result<(), String> {
    let trimmed = voice_name.trim();
    if trimmed.is_empty() {
        return Err("Voice name cannot be empty".to_string());
    }
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(PLAYER_PREFS_PATH)
        .map_err(|e| format!("Failed to open PlayerPrefs registry key: {e}"))?;

    let provider_val = RegValue {
        bytes: b"RTVoice\0".to_vec().into(),
        vtype: REG_BINARY,
    };
    let mut voice_bytes = trimmed.as_bytes().to_vec();
    voice_bytes.push(0);
    let voice_val = RegValue {
        bytes: voice_bytes.into(),
        vtype: REG_BINARY,
    };

    key.set_raw_value(VOICE_PROVIDER_KEY, &provider_val)
        .map_err(|e| format!("Failed to write VOICE_PROVIDER: {e}"))?;
    key.set_raw_value(VOICE_NAME_KEY, &voice_val)
        .map_err(|e| format!("Failed to write VOICE_NAME: {e}"))?;
    Ok(())
}

pub fn is_cloud_ai_tts_disabled() -> bool {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(PLAYER_PREFS_PATH) else {
        return false;
    };
    key.get_value::<u32, _>(USE_AI_TTS_KEY)
        .map(|v| v == 0)
        .unwrap_or(false)
}

pub fn set_cloud_ai_tts_disabled(disable: bool) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(PLAYER_PREFS_PATH)
        .map_err(|e| format!("Failed to open PlayerPrefs registry key: {e}"))?;
    let val: u32 = if disable { 0 } else { 1 };
    key.set_value(USE_AI_TTS_KEY, &val)
        .map_err(|e| format!("Failed to write USE_AI_TTS: {e}"))
}
