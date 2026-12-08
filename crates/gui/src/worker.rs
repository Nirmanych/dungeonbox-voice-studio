use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use dungeonbox_core::cache::{cache_stats, clear_cache};
use dungeonbox_core::config::{FishConfig, load_config};
use dungeonbox_core::foxtail_patch::{
    get_game_timeout_seconds, is_dungeonbox_running, patch_foxtail_timeout, restore_foxtail_dll,
};
use dungeonbox_core::metrics::{MetricRecord, read_recent_metrics};
use dungeonbox_core::playerprefs::{
    get_current_narrator_voice, is_cloud_ai_tts_disabled, set_cloud_ai_tts_disabled,
};
use dungeonbox_core::sapi::{list_sapi_voices, play_wav_sync};
use dungeonbox_core::steam::resolve_game_directory;
use dungeonbox_core::wrapper_deploy::{
    WrapperState, check_wrapper_state, install_wrapper_bytes, restore_wrapper, target_wrapper_path,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_WORKER: u32 = WM_APP + 1;
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct AppSnapshot {
    pub cfg: FishConfig,
    pub wrapper_state: WrapperState,
    pub dll_timeout: Option<f32>,
    pub cloud_disabled: bool,
    pub game_running: bool,
    pub game_dir: Option<String>,
    pub silero_count: usize,
    pub local_voices: Vec<String>,
    pub current_narrator: String,
    pub metrics: Vec<MetricRecord>,
    pub cache_files: usize,
    pub cache_bytes: u64,
}

pub enum WorkerCmd {
    RefreshAll,
    OneClickInstall,
    RestoreAll,
    ToggleWrapper(bool),
    TogglePatch(bool),
    ToggleCloud(bool),
    ClearCache,
    PreviewVoice { voice: String, phrase: String },
    TestWrapperVoices,
}

pub enum WorkerEvent {
    Refreshed(AppSnapshot),
    Log(String),
    PreviewFinished { msg: String, snapshot: AppSnapshot },
    WrapperVoicesResult(String, AppSnapshot),
}

pub struct WorkerHandle {
    pub tx: Sender<WorkerCmd>,
    pub rx: Receiver<WorkerEvent>,
}

fn collect_snapshot(embedded_wrapper: &[u8]) -> AppSnapshot {
    let cfg = load_config();
    let wrapper_state = check_wrapper_state(embedded_wrapper);
    let dll_timeout = get_game_timeout_seconds();
    let cloud_disabled = is_cloud_ai_tts_disabled();
    let game_running = is_dungeonbox_running();
    let game_dir = resolve_game_directory().map(|p| p.to_string_lossy().into_owned());
    let current_narrator = get_current_narrator_voice();
    let metrics = read_recent_metrics();
    let (cache_files, cache_bytes) = cache_stats();

    let mut silero_count = 0usize;
    let mut local_voices = Vec::new();
    if let Ok(list) = list_sapi_voices() {
        let mut seen = HashSet::new();
        for v in list {
            if v.is_silero {
                silero_count += 1;
            }
            if seen.insert(v.name.to_ascii_lowercase()) {
                local_voices.push(v.name);
            }
        }
    }

    AppSnapshot {
        cfg,
        wrapper_state,
        dll_timeout,
        cloud_disabled,
        game_running,
        game_dir,
        silero_count,
        local_voices,
        current_narrator,
        metrics,
        cache_files,
        cache_bytes,
    }
}

fn active_wrapper_path(embedded_wrapper: &[u8]) -> std::path::PathBuf {
    let t = target_wrapper_path();
    if t.is_file() {
        return t;
    }
    let local = dungeonbox_core::config::app_data_dir().join("RTVoiceTTSWrapper.exe");
    if local.is_file() {
        return local;
    }
    let _ = install_wrapper_bytes(embedded_wrapper);
    target_wrapper_path()
}

pub fn spawn_worker(hwnd_raw: usize, embedded_wrapper: &'static [u8]) -> WorkerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

    thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let notify = || {
            let hwnd = HWND(hwnd_raw as *mut _);
            let _ = PostMessageW(Some(hwnd), WM_APP_WORKER, WPARAM(0), LPARAM(0));
        };

        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                WorkerCmd::RefreshAll => {
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::OneClickInstall => {
                    match install_wrapper_bytes(embedded_wrapper) {
                        Ok(true) => {
                            let _ = evt_tx.send(WorkerEvent::Log(
                                "Wrapper installed (backup .bak created).".to_string(),
                            ));
                        }
                        Ok(false) => {
                            let _ = evt_tx.send(WorkerEvent::Log("Wrapper installed.".to_string()));
                        }
                        Err(e) => {
                            let _ = evt_tx.send(WorkerEvent::Log(format!("Wrapper error: {e}")));
                        }
                    }

                    match set_cloud_ai_tts_disabled(true) {
                        Ok(()) => {
                            let _ = evt_tx.send(WorkerEvent::Log(
                                "Cloud TTS disabled (USE_AI_TTS = 0).".to_string(),
                            ));
                        }
                        Err(e) => {
                            let _ = evt_tx.send(WorkerEvent::Log(format!("USE_AI_TTS error: {e}")));
                        }
                    }

                    if is_dungeonbox_running() {
                        let _ = evt_tx.send(WorkerEvent::Log(
                            "DungeonBox is running — close game to patch Foxtail.dll.".to_string(),
                        ));
                    } else {
                        match patch_foxtail_timeout(15.0) {
                            Ok(_) => {
                                let _ = evt_tx.send(WorkerEvent::Log(
                                    "Foxtail.dll patched to 15.0s.".to_string(),
                                ));
                            }
                            Err(e) => {
                                let _ = evt_tx
                                    .send(WorkerEvent::Log(format!("Foxtail.dll patch: {e}")));
                            }
                        }
                    }

                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::RestoreAll => {
                    match restore_wrapper(embedded_wrapper) {
                        Ok(_) => {
                            let _ = evt_tx.send(WorkerEvent::Log("Wrapper restored.".to_string()));
                        }
                        Err(e) => {
                            let _ = evt_tx
                                .send(WorkerEvent::Log(format!("Wrapper restore error: {e}")));
                        }
                    }
                    let _ = set_cloud_ai_tts_disabled(false);
                    let _ = evt_tx.send(WorkerEvent::Log("USE_AI_TTS = 1.".to_string()));
                    if is_dungeonbox_running() {
                        let _ = evt_tx.send(WorkerEvent::Log(
                            "Close DungeonBox to restore Foxtail.dll.".to_string(),
                        ));
                    } else {
                        match restore_foxtail_dll() {
                            Ok(_) => {
                                let _ = evt_tx
                                    .send(WorkerEvent::Log("Foxtail.dll restored.".to_string()));
                            }
                            Err(e) => {
                                let _ = evt_tx
                                    .send(WorkerEvent::Log(format!("Foxtail.dll restore: {e}")));
                            }
                        }
                    }
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::ToggleWrapper(next) => {
                    let msg = if next {
                        match install_wrapper_bytes(embedded_wrapper) {
                            Ok(_) => "Wrapper installed.".to_string(),
                            Err(e) => format!("Wrapper error: {e}"),
                        }
                    } else {
                        match restore_wrapper(embedded_wrapper) {
                            Ok(_) => "Wrapper restored.".to_string(),
                            Err(e) => format!("Wrapper error: {e}"),
                        }
                    };
                    let _ = evt_tx.send(WorkerEvent::Log(msg));
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::TogglePatch(next) => {
                    let msg = if next {
                        match patch_foxtail_timeout(15.0) {
                            Ok(_) => "Foxtail.dll patched to 15.0s.".to_string(),
                            Err(e) => format!("Foxtail.dll error: {e}"),
                        }
                    } else {
                        match restore_foxtail_dll() {
                            Ok(_) => "Foxtail.dll restored (5.0s).".to_string(),
                            Err(e) => format!("Foxtail.dll error: {e}"),
                        }
                    };
                    let _ = evt_tx.send(WorkerEvent::Log(msg));
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::ToggleCloud(disable_cloud) => {
                    let msg = match set_cloud_ai_tts_disabled(disable_cloud) {
                        Ok(()) => {
                            if disable_cloud {
                                "Cloud TTS disabled (USE_AI_TTS = 0).".to_string()
                            } else {
                                "Cloud TTS enabled (USE_AI_TTS = 1).".to_string()
                            }
                        }
                        Err(e) => format!("USE_AI_TTS error: {e}"),
                    };
                    let _ = evt_tx.send(WorkerEvent::Log(msg));
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::ClearCache => {
                    let msg = match clear_cache() {
                        Ok(n) => format!("Cleared {n} cached WAV files."),
                        Err(e) => e,
                    };
                    let _ = evt_tx.send(WorkerEvent::Log(msg));
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::Refreshed(snap));
                    notify();
                }
                WorkerCmd::PreviewVoice { voice, phrase } => {
                    let wrapper = active_wrapper_path(embedded_wrapper);
                    let temp_wav = std::env::temp_dir().join(format!(
                        "db_preview_{}.wav",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_nanos())
                            .unwrap_or(0)
                    ));
                    let mut cmd = Command::new(&wrapper);
                    cmd.args([
                        "--speakToFile",
                        "-text",
                        &phrase,
                        "-file",
                        &temp_wav.to_string_lossy(),
                        "-voice",
                        &voice,
                    ]);
                    cmd.creation_flags(CREATE_NO_WINDOW);
                    let msg = match cmd.output() {
                        Ok(out) => {
                            let code = out.status.code().unwrap_or(-1);
                            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            if code == 0 && temp_wav.is_file() {
                                let _ = play_wav_sync(&temp_wav);
                            }
                            let _ = std::fs::remove_file(&temp_wav);
                            if code == 0 {
                                "Preview complete.".to_string()
                            } else {
                                format!("Preview failed (code {code}): {stderr}")
                            }
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&temp_wav);
                            format!("Failed to run wrapper: {e}")
                        }
                    };
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::PreviewFinished {
                        msg,
                        snapshot: snap,
                    });
                    notify();
                }
                WorkerCmd::TestWrapperVoices => {
                    let wrapper = active_wrapper_path(embedded_wrapper);
                    let mut cmd = Command::new(&wrapper);
                    cmd.arg("--voices");
                    cmd.creation_flags(CREATE_NO_WINDOW);
                    let res = match cmd.output() {
                        Ok(out) => {
                            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            if stderr.is_empty() {
                                stdout
                            } else if stdout.is_empty() {
                                stderr
                            } else {
                                format!("{stdout}\n{stderr}")
                            }
                        }
                        Err(e) => format!("Failed to run --voices: {e}"),
                    };
                    let snap = collect_snapshot(embedded_wrapper);
                    let _ = evt_tx.send(WorkerEvent::WrapperVoicesResult(res, snap));
                    notify();
                }
            }
        }
        CoUninitialize();
    });

    WorkerHandle {
        tx: cmd_tx,
        rx: evt_rx,
    }
}
