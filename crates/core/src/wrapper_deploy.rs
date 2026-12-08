use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapperState {
    Installed,
    OriginalOrOutdated,
    TargetMissing,
}

pub fn target_dir() -> PathBuf {
    std::env::temp_dir()
        .join("Foxtail Games LLC")
        .join("DungeonBox")
}

pub fn target_wrapper_path() -> PathBuf {
    target_dir().join("RTVoiceTTSWrapper.exe")
}

pub fn backup_wrapper_path() -> PathBuf {
    target_dir().join("RTVoiceTTSWrapper.exe.bak")
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

pub fn sha256_file(path: &std::path::Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(sha256_bytes(&bytes))
}

static EMBEDDED_HASH_CACHE: OnceLock<(usize, usize, String)> = OnceLock::new();

fn cached_embedded_sha256(embedded_bytes: &[u8]) -> String {
    let ptr = embedded_bytes.as_ptr() as usize;
    let len = embedded_bytes.len();
    let cached = EMBEDDED_HASH_CACHE.get_or_init(|| (ptr, len, sha256_bytes(embedded_bytes)));
    if cached.0 == ptr && cached.1 == len {
        cached.2.clone()
    } else {
        sha256_bytes(embedded_bytes)
    }
}

pub fn check_wrapper_state(embedded_bytes: &[u8]) -> WrapperState {
    let target = target_wrapper_path();
    let Some(target_hash) = sha256_file(&target) else {
        return WrapperState::TargetMissing;
    };
    let expected_hash = cached_embedded_sha256(embedded_bytes);
    if target_hash.eq_ignore_ascii_case(&expected_hash) {
        WrapperState::Installed
    } else {
        WrapperState::OriginalOrOutdated
    }
}

pub fn install_wrapper_bytes(embedded_bytes: &[u8]) -> Result<bool, String> {
    let dir = target_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create Temp dir: {e}"))?;

    let target = target_wrapper_path();
    let backup = backup_wrapper_path();
    let expected_hash = cached_embedded_sha256(embedded_bytes);
    let mut backed_up = false;

    if target.exists() && !backup.exists() {
        if let Some(cur_hash) = sha256_file(&target) {
            if !cur_hash.eq_ignore_ascii_case(&expected_hash) {
                fs::copy(&target, &backup).map_err(|e| format!("Failed to backup wrapper: {e}"))?;
                backed_up = true;
            }
        }
    }

    fs::write(&target, embedded_bytes)
        .map_err(|e| format!("Failed to write RTVoiceTTSWrapper.exe: {e}"))?;

    // Also update a standalone copy in %LOCALAPPDATA%\DungeonBox_SileroFix\RTVoiceTTSWrapper.exe
    let local_copy = crate::config::app_data_dir().join("RTVoiceTTSWrapper.exe");
    if let Some(p) = local_copy.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::write(&local_copy, embedded_bytes);

    Ok(backed_up)
}

pub fn restore_wrapper(embedded_bytes: &[u8]) -> Result<bool, String> {
    let target = target_wrapper_path();
    let backup = backup_wrapper_path();
    if backup.exists() {
        fs::copy(&backup, &target).map_err(|e| format!("Failed to restore wrapper from .bak: {e}"))?;
        return Ok(true);
    }
    if target.exists() {
        let expected_hash = cached_embedded_sha256(embedded_bytes);
        if let Some(cur_hash) = sha256_file(&target) {
            if cur_hash.eq_ignore_ascii_case(&expected_hash) {
                fs::remove_file(&target).map_err(|e| format!("Failed to remove wrapper: {e}"))?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}
