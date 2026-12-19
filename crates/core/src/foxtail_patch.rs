use std::fs;
use std::io::{Read, Seek, SeekFrom};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

use crate::steam::{get_foxtail_dll_bak_path, get_foxtail_dll_path};

pub fn is_dungeonbox_running() -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case("DungeonBox.exe") {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

const RT_SPEAKER_OFFSET: usize = 0x67082;
const ANSWER_NARRATION_OFFSET: usize = 0x2ABFD7;

fn is_valid_timeout_pair(a: &[u8], b: &[u8]) -> bool {
    let Ok(ab) = a.try_into() else {
        return false;
    };
    let Ok(bb) = b.try_into() else {
        return false;
    };
    let f1 = f32::from_le_bytes(ab);
    let f2 = f32::from_le_bytes(bb);
    f1.is_finite() && f1 == f2 && (1.0..=120.0).contains(&f1)
}

fn is_pattern_at(data: &[u8], off: usize) -> bool {
    if off + 26 > data.len() {
        return false;
    }
    data[off] == 0x22
        && data[off + 5..off + 10] == [0x22, 0x00, 0x00, 0xC0, 0x3F]
        && data[off + 10] == 0x22
        && data[off + 15] == 0x03
        && data[off + 16] == 0x7B
        && data[off + 20] == 0x04
        && data[off + 21] == 0x73
        && data[off + 25] == 0x06
        && is_valid_timeout_pair(&data[off + 1..off + 5], &data[off + 11..off + 15])
}

fn is_answer_pattern_at(data: &[u8], off: usize) -> bool {
    if off + 31 > data.len() {
        return false;
    }
    data[off] == 0x22
        && data[off + 5..off + 10] == [0x22, 0x00, 0x00, 0xC0, 0x3F]
        && data[off + 10..off + 15] == [0x22, 0x00, 0x00, 0xA0, 0x41]
        && data[off + 15] == 0x22
        && data[off + 20] == 0x14
        && data[off + 21] == 0x73
        && data[off + 25] == 0x06
        && data[off + 26] == 0x7D
        && data[off + 30] == 0x04
        && is_valid_timeout_pair(&data[off + 1..off + 5], &data[off + 16..off + 20])
}

fn find_timeout_offset(data: &[u8]) -> Option<usize> {
    if is_pattern_at(data, RT_SPEAKER_OFFSET) {
        return Some(RT_SPEAKER_OFFSET);
    }
    (0..=data.len().saturating_sub(26)).find(|&i| is_pattern_at(data, i))
}

fn find_answer_timeout_offset(data: &[u8]) -> Option<usize> {
    if is_answer_pattern_at(data, ANSWER_NARRATION_OFFSET) {
        return Some(ANSWER_NARRATION_OFFSET);
    }
    (0..=data.len().saturating_sub(31)).find(|&i| is_answer_pattern_at(data, i))
}

pub fn get_game_timeout_seconds() -> Option<f32> {
    let path = get_foxtail_dll_path()?;
    if let Ok(mut file) = fs::File::open(&path) {
        let mut rt_buf = [0u8; 26];
        let mut ans_buf = [0u8; 31];
        if file.seek(SeekFrom::Start(RT_SPEAKER_OFFSET as u64)).is_ok()
            && file.read_exact(&mut rt_buf).is_ok()
            && is_pattern_at(&rt_buf, 0)
            && file.seek(SeekFrom::Start(ANSWER_NARRATION_OFFSET as u64)).is_ok()
            && file.read_exact(&mut ans_buf).is_ok()
            && is_answer_pattern_at(&ans_buf, 0)
        {
            let rt_sec = f32::from_le_bytes(rt_buf[1..5].try_into().ok()?);
            let ans_sec = f32::from_le_bytes(ans_buf[1..5].try_into().ok()?);
            return Some(rt_sec.min(ans_sec));
        }
    }
    let data = fs::read(&path).ok()?;
    let off = find_timeout_offset(&data)?;
    let rt_sec = f32::from_le_bytes(data[off + 1..off + 5].try_into().ok()?);
    if let Some(ans_off) = find_answer_timeout_offset(&data) {
        let ans_sec = f32::from_le_bytes(data[ans_off + 1..ans_off + 5].try_into().ok()?);
        return Some(rt_sec.min(ans_sec));
    }
    Some(rt_sec)
}

pub fn patch_foxtail_timeout(target_seconds: f32) -> Result<bool, String> {
    if is_dungeonbox_running() {
        return Err("DungeonBox is running".to_string());
    }
    let path = get_foxtail_dll_path().ok_or_else(|| "Foxtail.dll not found".to_string())?;
    let mut data = fs::read(&path).map_err(|e| format!("Failed to read Foxtail.dll: {e}"))?;
    let off = find_timeout_offset(&data)
        .ok_or_else(|| "RTSpeakerService timeout signature not found in Foxtail.dll".to_string())?;
    let ans_off = find_answer_timeout_offset(&data);

    let bak = get_foxtail_dll_bak_path().ok_or_else(|| "Backup path error".to_string())?;
    let mut backed_up = false;
    let bak_same_size = fs::metadata(&bak)
        .map(|m| m.len() == data.len() as u64)
        .unwrap_or(false);
    if !bak.exists() || !bak_same_size {
        fs::copy(&path, &bak).map_err(|e| format!("Failed to create Foxtail.dll.bak: {e}"))?;
        backed_up = true;
    }

    let fbytes = target_seconds.to_le_bytes();
    data[off + 1..off + 5].copy_from_slice(&fbytes);
    data[off + 11..off + 15].copy_from_slice(&fbytes);
    if let Some(aoff) = ans_off {
        data[aoff + 1..aoff + 5].copy_from_slice(&fbytes);
        data[aoff + 16..aoff + 20].copy_from_slice(&fbytes);
    }
    fs::write(&path, &data).map_err(|e| format!("Failed to write Foxtail.dll: {e}"))?;

    Ok(backed_up)
}

pub fn restore_foxtail_dll() -> Result<bool, String> {
    if is_dungeonbox_running() {
        return Err("DungeonBox is running".to_string());
    }
    let path = get_foxtail_dll_path().ok_or_else(|| "Foxtail.dll not found".to_string())?;
    let bak = get_foxtail_dll_bak_path().ok_or_else(|| "Backup path error".to_string())?;
    let same_size = fs::metadata(&bak)
        .ok()
        .zip(fs::metadata(&path).ok())
        .map(|(a, b)| a.len() == b.len())
        .unwrap_or(false);
    if same_size {
        fs::copy(&bak, &path).map_err(|e| format!("Failed to restore Foxtail.dll: {e}"))?;
        return Ok(true);
    }
    if bak.exists() {
        let _ = fs::remove_file(&bak);
    }
    patch_foxtail_timeout(5.0)?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_old_and_new_rt_speaker_signatures() {
        let old_sig: [u8; 26] = [
            0x22, 0x00, 0x00, 0xA0, 0x40, 0x22, 0x00, 0x00, 0xC0, 0x3F, 0x22, 0x00, 0x00, 0xA0,
            0x40, 0x03, 0x7B, 0xE3, 0x4D, 0x00, 0x04, 0x73, 0xC4, 0x12, 0x00, 0x06,
        ];
        let new_sig: [u8; 26] = [
            0x22, 0x00, 0x00, 0xA0, 0x40, 0x22, 0x00, 0x00, 0xC0, 0x3F, 0x22, 0x00, 0x00, 0xA0,
            0x40, 0x03, 0x7B, 0x41, 0x51, 0x00, 0x04, 0x73, 0xB0, 0x13, 0x00, 0x06,
        ];
        assert!(is_pattern_at(&old_sig, 0));
        assert!(is_pattern_at(&new_sig, 0));

        // Mismatched float pair should be rejected
        let mut mismatched = new_sig;
        mismatched[1..5].copy_from_slice(&15.0f32.to_le_bytes());
        assert!(!is_pattern_at(&mismatched, 0));
    }

    #[test]
    fn matches_old_and_new_answer_narration_signatures() {
        let old_sig: [u8; 31] = [
            0x22, 0x00, 0x00, 0xA0, 0x40, 0x22, 0x00, 0x00, 0xC0, 0x3F, 0x22, 0x00, 0x00, 0xA0,
            0x41, 0x22, 0x00, 0x00, 0xA0, 0x40, 0x14, 0x73, 0x7D, 0x12, 0x00, 0x06, 0x7D, 0xD7,
            0x65, 0x00, 0x04,
        ];
        let new_sig: [u8; 31] = [
            0x22, 0x00, 0x00, 0xA0, 0x40, 0x22, 0x00, 0x00, 0xC0, 0x3F, 0x22, 0x00, 0x00, 0xA0,
            0x41, 0x22, 0x00, 0x00, 0xA0, 0x40, 0x14, 0x73, 0x69, 0x13, 0x00, 0x06, 0x7D, 0x2B,
            0x6B, 0x00, 0x04,
        ];
        assert!(is_answer_pattern_at(&old_sig, 0));
        assert!(is_answer_pattern_at(&new_sig, 0));
    }

    #[test]
    fn detects_installed_foxtail_dll_if_present() {
        if let Some(path) = get_foxtail_dll_path() {
            if path.is_file() {
                let sec = get_game_timeout_seconds();
                assert!(sec.is_some(), "Expected Foxtail.dll timeout to be detected");
            }
        }
    }
}
