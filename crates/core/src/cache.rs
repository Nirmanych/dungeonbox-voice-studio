use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::config::app_data_dir;

const MAX_CACHE_BYTES: u64 = 200 * 1024 * 1024;

pub fn cache_dir() -> PathBuf {
    app_data_dir().join("wav_cache")
}

pub fn cache_key(voice: &str, model: &str, clean_text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(voice.as_bytes());
    hasher.update(b"|");
    hasher.update(model.as_bytes());
    hasher.update(b"|");
    hasher.update(clean_text.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

pub fn get_cached_wav(key: &str) -> Option<Vec<u8>> {
    let path = cache_dir().join(format!("{key}.wav"));
    let data = fs::read(&path).ok()?;
    if data.len() < 44 {
        return None;
    }
    Some(data)
}

pub fn store_cached_wav(key: &str, wav: &[u8]) {
    if wav.len() < 44 {
        return;
    }
    let dir = cache_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join(format!("{key}.wav"));
    let _ = fs::write(&path, wav);
    prune_cache_if_needed(&dir);
}

fn prune_cache_if_needed(dir: &PathBuf) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total: u64 = 0;

    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("wav") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            let sz = meta.len();
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total = total.saturating_add(sz);
            files.push((p, sz, mtime));
        }
    }

    if total <= MAX_CACHE_BYTES {
        return;
    }

    files.sort_by_key(|f| f.2);
    for (p, sz, _) in files {
        if total <= MAX_CACHE_BYTES * 80 / 100 {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(sz);
        }
    }
}

pub fn cache_stats() -> (usize, u64) {
    let dir = cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        if entry.path().extension().and_then(|e| e.to_str()) == Some("wav") {
            if let Ok(meta) = entry.metadata() {
                count += 1;
                bytes = bytes.saturating_add(meta.len());
            }
        }
    }
    (count, bytes)
}

pub fn clear_cache() -> Result<usize, String> {
    let dir = cache_dir();
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let entries = fs::read_dir(&dir).map_err(|e| format!("Failed to read cache dir: {e}"))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("wav") && fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
