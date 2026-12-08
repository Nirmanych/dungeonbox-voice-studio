use std::path::Path;
use windows::Win32::Foundation::{HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
use windows::Win32::Globalization::LCIDToLocaleName;
use windows::Win32::Media::Audio::{
    PlaySoundW, SND_FILENAME, SND_NODEFAULT, SND_SYNC, WAVE_FORMAT_PCM, WAVEFORMATEX,
};
use windows::Win32::Media::Speech::{
    IEnumSpObjectTokens, ISpObjectToken, ISpObjectTokenCategory, ISpStream, ISpVoice,
    SPCAT_VOICES, SPF_DEFAULT, SPFM_CREATE_ALWAYS, SpObjectTokenCategory, SpStream, SpVoice,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
use windows::core::{GUID, PCWSTR, PWSTR};

pub fn disable_stdio_inheritance() {
    unsafe {
        if let Ok(h_out) = GetStdHandle(STD_OUTPUT_HANDLE) {
            if !h_out.is_invalid() {
                let _ = SetHandleInformation(h_out, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
        }
        if let Ok(h_err) = GetStdHandle(STD_ERROR_HANDLE) {
            if !h_err.is_invalid() {
                let _ = SetHandleInformation(h_err, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
        }
    }
}

// SPDFID_WaveFormatEx = {C31ADBAE-527F-4ff5-A230-F62BB61FF70C}
const SPDFID_WAVE_FORMAT_EX: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);

#[derive(Debug, Clone)]
pub struct SapiVoiceInfo {
    pub name: String,
    pub description: String,
    pub gender: String,
    pub age: String,
    pub culture: String,
    pub vendor: String,
    pub id: String,
    pub is_silero: bool,
}

fn ensure_com_initialized() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn pwstr_to_string_and_free(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { ptr.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(ptr.as_ptr().cast())) };
    s
}

unsafe fn get_token_string_value(token: &ISpObjectToken, key: &str) -> String {
    let wkey = wide_null(key);
    if let Ok(ptr) = unsafe { token.GetStringValue(PCWSTR(wkey.as_ptr())) } {
        unsafe { pwstr_to_string_and_free(ptr) }
    } else {
        String::new()
    }
}

unsafe fn get_token_attr(token: &ISpObjectToken, attr: &str) -> String {
    let attr_key_w = wide_null("Attributes");
    let Ok(attr_key) = (unsafe { token.OpenKey(PCWSTR(attr_key_w.as_ptr())) }) else {
        return String::new();
    };
    let wattr = wide_null(attr);
    if let Ok(ptr) = unsafe { attr_key.GetStringValue(PCWSTR(wattr.as_ptr())) } {
        unsafe { pwstr_to_string_and_free(ptr) }
    } else {
        String::new()
    }
}

fn lcid_hex_to_culture(lang_attr: &str) -> String {
    let first = lang_attr
        .split([';', ',', ' '])
        .find(|s| !s.is_empty())
        .unwrap_or("");
    if let Ok(lcid) = u32::from_str_radix(first, 16) {
        let mut buf = [0u16; 85];
        let len = unsafe { LCIDToLocaleName(lcid, Some(&mut buf), 0) };
        if len > 1 {
            let s = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            if !s.is_empty() {
                return s;
            }
        }
    }
    "en-US".to_string()
}

fn enumerate_voice_tokens() -> Result<Vec<(ISpObjectToken, SapiVoiceInfo)>, String> {
    unsafe {
        let cat: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)
                .map_err(|e| format!("CoCreateInstance(SpObjectTokenCategory) failed: {e}"))?;
        cat.SetId(SPCAT_VOICES, false)
            .map_err(|e| format!("SetId(SPCAT_VOICES) failed: {e}"))?;
        let enum_tokens: IEnumSpObjectTokens = cat
            .EnumTokens(PCWSTR::null(), PCWSTR::null())
            .map_err(|e| format!("EnumTokens failed: {e}"))?;

        let mut results = Vec::new();
        loop {
            let mut fetched: u32 = 0;
            let mut token: Option<ISpObjectToken> = None;
            let hr = enum_tokens.Next(1, &mut token, Some(&mut fetched));
            if hr.is_err() || fetched == 0 {
                break;
            }
            let Some(token) = token else {
                break;
            };

            let id = if let Ok(id_ptr) = token.GetId() {
                pwstr_to_string_and_free(id_ptr)
            } else {
                String::new()
            };

            let mut desc = get_token_string_value(&token, "");
            let mut name = get_token_attr(&token, "Name");
            if name.is_empty() {
                name = desc.clone();
            }
            if desc.is_empty() {
                desc = name.clone();
            }
            if name.is_empty() {
                continue;
            }

            let mut gender = get_token_attr(&token, "Gender");
            if gender.is_empty() {
                gender = "Neutral".to_string();
            }
            let mut age = get_token_attr(&token, "Age");
            if age.is_empty() {
                age = "Adult".to_string();
            }
            let lang_attr = get_token_attr(&token, "Language");
            let culture = lcid_hex_to_culture(&lang_attr);
            let vendor = get_token_attr(&token, "Vendor");
            let is_silero = vendor.to_ascii_lowercase().contains("silero")
                || id.to_ascii_lowercase().contains("silero");

            let info = SapiVoiceInfo {
                name,
                description: desc,
                gender,
                age,
                culture,
                vendor,
                id,
                is_silero,
            };
            results.push((token, info));
        }

        Ok(results)
    }
}

pub fn list_sapi_voices() -> Result<Vec<SapiVoiceInfo>, String> {
    ensure_com_initialized();
    let pairs = enumerate_voice_tokens()?;
    Ok(pairs.into_iter().map(|(_, info)| info).collect())
}

fn find_matching_token(
    pairs: Vec<(ISpObjectToken, SapiVoiceInfo)>,
    target: &str,
) -> Option<ISpObjectToken> {
    let mut partial: Option<ISpObjectToken> = None;
    for (token, info) in pairs {
        if info.name.eq_ignore_ascii_case(target)
            || info.description.eq_ignore_ascii_case(target)
        {
            return Some(token);
        }
        if partial.is_none() {
            let t_low = target.to_lowercase();
            if info.name.to_lowercase().contains(&t_low)
                || info.description.to_lowercase().contains(&t_low)
            {
                partial = Some(token);
            }
        }
    }
    partial
}

pub fn speak_to_file_sapi(
    text: &str,
    file_path: &Path,
    voice_name: Option<&str>,
    rate: Option<i32>,
    volume: Option<u16>,
) -> Result<(), String> {
    ensure_com_initialized();
    unsafe {
        let sp_voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)
            .map_err(|e| format!("CoCreateInstance(SpVoice) failed: {e}"))?;

        if let Some(vname) = voice_name.filter(|s| !s.trim().is_empty()) {
            let pairs = enumerate_voice_tokens()?;
            let token = find_matching_token(pairs, vname)
                .ok_or_else(|| format!("SAPI5 voice not found: {vname}"))?;
            sp_voice
                .SetVoice(&token)
                .map_err(|e| format!("ISpVoice::SetVoice failed: {e}"))?;
        }

        if let Some(r) = rate {
            let _ = sp_voice.SetRate(r.clamp(-10, 10));
        }
        if let Some(v) = volume {
            let _ = sp_voice.SetVolume(v.min(100));
        }

        if let Some(parent) = file_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }

        let sp_stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)
            .map_err(|e| format!("CoCreateInstance(SpStream) failed: {e}"))?;
        let wpath = wide_null(&file_path.to_string_lossy());
        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: 22050,
            nAvgBytesPerSec: 22050 * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        sp_stream
            .BindToFile(
                PCWSTR(wpath.as_ptr()),
                SPFM_CREATE_ALWAYS,
                Some(&SPDFID_WAVE_FORMAT_EX),
                Some(&wfx),
                0,
            )
            .map_err(|e| format!("ISpStream::BindToFile failed: {e}"))?;

        sp_voice
            .SetOutput(&sp_stream, true)
            .map_err(|e| format!("ISpVoice::SetOutput failed: {e}"))?;

        let wtext = wide_null(text);
        sp_voice
            .Speak(PCWSTR(wtext.as_ptr()), SPF_DEFAULT.0 as u32, None)
            .map_err(|e| format!("ISpVoice::Speak failed: {e}"))?;

        let _ = sp_stream.Close();
        Ok(())
    }
}

