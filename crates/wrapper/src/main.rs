use dungeonbox_core::audio_utils::{fix_wav_header_sizes, strip_ssml};
use dungeonbox_core::cache::{cache_key, get_cached_wav, store_cached_wav};
use dungeonbox_core::config::{FishConfig, FishVoice, load_config, sanitize_ini_part};
use dungeonbox_core::metrics::append_metric;
use dungeonbox_core::sapi::{
    disable_stdio_inheritance, list_sapi_voices, play_wav_sync, speak_live_sapi, speak_to_file_sapi,
};
use dungeonbox_core::session_log::is_npc_line_from_session_log;
use std::ffi::c_void;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_DECOMPRESSION_FLAG_DEFLATE,
    WINHTTP_DECOMPRESSION_FLAG_GZIP, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DECOMPRESSION,
    WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};
use windows_core::{HSTRING, PCWSTR};

const VERSION_STRING: &str = "RTVoiceTTSWrapper - 2020.2.0";

fn main() -> ExitCode {
    disable_stdio_inheritance();
    let args: Vec<String> = std::env::args().collect();
    if args.len() <= 1 {
        println!("No arguments! Use '--help' as argument to see more details.");
        return ExitCode::from(1);
    }

    let code = match args[1].as_str() {
        "--version" => {
            println!("{VERSION_STRING}");
            0
        }
        "--help" => {
            print_help();
            0
        }
        "--voices" => list_voices(),
        "--speak" => speak(&args[2..], false),
        "--speakToFile" => speak(&args[2..], true),
        other => {
            eprintln!("Unknown argument: {other}");
            print_help();
            1
        }
    };

    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    ExitCode::from(code)
}

fn print_help() {
    println!("{VERSION_STRING}");
    println!(" ");
    println!("Arguments:");
    println!("----------");
    println!("--voices                 Returns all available voices.");
    println!(" ");
    println!("--speak                  Speaks a text with an optional rate, volume and voice.");
    println!("  -text <text>           Text to speak");
    println!("  -rate <rate>           Speed rate between -10 - 10 of the speaker (optional).");
    println!("  -volume <volume>       Volume between 0 - 100 of the speaker (optional).");
    println!("  -voice <voiceName>     Name of the voice for the speech (optional).");
    println!(" ");
    println!("--speakToFile            Speaks a text to a file with an optional rate, volume and voice.");
    println!("  -text <text>           Text to speak");
    println!("  -file <filePath>       Name of output file.");
    println!("  -rate <rate>           Speed rate between -10 - 10 of the speaker (optional).");
    println!("  -volume <volume>       Volume between 0 - 100 of the speaker (optional).");
    println!("  -voice <voiceName>     Name of the voice for the speech (optional).");
    println!(" ");
    println!("--version                Version of this application.");
    println!(" ");
    println!("--help                   This information.");
}

fn list_voices() -> u8 {
    let sapi_voices = match list_sapi_voices() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to enumerate SAPI5 voices: {e}");
            return 2;
        }
    };

    println!("@VOICES");
    for v in &sapi_voices {
        println!(
            "@VOICE:{}:{}:{}:{}:{}",
            sanitize_ini_part(&v.name),
            sanitize_ini_part(&v.description),
            sanitize_ini_part(&v.gender),
            sanitize_ini_part(&v.age),
            sanitize_ini_part(&v.culture)
        );
    }

    let fish = load_config();
    if !fish.api_key.trim().is_empty() {
        for fv in &fish.voices {
            let sname = sanitize_ini_part(&fv.name);
            println!(
                "@VOICE:{}:{} (Fish Audio):{}:Adult:{}",
                sname,
                sname,
                sanitize_ini_part(&fv.gender),
                sanitize_ini_part(&fv.culture)
            );
        }
    }

    println!("@DONE");
    0
}

