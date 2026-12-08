use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

fn session_log_path() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(
        PathBuf::from(profile)
            .join("AppData")
            .join("LocalLow")
            .join("Foxtail Games LLC")
            .join("DungeonBox")
            .join("Logs")
            .join("session-live.log"),
    )
}

fn normalize_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// Parses lines formatted as `  1. [speaker]: text` from the tail of `session-live.log`.
/// Returns `true` if `clean_text` matches a line whose speaker is NOT `"narrator"`.
pub fn is_npc_line_from_session_log(clean_text: &str) -> bool {
    let norm_clean = normalize_ws(clean_text);
    if norm_clean.is_empty() {
        return false;
    }

    let Some(path) = session_log_path() else {
        return false;
    };
    if !path.is_file() {
        return false;
    }

    // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE = 7
    let Ok(mut file) = OpenOptions::new().read(true).share_mode(7).open(&path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    let len = meta.len();
    if len == 0 {
        return false;
    }

    let to_read = len.min(32768) as usize;
    if file.seek(SeekFrom::End(-(to_read as i64))).is_err() {
        return false;
    }
    let mut buf = vec![0u8; to_read];
    let mut total = 0;
    while total < to_read {
        match file.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(_) => break,
        }
    }

    let tail = String::from_utf8_lossy(&buf[..total]);
    let norm_clean_lower = norm_clean.to_lowercase();
    let clean_chars = norm_clean.chars().count();

    for line in tail.lines().rev() {
        let trimmed = line.trim_start();
        let Some(dot_pos) = trimmed.find('.') else {
            continue;
        };
        if dot_pos == 0 || !trimmed[..dot_pos].chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let after_dot = trimmed[dot_pos + 1..].trim_start();
        let Some(rest) = after_dot.strip_prefix('[') else {
            continue;
        };
        let Some(close_bracket) = rest.find("]:") else {
            continue;
        };
        let speaker = rest[..close_bracket].trim();
        let line_text = normalize_ws(&rest[close_bracket + 2..]);
        if line_text.is_empty() {
            continue;
        }

        let line_lower = line_text.to_lowercase();
        let matched = if norm_clean_lower == line_lower {
            true
        } else if clean_chars >= 20 {
            line_lower.contains(&norm_clean_lower) || norm_clean_lower.contains(&line_lower)
        } else {
            false
        };

        if matched {
            return !speaker.eq_ignore_ascii_case("narrator");
        }
    }

    false
}