pub fn speak_live_sapi(
    text: &str,
    voice_name: Option<&str>,
    rate: Option<i32>,
    volume: Option<u16>,
) -> Result<(), String> {
    ensure_com_initialized();
    unsafe {
        let sp_voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)
            .map_err(|e| format!("CoCreateInstance(SpVoice) failed: {e}"))?;

        if let Some(vname) = voice_name.filter(|s| !s.trim().is_empty()) {
            let pairs = enumerate_voice_tokens()?;
            let token = find_matching_token(pairs, vname)
                .ok_or_else(|| format!("SAPI5 voice not found: {vname}"))?;
            sp_voice
                .SetVoice(&token)
                .map_err(|e| format!("ISpVoice::SetVoice failed: {e}"))?;
        }

        if let Some(r) = rate {
            let _ = sp_voice.SetRate(r.clamp(-10, 10));
        }
        if let Some(v) = volume {
            let _ = sp_voice.SetVolume(v.min(100));
        }

        let wtext = wide_null(text);
        sp_voice
            .Speak(PCWSTR(wtext.as_ptr()), SPF_DEFAULT.0 as u32, None)
            .map_err(|e| format!("ISpVoice::Speak failed: {e}"))?;
        Ok(())
    }
}

pub fn play_wav_sync(path: &Path) -> Result<(), String> {
    let wpath = wide_null(&path.to_string_lossy());
    let ok = unsafe { PlaySoundW(PCWSTR(wpath.as_ptr()), None, SND_FILENAME | SND_SYNC | SND_NODEFAULT) };
    if ok.as_bool() {
        Ok(())
    } else {
        Err("PlaySoundW failed".to_string())
    }
}