fn speak(args: &[String], to_file: bool) -> u8 {
    let mut text: Option<String> = None;
    let mut file: Option<String> = None;
    let mut voice_name: Option<String> = None;
    let mut rate: Option<i32> = None;
    let mut volume: Option<u16> = None;

    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        if i + 1 >= args.len() {
            break;
        }
        let val = &args[i + 1];
        match key {
            "-text" => {
                text = Some(val.clone());
                i += 2;
            }
            "-file" => {
                file = Some(val.clone());
                i += 2;
            }
            "-voice" => {
                voice_name = Some(val.clone());
                i += 2;
            }
            "-rate" => {
                if let Ok(r) = val.parse::<i32>() {
                    rate = Some(r.clamp(-10, 10));
                }
                i += 2;
            }
            "-volume" => {
                if let Ok(v) = val.parse::<i32>() {
                    volume = Some(v.clamp(0, 100) as u16);
                }
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    let Some(text) = text.filter(|s| !s.is_empty()) else {
        eprintln!("Missing -text argument.");
        return 1;
    };

    if to_file && file.as_deref().map(str::is_empty).unwrap_or(true) {
        eprintln!("Missing -file argument.");
        return 1;
    }

    let fish = load_config();
    if !fish.npc_voice.trim().is_empty() {
        let clean = strip_ssml(&text);
        if is_npc_line_from_session_log(&clean) {
            voice_name = Some(fish.npc_voice.clone());
        }
    }

    if let Some(ref target_voice) = voice_name {
        if let Some(fv) = find_fish_voice(&fish, target_voice) {
            if fish.api_key.trim().is_empty() {
                eprintln!("Fish Audio API key is not configured.");
                if !fish.fallback_voice.trim().is_empty() {
                    eprintln!("Using fallback SAPI5 voice: {}", fish.fallback_voice);
                    return speak_sapi(&text, file.as_deref(), Some(&fish.fallback_voice), rate, volume, to_file);
                }
                return 255;
            }
            return speak_fish_audio(&fish, fv, &text, file.as_deref(), rate, volume, to_file);
        }
    }

    speak_sapi(&text, file.as_deref(), voice_name.as_deref(), rate, volume, to_file)
}

fn find_fish_voice<'a>(fish: &'a FishConfig, target: &str) -> Option<&'a FishVoice> {
    for fv in &fish.voices {
        let sname = sanitize_ini_part(&fv.name);
        let desc = format!("{sname} (Fish Audio)");
        if fv.name.eq_ignore_ascii_case(target)
            || sname.eq_ignore_ascii_case(target)
            || desc.eq_ignore_ascii_case(target)
        {
            return Some(fv);
        }
    }
    None
}

fn speak_fish_audio(
    fish: &FishConfig,
    voice: &FishVoice,
    text: &str,
    file: Option<&str>,
    rate: Option<i32>,
    volume: Option<u16>,
    to_file: bool,
) -> u8 {
    let mut clean_text = strip_ssml(text);
    if clean_text.is_empty() {
        clean_text = text.to_string();
    }

    let start = Instant::now();
    let key = cache_key(&voice.name, &fish.model, &clean_text);

    if fish.cache_enabled {
        if let Some(cached_wav) = get_cached_wav(&key) {
            let elapsed_ms = start.elapsed().as_millis() as u64;
            append_metric("fish", &voice.name, elapsed_ms, true, true);
            return emit_wav_output(&cached_wav, text, file, to_file);
        }
    }

    let timeout_ms = fish.timeout_ms.clamp(1000, 30000) as i32;
    let json_body = build_fish_json(&clean_text, voice.reference_id.trim());

    let mut err_msg: Option<String> = None;
    let mut wav_bytes: Option<Vec<u8>> = None;

    match post_fish_audio_winhttp(
        fish.api_key.trim(),
        fish.model.trim(),
        json_body.as_bytes(),
        timeout_ms,
    ) {
        Ok((status, mut buf)) => {
            if (200..300).contains(&status) {
                if buf.is_empty() {
                    err_msg = Some("Fish Audio returned an empty audio response.".to_string());
                } else {
                    fix_wav_header_sizes(&mut buf);
                    wav_bytes = Some(buf);
                }
            } else {
                let body_str = String::from_utf8_lossy(&buf);
                err_msg = Some(format!("Fish Audio API error: {status}: {body_str}"));
            }
        }
        Err(e) => {
            err_msg = Some(format!("Fish Audio request failed: {e}"));
        }
    }

    let elapsed_ms = start.elapsed().as_millis() as u64;

    if let Some(wav) = wav_bytes {
        if fish.cache_enabled {
            store_cached_wav(&key, &wav);
        }
        append_metric("fish", &voice.name, elapsed_ms, true, false);
        return emit_wav_output(&wav, text, file, to_file);
    }

    append_metric("fish", &voice.name, elapsed_ms, false, false);
    if let Some(msg) = err_msg {
        eprintln!("{msg}");
    }

    if !fish.fallback_voice.trim().is_empty() {
        eprintln!("Using fallback SAPI5 voice: {}", fish.fallback_voice);
        return speak_sapi(text, file, Some(&fish.fallback_voice), rate, volume, to_file);
    }

    // Return non-zero error (exit code 44 fits u8 and signals failure to Crosstales)
    44
}

