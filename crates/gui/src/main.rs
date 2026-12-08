#![windows_subsystem = "windows"]

mod d2d;
mod dialogs;
mod i18n;
mod theme;
mod widgets;
mod window;
mod worker;

use std::process::ExitCode;

use dungeonbox_core::wrapper_deploy::{
    WrapperState, check_wrapper_state, install_wrapper_bytes, restore_wrapper,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

pub const EMBEDDED_WRAPPER: &[u8] =
    include_bytes!("../../../target/release/RTVoiceTTSWrapper.exe");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        let cmd = args[1].trim().to_ascii_lowercase();
        let code = match cmd.as_str() {
            "--check" => {
                if check_wrapper_state(EMBEDDED_WRAPPER) == WrapperState::Installed {
                    0
                } else {
                    1
                }
            }
            "--install" => {
                if check_wrapper_state(EMBEDDED_WRAPPER) != WrapperState::Installed
                    && install_wrapper_bytes(EMBEDDED_WRAPPER).is_err()
                {
                    return ExitCode::from(1);
                }
                if check_wrapper_state(EMBEDDED_WRAPPER) == WrapperState::Installed {
                    0
                } else {
                    1
                }
            }
            "--restore" => {
                if restore_wrapper(EMBEDDED_WRAPPER).is_ok() {
                    0
                } else {
                    1
                }
            }
            _ => 2,
        };
        return ExitCode::from(code);
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let exit = window::run_app(EMBEDDED_WRAPPER);

    unsafe {
        CoUninitialize();
    }

    if exit == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