fn emit_wav_output(wav: &[u8], text: &str, file: Option<&str>, to_file: bool) -> u8 {
    if to_file {
        let Some(file_str) = file else {
            return 1;
        };
        let path = Path::new(file_str);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        println!("@SPEAKTOFILE");
        println!("Speech text: '{text}'");
        println!("@STARTED");
        if let Err(e) = std::fs::write(path, wav) {
            eprintln!("Failed to write WAV file: {e}");
            return 44;
        }
        println!("@DONE");
        println!("{file_str}");
        0
    } else {
        let temp_wav: PathBuf = std::env::temp_dir().join(format!(
            "fish_speak_{}.wav",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        if let Err(e) = std::fs::write(&temp_wav, wav) {
            eprintln!("Failed to write temp WAV: {e}");
            return 44;
        }
        println!("@SPEAK");
        println!("Speech text: '{text}'");
        println!("@STARTED");
        let _ = play_wav_sync(&temp_wav);
        let _ = std::fs::remove_file(&temp_wav);
        println!("@DONE");
        0
    }
}

fn speak_sapi(
    text: &str,
    file: Option<&str>,
    voice_name: Option<&str>,
    rate: Option<i32>,
    volume: Option<u16>,
    to_file: bool,
) -> u8 {
    let start = Instant::now();
    let vlabel = voice_name.unwrap_or("SAPI5");

    if to_file {
        let Some(file_str) = file else {
            return 1;
        };
        let path = Path::new(file_str);
        println!("@SPEAKTOFILE");
        println!("Speech text: '{text}'");
        println!("@STARTED");
        match speak_to_file_sapi(text, path, voice_name, rate, volume) {
            Ok(()) => {
                append_metric("sapi", vlabel, start.elapsed().as_millis() as u64, true, false);
                println!("@DONE");
                println!("{file_str}");
                0
            }
            Err(e) => {
                append_metric("sapi", vlabel, start.elapsed().as_millis() as u64, false, false);
                eprintln!("{e}");
                44
            }
        }
    } else {
        println!("@SPEAK");
        println!("Speech text: '{text}'");
        println!("@STARTED");
        match speak_live_sapi(text, voice_name, rate, volume) {
            Ok(()) => {
                append_metric("sapi", vlabel, start.elapsed().as_millis() as u64, true, false);
                println!("@DONE");
                0
            }
            Err(e) => {
                append_metric("sapi", vlabel, start.elapsed().as_millis() as u64, false, false);
                eprintln!("{e}");
                44
            }
        }
    }
}

fn push_json_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

fn build_fish_json(text: &str, reference_id: &str) -> String {
    let mut out = String::with_capacity(text.len() + 96);
    out.push_str("{\"text\":\"");
    push_json_escaped(&mut out, text);
    out.push('"');
    if !reference_id.is_empty() {
        out.push_str(",\"reference_id\":\"");
        push_json_escaped(&mut out, reference_id);
        out.push('"');
    }
    out.push_str(",\"format\":\"wav\"}");
    out
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn post_fish_audio_winhttp(
    api_key: &str,
    model: &str,
    body: &[u8],
    timeout_ms: i32,
) -> Result<(u16, Vec<u8>), String> {
    unsafe {
        let agent = HSTRING::from("RTVoiceTTSWrapper/2.0");
        let h_session = WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            return Err(format!("WinHttpOpen failed: {:?}", windows_core::Error::from_thread()));
        }
        let session = WinHttpHandle(h_session);

        let _ = WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms);
        let http2_flag: u32 = WINHTTP_PROTOCOL_FLAG_HTTP2;
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
            Some(&http2_flag.to_ne_bytes()),
        );
        let decomp_flag: u32 = WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE;
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_DECOMPRESSION,
            Some(&decomp_flag.to_ne_bytes()),
        );

        let host = HSTRING::from("api.fish.audio");
        let h_connect = WinHttpConnect(session.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0);
        if h_connect.is_null() {
            return Err(format!("WinHttpConnect failed: {:?}", windows_core::Error::from_thread()));
        }
        let connect = WinHttpHandle(h_connect);

        let verb = HSTRING::from("POST");
        let path = HSTRING::from("/v1/tts");
        let h_request = WinHttpOpenRequest(
            connect.0,
            &verb,
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_request.is_null() {
            return Err(format!("WinHttpOpenRequest failed: {:?}", windows_core::Error::from_thread()));
        }
        let request = WinHttpHandle(h_request);

        let mut headers = format!("Authorization: Bearer {api_key}\r\nContent-Type: application/json\r\n");
        if !model.is_empty() {
            headers.push_str(&format!("model: {model}\r\n"));
        }
        let headers_w: Vec<u16> = headers.encode_utf16().collect();
        WinHttpAddRequestHeaders(
            request.0,
            &headers_w,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        )
        .map_err(|e| format!("WinHttpAddRequestHeaders failed: {e}"))?;

        let body_len = u32::try_from(body.len()).map_err(|_| "Request body too large".to_string())?;
        WinHttpSendRequest(
            request.0,
            None,
            Some(body.as_ptr() as *const c_void),
            body_len,
            body_len,
            0,
        )
        .map_err(|e| format!("WinHttpSendRequest failed: {e}"))?;

        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| format!("WinHttpReceiveResponse failed: {e}"))?;

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("WinHttpQueryHeaders failed: {e}"))?;

        let mut response_bytes = Vec::new();
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(request.0, &mut avail)
                .map_err(|e| format!("WinHttpQueryDataAvailable failed: {e}"))?;
            if avail == 0 {
                break;
            }
            let prev_len = response_bytes.len();
            response_bytes.resize(prev_len + avail as usize, 0);
            let mut read: u32 = 0;
            WinHttpReadData(
                request.0,
                response_bytes[prev_len..].as_mut_ptr() as *mut c_void,
                avail,
                &mut read,
            )
            .map_err(|e| format!("WinHttpReadData failed: {e}"))?;
            response_bytes.truncate(prev_len + read as usize);
            if read == 0 {
                break;
            }
        }

        Ok((status_code as u16, response_bytes))
    }
}
