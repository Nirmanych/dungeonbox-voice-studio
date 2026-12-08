use std::collections::HashSet;
use std::time::Instant;

use dungeonbox_core::config::{
    FishConfig, FishVoice, Language, ThemeMode, export_voices, import_voices, load_config,
    save_config,
};
use dungeonbox_core::metrics::MetricRecord;
use dungeonbox_core::playerprefs::set_narrator_voice;
use dungeonbox_core::steam::is_valid_game_dir;
use dungeonbox_core::wrapper_deploy::WrapperState;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, HBRUSH, InvalidateRect, PAINTSTRUCT,
    ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, AdjustWindowRectExForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{BOOL, HSTRING, PCWSTR};

use crate::d2d::{AlignH, AlignV, D2DRenderer};
use crate::dialogs::{pick_folder, pick_ini_file, save_ini_file};
use crate::i18n::{Strings, strings};
use crate::theme::{Palette, palette};
use crate::widgets::{Rect, SelectBox, SwitchAnims, TextInput, lerp_color};
use crate::worker::{AppSnapshot, WorkerCmd, WorkerEvent, WorkerHandle, spawn_worker};

const ANIM_TIMER_ID: usize = 1;
const TITLEBAR_H: f32 = 38.0;
const SIDEBAR_W: f32 = 200.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Voices,
    Fish,
    Logs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BtnVariant {
    Primary,
    Secondary,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionId {
    WinMinimize,
    WinClose,
    NavOverview,
    NavVoices,
    NavFish,
    NavLogs,
    ToggleLang,
    ToggleTheme,
    SwitchWrapper,
    SwitchPatch,
    SwitchCloud,
    BrowseGameDir,
    OneClickInstall,
    RestoreAll,
    SelectPrimary,
    TestPrimary,
    ApplyPrimary,
    SelectNpc,
    TestNpc,
    SaveNpc,
    SelectFallback,
    InputTimeout,
    SaveFallback,
    InputApiKey,
    SelectModel,
    SaveFishAuth,
    ExportPack,
    ImportPack,
    InputVoiceName,
    InputVoiceRef,
    SelectCulture,
    SelectGender,
    AddFishVoice,
    InputTestPhrase,
    TestFishVoice(usize),
    EditFishVoice(usize),
    InputEditVoiceName,
    SaveEditFishVoice,
    CancelEditFishVoice,
    DeleteFishVoice(usize),
    SwitchCache,
    ClearCache,
    TestVoicesCli,
    ClearLog,
}

#[derive(Clone)]
struct HitItem {
    id: ActionId,
    rect: Rect,
}

pub struct AppWindow {
    hwnd: HWND,
    dpi: f32,
    width_dip: f32,
    height_dip: f32,
    d2d: Option<D2DRenderer>,
    worker: Option<WorkerHandle>,

    page: Page,
    cfg: FishConfig,
    wrapper_state: WrapperState,
    dll_timeout: Option<f32>,
    cloud_disabled: bool,
    game_running: bool,
    game_dir: Option<String>,
    silero_count: usize,
    local_voices: Vec<String>,
    current_narrator: String,
    metrics: Vec<MetricRecord>,
    cache_files: usize,
    cache_bytes: u64,
    logs: Vec<String>,
    busy_preview: bool,
    busy_worker: bool,

    // Inputs & Selects
    timeout_input: TextInput,
    api_key_input: TextInput,
    voice_name_input: TextInput,
    voice_ref_input: TextInput,
    test_phrase_input: TextInput,
    editing_voice_idx: Option<usize>,
    edit_voice_name_input: TextInput,

    primary_select: SelectBox,
    npc_select: SelectBox,
    fallback_select: SelectBox,
    model_select: SelectBox,
    culture_select: SelectBox,
    gender_select: SelectBox,

    // Scroll & interaction state
    content_scroll_y: f32,
    content_max_scroll: f32,
    content_clip_rect: Rect,
    voice_list_scroll_y: f32,
    voice_list_max_scroll: f32,
    voice_list_rect: Rect,
    log_scroll_y: f32,
    log_max_scroll: f32,
    log_rect: Rect,

    mouse_x: f32,
    mouse_y: f32,
    hovered: Option<ActionId>,
    pressed: Option<ActionId>,
    tracking_leave: bool,
    hits: Vec<HitItem>,
    chart_bars: Vec<(Rect, MetricRecord)>,
    hovered_bar: Option<usize>,

    switches: SwitchAnims,
    anim_timer_active: bool,
    last_frame: Instant,
}

impl AppWindow {
    fn new(hwnd: HWND) -> Self {
        let cfg = load_config();
        let s = strings(cfg.language);
        let models = vec![
            "s2.1-pro-free".to_string(),
            "s3-pro-free".to_string(),
            "s1".to_string(),
            "s3-pro".to_string(),
            "s2.1-pro".to_string(),
            "speech-1.6".to_string(),
        ];
        let model_idx = models
            .iter()
            .position(|m| m.eq_ignore_ascii_case(&cfg.model))
            .unwrap_or(0);

        let cultures = vec![
            "ru-RU".to_string(),
            "en-US".to_string(),
            "de-DE".to_string(),
            "fr-FR".to_string(),
            "ja-JP".to_string(),
        ];
        let genders = vec![
            "Male".to_string(),
            "Female".to_string(),
            "Neutral".to_string(),
        ];

        Self {
            hwnd,
            dpi: 96.0,
            width_dip: 920.0,
            height_dip: 660.0,
            d2d: None,
            worker: None,

            page: Page::Overview,
            timeout_input: TextInput::new(cfg.timeout_ms.to_string(), "12000"),
            api_key_input: TextInput::new(cfg.api_key.clone(), s.ph_api_key).with_mask_toggle(),
            voice_name_input: TextInput::new("", s.ph_voice_name),
            voice_ref_input: TextInput::new("", s.ph_ref_id),
            test_phrase_input: TextInput::new(s.default_test_phrase, s.ph_test_phrase),
            editing_voice_idx: None,
            edit_voice_name_input: TextInput::new("", s.ph_voice_name),

            primary_select: SelectBox::new(Vec::new(), None),
            npc_select: SelectBox::new(vec![s.same_as_narrator.to_string()], Some(0)),
            fallback_select: SelectBox::new(vec![s.no_fallback.to_string()], Some(0)),
            model_select: SelectBox::new(models, Some(model_idx)),
            culture_select: SelectBox::new(cultures, Some(0)),
            gender_select: SelectBox::new(genders, Some(0)),

            cfg,
            wrapper_state: WrapperState::TargetMissing,
            dll_timeout: None,
            cloud_disabled: false,
            game_running: false,
            game_dir: None,
            silero_count: 0,
            local_voices: Vec::new(),
            current_narrator: String::new(),
            metrics: Vec::new(),
            cache_files: 0,
            cache_bytes: 0,
            logs: vec!["DungeonBox Voice Studio v2.0 (Direct2D) initialized.".to_string()],
            busy_preview: false,
            busy_worker: true,

            content_scroll_y: 0.0,
            content_max_scroll: 0.0,
            content_clip_rect: Rect::default(),
            voice_list_scroll_y: 0.0,
            voice_list_max_scroll: 0.0,
            voice_list_rect: Rect::default(),
            log_scroll_y: 0.0,
            log_max_scroll: 0.0,
            log_rect: Rect::default(),

            mouse_x: -1.0,
            mouse_y: -1.0,
            hovered: None,
            pressed: None,
            tracking_leave: false,
            hits: Vec::with_capacity(64),
            chart_bars: Vec::with_capacity(28),
            hovered_bar: None,

            switches: SwitchAnims::default(),
            anim_timer_active: false,
            last_frame: Instant::now(),
        }
    }

    fn t(&self) -> &'static Strings {
        strings(self.cfg.language)
    }

    fn pal(&self) -> &'static Palette {
        palette(self.cfg.theme)
    }

    fn push_log(&mut self, msg: impl Into<String>) {
        self.logs.push(msg.into());
        if self.logs.len() > 150 {
            let drop_n = self.logs.len() - 150;
            self.logs.drain(0..drop_n);
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn apply_dwm_attributes(&self) {
        unsafe {
            let dark: BOOL = BOOL(if self.cfg.theme == ThemeMode::Dark { 1 } else { 0 });
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWINDOWATTRIBUTE(20), // DWMWA_USE_IMMERSIVE_DARK_MODE
                &dark as *const _ as *const _,
                std::mem::size_of::<BOOL>() as u32,
            );
            let corner: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWINDOWATTRIBUTE(33), // DWMWA_WINDOW_CORNER_PREFERENCE
                &corner as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    fn request_refresh(&mut self) {
        self.busy_worker = true;
        if let Some(w) = &self.worker {
            let _ = w.tx.send(WorkerCmd::RefreshAll);
        }
    }

    fn apply_snapshot(&mut self, snap: AppSnapshot) {
        self.cfg = snap.cfg;
        self.wrapper_state = snap.wrapper_state;
        self.dll_timeout = snap.dll_timeout;
        self.cloud_disabled = snap.cloud_disabled;
        self.game_running = snap.game_running;
        self.game_dir = snap.game_dir;
        self.silero_count = snap.silero_count;
        self.local_voices = snap.local_voices;
        self.current_narrator = snap.current_narrator;
        self.metrics = snap.metrics;
        self.cache_files = snap.cache_files;
        self.cache_bytes = snap.cache_bytes;
        self.sync_selects();
        self.sync_inputs_from_cfg();
    }

    fn sync_inputs_from_cfg(&mut self) {
        if !self.timeout_input.focused {
            self.timeout_input.set_value(self.cfg.timeout_ms.to_string());
        }
        if !self.api_key_input.focused && self.api_key_input.text.is_empty() && !self.cfg.api_key.is_empty() {
            self.api_key_input.set_value(self.cfg.api_key.clone());
        }
        if let Some(idx) = self
            .model_select
            .items
            .iter()
            .position(|m| m.eq_ignore_ascii_case(&self.cfg.model))
        {
            self.model_select.selected = Some(idx);
        }
    }

    fn sync_selects(&mut self) {
        let s = self.t();

        let mut primary_items = Vec::new();
        let mut seen = HashSet::new();
        for fv in &self.cfg.voices {
            if seen.insert(fv.name.to_ascii_lowercase()) {
                primary_items.push(fv.name.clone());
            }
        }
        for lv in &self.local_voices {
            if seen.insert(lv.to_ascii_lowercase()) {
                primary_items.push(lv.clone());
            }
        }
        if !self.current_narrator.is_empty() && seen.insert(self.current_narrator.to_ascii_lowercase()) {
            primary_items.push(self.current_narrator.clone());
        }
        let primary_idx = if !self.current_narrator.is_empty() {
            primary_items
                .iter()
                .position(|v| v.eq_ignore_ascii_case(&self.current_narrator))
                .or_else(|| (!primary_items.is_empty()).then_some(0))
        } else {
            (!primary_items.is_empty()).then_some(0)
        };
        self.primary_select.set_items(primary_items, primary_idx);

        let mut npc_items = vec![s.same_as_narrator.to_string()];
        let mut npc_seen = HashSet::new();
        for fv in &self.cfg.voices {
            if npc_seen.insert(fv.name.to_ascii_lowercase()) {
                npc_items.push(fv.name.clone());
            }
        }
        for lv in &self.local_voices {
            if npc_seen.insert(lv.to_ascii_lowercase()) {
                npc_items.push(lv.clone());
            }
        }
        let npc_idx = if !self.cfg.npc_voice.is_empty() {
            npc_items
                .iter()
                .position(|v| v.eq_ignore_ascii_case(&self.cfg.npc_voice))
                .unwrap_or(0)
        } else {
            0
        };
        self.npc_select.set_items(npc_items, Some(npc_idx));

        let mut fb_items = vec![s.no_fallback.to_string()];
        fb_items.extend(self.local_voices.iter().cloned());
        let fb_idx = if !self.cfg.fallback_voice.is_empty() {
            fb_items
                .iter()
                .position(|v| v.eq_ignore_ascii_case(&self.cfg.fallback_voice))
                .unwrap_or(0)
        } else {
            0
        };
        self.fallback_select.set_items(fb_items, Some(fb_idx));
    }

    fn close_all_selects(&mut self) {
        self.primary_select.open = false;
        self.npc_select.open = false;
        self.fallback_select.open = false;
        self.model_select.open = false;
        self.culture_select.open = false;
        self.gender_select.open = false;
    }

    fn unfocus_all_inputs(&mut self) {
        self.timeout_input.focused = false;
        self.api_key_input.focused = false;
        self.voice_name_input.focused = false;
        self.voice_ref_input.focused = false;
        self.test_phrase_input.focused = false;
        self.edit_voice_name_input.focused = false;
    }

    fn any_select_open(&self) -> Option<ActionId> {
        if self.primary_select.open {
            Some(ActionId::SelectPrimary)
        } else if self.npc_select.open {
            Some(ActionId::SelectNpc)
        } else if self.fallback_select.open {
            Some(ActionId::SelectFallback)
        } else if self.model_select.open {
            Some(ActionId::SelectModel)
        } else if self.culture_select.open {
            Some(ActionId::SelectCulture)
        } else if self.gender_select.open {
            Some(ActionId::SelectGender)
        } else {
            None
        }
    }

    fn select_mut(&mut self, id: ActionId) -> Option<&mut SelectBox> {
        match id {
            ActionId::SelectPrimary => Some(&mut self.primary_select),
            ActionId::SelectNpc => Some(&mut self.npc_select),
            ActionId::SelectFallback => Some(&mut self.fallback_select),
            ActionId::SelectModel => Some(&mut self.model_select),
            ActionId::SelectCulture => Some(&mut self.culture_select),
            ActionId::SelectGender => Some(&mut self.gender_select),
            _ => None,
        }
    }

    fn focused_input_mut(&mut self) -> Option<&mut TextInput> {
        if self.timeout_input.focused {
            Some(&mut self.timeout_input)
        } else if self.api_key_input.focused {
            Some(&mut self.api_key_input)
        } else if self.voice_name_input.focused {
            Some(&mut self.voice_name_input)
        } else if self.voice_ref_input.focused {
            Some(&mut self.voice_ref_input)
        } else if self.test_phrase_input.focused {
            Some(&mut self.test_phrase_input)
        } else if self.edit_voice_name_input.focused {
            Some(&mut self.edit_voice_name_input)
        } else {
            None
        }
    }

    fn start_preview(&mut self, voice: String, phrase: String) {
        if self.busy_preview || voice.trim().is_empty() {
            return;
        }
        self.cfg.api_key = self.api_key_input.text.trim().to_string();
        if let Some(m) = self.model_select.selected_value() {
            self.cfg.model = m.to_string();
        }
        let _ = save_config(&self.cfg);
        self.busy_preview = true;
        self.push_log(format!("Previewing '{voice}'..."));
        if let Some(w) = &self.worker {
            let _ = w.tx.send(WorkerCmd::PreviewVoice { voice, phrase });
        }
        self.invalidate();
    }

    fn handle_action(&mut self, id: ActionId) {
        match id {
            ActionId::WinMinimize => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            ActionId::WinClose => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            ActionId::NavOverview => {
                self.page = Page::Overview;
                self.content_scroll_y = 0.0;
                self.hovered_bar = None;
                self.editing_voice_idx = None;
                self.close_all_selects();
                self.unfocus_all_inputs();
            }
            ActionId::NavVoices => {
                self.page = Page::Voices;
                self.content_scroll_y = 0.0;
                self.hovered_bar = None;
                self.editing_voice_idx = None;
                self.close_all_selects();
                self.unfocus_all_inputs();
            }
            ActionId::NavFish => {
                self.page = Page::Fish;
                self.content_scroll_y = 0.0;
                self.hovered_bar = None;
                self.editing_voice_idx = None;
                self.close_all_selects();
                self.unfocus_all_inputs();
            }
            ActionId::NavLogs => {
                self.page = Page::Logs;
                self.content_scroll_y = 0.0;
                self.hovered_bar = None;
                self.editing_voice_idx = None;
                self.close_all_selects();
                self.unfocus_all_inputs();
            }
            ActionId::ToggleLang => {
                let old_default = self.t().default_test_phrase;
                self.cfg.language = match self.cfg.language {
                    Language::Ru => Language::En,
                    Language::En => Language::Ru,
                };
                if let Err(e) = save_config(&self.cfg) {
                    self.push_log(e);
                }
                let s = self.t();
                if self.test_phrase_input.text == old_default {
                    self.test_phrase_input.set_value(s.default_test_phrase);
                }
                self.api_key_input.placeholder = s.ph_api_key;
                self.voice_name_input.placeholder = s.ph_voice_name;
                self.voice_ref_input.placeholder = s.ph_ref_id;
                self.test_phrase_input.placeholder = s.ph_test_phrase;
                self.push_log(match self.cfg.language {
                    Language::Ru => "Language switched to RU.",
                    Language::En => "Language switched to EN.",
                });
                self.sync_selects();
            }
            ActionId::ToggleTheme => {
                self.cfg.theme = match self.cfg.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                };
                let _ = save_config(&self.cfg);
                self.apply_dwm_attributes();
                self.push_log(match self.cfg.theme {
                    ThemeMode::Dark => "Theme switched to Dark.",
                    ThemeMode::Light => "Theme switched to Light.",
                });
            }
            ActionId::SwitchWrapper => {
                let next = self.wrapper_state != WrapperState::Installed;
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(WorkerCmd::ToggleWrapper(next));
                }
            }
            ActionId::SwitchPatch => {
                let disabled = self.dll_timeout.is_none() || self.game_running;
                if !disabled {
                    let patch_on = self.dll_timeout.map(|v| v >= 14.5).unwrap_or(false);
                    if let Some(w) = &self.worker {
                        let _ = w.tx.send(WorkerCmd::TogglePatch(!patch_on));
                    }
                }
            }
            ActionId::SwitchCloud => {
                let next = !self.cloud_disabled;
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(WorkerCmd::ToggleCloud(next));
                }
            }
            ActionId::BrowseGameDir => {
                if let Some(dir) = pick_folder(self.hwnd) {
                    if is_valid_game_dir(&dir) {
                        self.cfg.game_dir = dir.to_string_lossy().into_owned();
                        let _ = save_config(&self.cfg);
                        self.push_log(format!("Game folder saved: {}", self.cfg.game_dir));
                        self.request_refresh();
                    } else {
                        self.push_log(
                            "Selected folder does not contain DungeonBox_Data\\Managed\\Foxtail.dll.",
                        );
                    }
                }
            }
            ActionId::OneClickInstall => {
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(WorkerCmd::OneClickInstall);
                }
            }
            ActionId::RestoreAll => {
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(WorkerCmd::RestoreAll);
                }
            }
            ActionId::SelectPrimary
            | ActionId::SelectNpc
            | ActionId::SelectFallback
            | ActionId::SelectModel
            | ActionId::SelectCulture
            | ActionId::SelectGender => {
                let was_open = self.select_mut(id).map(|s| s.open).unwrap_or(false);
                self.close_all_selects();
                self.unfocus_all_inputs();
                if let Some(sel) = self.select_mut(id) {
                    sel.open = !was_open;
                    sel.hover_idx = None;
                }
            }
            ActionId::TestPrimary => {
                if let Some(v) = self.primary_select.selected_value().map(|s| s.to_string()) {
                    let ph = self.t().default_narrator_phrase.to_string();
                    self.start_preview(v, ph);
                }
            }
            ActionId::ApplyPrimary => {
                if let Some(voice) = self.primary_select.selected_value().map(|s| s.to_string()) {
                    match set_narrator_voice(&voice) {
                        Ok(()) => {
                            self.current_narrator = voice.clone();
                            self.push_log(format!("Narrator voice set to '{voice}'."));
                            self.request_refresh();
                        }
                        Err(e) => self.push_log(format!("Narrator voice error: {e}")),
                    }
                }
            }
            ActionId::TestNpc => {
                let s = self.t();
                let mut v = self
                    .npc_select
                    .selected_value()
                    .unwrap_or_default()
                    .to_string();
                if v == s.same_as_narrator {
                    v = self
                        .primary_select
                        .selected_value()
                        .unwrap_or_default()
                        .to_string();
                }
                let ph = s.default_npc_phrase.to_string();
                self.start_preview(v, ph);
            }
            ActionId::SaveNpc => {
                let same = self.t().same_as_narrator;
                let selected = self
                    .npc_select
                    .selected_value()
                    .unwrap_or_default()
                    .to_string();
                self.cfg.npc_voice = if selected == same {
                    String::new()
                } else {
                    selected
                };
                match save_config(&self.cfg) {
                    Ok(()) => {
                        if self.cfg.npc_voice.is_empty() {
                            self.push_log("NPC voice reset to match narrator.");
                        } else {
                            self.push_log(format!("NPC voice saved: '{}'.", self.cfg.npc_voice));
                        }
                        self.request_refresh();
                    }
                    Err(e) => self.push_log(e),
                }
            }
            ActionId::SaveFallback => {
                let no_fb = self.t().no_fallback;
                let selected = self
                    .fallback_select
                    .selected_value()
                    .unwrap_or_default()
                    .to_string();
                self.cfg.fallback_voice = if selected == no_fb {
                    String::new()
                } else {
                    selected
                };
                if let Ok(ms) = self.timeout_input.text.trim().parse::<u64>() {
                    self.cfg.timeout_ms = ms.clamp(1000, 30000);
                    self.timeout_input.set_value(self.cfg.timeout_ms.to_string());
                }
                match save_config(&self.cfg) {
                    Ok(()) => {
                        let fb_label = if self.cfg.fallback_voice.is_empty() {
                            "none".to_string()
                        } else {
                            self.cfg.fallback_voice.clone()
                        };
                        self.push_log(format!(
                            "Fallback='{fb_label}', timeout={} ms.",
                            self.cfg.timeout_ms
                        ));
                        self.request_refresh();
                    }
                    Err(e) => self.push_log(e),
                }
            }
            ActionId::SaveFishAuth => {
                self.cfg.api_key = self.api_key_input.text.trim().to_string();
                if let Some(m) = self.model_select.selected_value() {
                    self.cfg.model = m.to_string();
                }
                match save_config(&self.cfg) {
                    Ok(()) => {
                        self.push_log(format!("Fish Audio saved (model: {}).", self.cfg.model));
                        self.request_refresh();
                    }
                    Err(e) => self.push_log(e),
                }
            }
            ActionId::ExportPack => {
                if self.cfg.voices.is_empty() {
                    self.push_log("Voice pack is empty.");
                } else if let Some(path) = save_ini_file(self.hwnd, "dungeonbox_voices_pack.ini") {
                    match export_voices(&path, &self.cfg.voices) {
                        Ok(()) => self.push_log(format!(
                            "Exported {} voices to {} (API key excluded).",
                            self.cfg.voices.len(),
                            path.display()
                        )),
                        Err(e) => self.push_log(e),
                    }
                }
            }
            ActionId::ImportPack => {
                if let Some(path) = pick_ini_file(self.hwnd) {
                    match import_voices(&path, &mut self.cfg.voices) {
                        Ok(added) => {
                            let _ = save_config(&self.cfg);
                            self.push_log(format!("Imported {added} new voices."));
                            self.request_refresh();
                        }
                        Err(e) => self.push_log(e),
                    }
                }
            }
            ActionId::AddFishVoice => {
                let name = self.voice_name_input.text.trim().to_string();
                let ref_id = self.voice_ref_input.text.trim().to_string();
                if name.is_empty() || ref_id.is_empty() {
                    self.push_log("Enter both Voice Name and Reference ID.");
                } else {
                    let culture = self
                        .culture_select
                        .selected_value()
                        .unwrap_or("ru-RU")
                        .to_string();
                    let gender = self
                        .gender_select
                        .selected_value()
                        .unwrap_or("Male")
                        .to_string();
                    self.cfg.voices.push(FishVoice {
                        name: name.clone(),
                        reference_id: ref_id,
                        culture,
                        gender,
                    });
                    if let Err(e) = save_config(&self.cfg) {
                        self.push_log(e);
                    } else {
                        self.push_log(format!("Added voice '{name}'."));
                    }
                    self.voice_name_input.set_value("");
                    self.voice_ref_input.set_value("");
                    self.request_refresh();
                }
            }
            ActionId::TestFishVoice(idx) => {
                if let Some(fv) = self.cfg.voices.get(idx) {
                    let vname = fv.name.clone();
                    let mut ph = self.test_phrase_input.text.trim().to_string();
                    if ph.is_empty() {
                        ph = self.t().default_test_phrase.to_string();
                    }
                    self.start_preview(vname, ph);
                }
            }
            ActionId::EditFishVoice(idx) => {
                if let Some(fv) = self.cfg.voices.get(idx) {
                    self.editing_voice_idx = Some(idx);
                    self.edit_voice_name_input.placeholder = self.t().ph_voice_name;
                    self.edit_voice_name_input.set_value(fv.name.clone());
                    self.edit_voice_name_input.select_all();
                    self.unfocus_all_inputs();
                    self.edit_voice_name_input.focused = true;
                }
            }
            ActionId::SaveEditFishVoice => {
                self.commit_voice_rename();
            }
            ActionId::CancelEditFishVoice => {
                self.editing_voice_idx = None;
                self.edit_voice_name_input.focused = false;
            }
            ActionId::DeleteFishVoice(idx) => {
                if idx < self.cfg.voices.len() {
                    self.editing_voice_idx = None;
                    let removed = self.cfg.voices.remove(idx);
                    let _ = save_config(&self.cfg);
                    self.push_log(format!("Removed voice '{}'.", removed.name));
                    self.request_refresh();
                }
            }
            ActionId::SwitchCache => {
                self.cfg.cache_enabled = !self.cfg.cache_enabled;
                let _ = save_config(&self.cfg);
                self.push_log(if self.cfg.cache_enabled {
                    "WAV cache enabled."
                } else {
                    "WAV cache disabled."
                });
            }
            ActionId::ClearCache => {
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(WorkerCmd::ClearCache);
                }
            }
            ActionId::TestVoicesCli => {
                self.push_log("Running RTVoiceTTSWrapper.exe --voices ...");
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(WorkerCmd::TestWrapperVoices);
                }
            }
            ActionId::ClearLog => {
                self.logs.clear();
                self.log_scroll_y = 0.0;
            }
            ActionId::InputTimeout
            | ActionId::InputApiKey
            | ActionId::InputVoiceName
            | ActionId::InputVoiceRef
            | ActionId::InputTestPhrase
            | ActionId::InputEditVoiceName => {}
        }
        self.invalidate();
    }

    fn commit_voice_rename(&mut self) {
        let Some(idx) = self.editing_voice_idx else {
            return;
        };
        let new_name = self.edit_voice_name_input.text.trim().to_string();
        if new_name.is_empty() {
            self.push_log("Voice name cannot be empty.");
            return;
        }
        let Some(fv) = self.cfg.voices.get_mut(idx) else {
            self.editing_voice_idx = None;
            return;
        };
        let old_name = fv.name.clone();
        if old_name != new_name {
            fv.name = new_name.clone();
            if self.cfg.npc_voice.eq_ignore_ascii_case(&old_name) {
                self.cfg.npc_voice = new_name.clone();
            }
            if self.current_narrator.eq_ignore_ascii_case(&old_name) {
                if set_narrator_voice(&new_name).is_ok() {
                    self.current_narrator = new_name.clone();
                }
            }
            if let Err(e) = save_config(&self.cfg) {
                self.push_log(e);
            } else {
                self.push_log(format!("Renamed voice '{old_name}' -> '{new_name}'."));
            }
            self.request_refresh();
        }
        self.editing_voice_idx = None;
        self.edit_voice_name_input.focused = false;
    }

    fn hit_test(&self, px: f32, py: f32) -> Option<ActionId> {
        // Iterate reverse so later-drawn elements win
        for h in self.hits.iter().rev() {
            if h.rect.contains(px, py) {
                return Some(h.id);
            }
        }
        None
    }

    fn draw_button(
        &mut self,
        d2d: &D2DRenderer,
        pal: &Palette,
        id: ActionId,
        rect: Rect,
        label: &str,
        variant: BtnVariant,
        disabled: bool,
    ) {
        if !disabled {
            self.hits.push(HitItem { id, rect });
        }
        let is_hov = !disabled && self.hovered == Some(id);
        let is_pre = !disabled && self.pressed == Some(id);

        let (bg, border, text_col) = match variant {
            BtnVariant::Primary => {
                let bg = if disabled {
                    D2D1_COLOR_F { a: 0.45, ..pal.accent }
                } else if is_pre {
                    pal.accent
                } else if is_hov {
                    pal.accent_hover
                } else {
                    pal.accent
                };
                (bg, None, pal.accent_text)
            }
            BtnVariant::Secondary => {
                let bg = if is_hov { pal.btn_secondary_hover } else { pal.btn_secondary };
                let col = if disabled { pal.text_muted } else { pal.text_primary };
                (bg, Some(pal.border), col)
            }
            BtnVariant::Danger => {
                let bg = if is_hov { pal.btn_danger_hover } else { pal.btn_danger_bg };
                (bg, Some(pal.btn_danger_border), pal.btn_danger_text)
            }
        };

        if bg.a > 0.001 {
            d2d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, bg);
        }
        if let Some(bc) = border {
            d2d.stroke_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, 1.0, bc);
        }
        d2d.draw_text(
            label,
            &d2d.styles.small_semibold,
            rect.x + 8.0,
            rect.y,
            (rect.w - 16.0).max(4.0),
            rect.h,
            text_col,
            AlignH::Center,
            AlignV::Center,
        );
    }

    fn draw_switch(
        &mut self,
        d2d: &D2DRenderer,
        pal: &Palette,
        id: ActionId,
        key: &'static str,
        rect: Rect,
        checked: bool,
        disabled: bool,
        dt: f32,
        need_anim: &mut bool,
    ) {
        if !disabled {
            self.hits.push(HitItem { id, rect });
        }
        let (t, anim) = self.switches.get_and_step(key, checked, dt);
        if anim {
            *need_anim = true;
        }
        let mut track = lerp_color(pal.switch_off, pal.accent, t);
        if disabled {
            track.a *= 0.45;
        }
        d2d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, rect.h * 0.5, track);
        let r = (rect.h - 6.0) * 0.5;
        let cx_off = rect.x + 3.0 + r + t * (rect.w - 6.0 - r * 2.0);
        let cy = rect.y + rect.h * 0.5;
        let mut knob = pal.switch_knob;
        if disabled {
            knob.a *= 0.7;
        }
        d2d.fill_circle(cx_off, cy, r, knob);
    }

    fn render(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;
        let mut need_anim = false;

        self.hits.clear();
        self.chart_bars.clear();

        let pal = *self.pal();
        let w = self.width_dip;
        let h = self.height_dip;

        let Some(mut d2d) = self.d2d.take() else {
            return;
        };
        if !d2d.begin_draw(pal.bg_window) {
            self.d2d = Some(d2d);
            return;
        }

        // --- 1. Custom TitleBar ---
        d2d.fill_rect(0.0, 0.0, w, TITLEBAR_H, pal.bg_titlebar);
        d2d.draw_line(0.0, TITLEBAR_H, w, TITLEBAR_H, 1.0, pal.border);

        // App dot + title + game status pill
        d2d.fill_circle(18.0, TITLEBAR_H * 0.5, 4.5, pal.accent);
        let s = self.t();
        d2d.draw_text(
            s.app_title,
            &d2d.styles.small_semibold,
            30.0,
            0.0,
            210.0,
            TITLEBAR_H,
            pal.text_primary,
            AlignH::Left,
            AlignV::Center,
        );

        let game_badge = if self.game_running {
            s.status_game_running
        } else {
            s.status_game_stopped
        };
        let (bw, _) = d2d.measure_text(game_badge, &d2d.styles.small, 200.0);
        let pill_w = bw + 26.0;
        let pill_x = 205.0;
        let pill_y = (TITLEBAR_H - 22.0) * 0.5;
        d2d.fill_rounded_rect(pill_x, pill_y, pill_w, 22.0, 11.0, pal.bg_card);
        d2d.stroke_rounded_rect(pill_x, pill_y, pill_w, 22.0, 11.0, 1.0, pal.border);
        d2d.fill_circle(
            pill_x + 10.0,
            TITLEBAR_H * 0.5,
            3.5,
            if self.game_running { pal.green } else { pal.text_muted },
        );
        d2d.draw_text(
            game_badge,
            &d2d.styles.small,
            pill_x + 18.0,
            pill_y,
            bw + 4.0,
            22.0,
            pal.text_muted,
            AlignH::Left,
            AlignV::Center,
        );

        // Window controls (Minimize & Close drawn as crisp vector lines)
        let close_rect = Rect::new(w - 44.0, 0.0, 44.0, TITLEBAR_H);
        let min_rect = Rect::new(w - 88.0, 0.0, 44.0, TITLEBAR_H);
        self.hits.push(HitItem { id: ActionId::WinMinimize, rect: min_rect });
        self.hits.push(HitItem { id: ActionId::WinClose, rect: close_rect });

        if self.hovered == Some(ActionId::WinMinimize) {
            d2d.fill_rect(min_rect.x, min_rect.y, min_rect.w, min_rect.h, pal.btn_ghost_hover);
        }
        let m_cx = min_rect.x + min_rect.w * 0.5;
        let m_cy = min_rect.y + min_rect.h * 0.5;
        d2d.draw_line(m_cx - 5.0, m_cy, m_cx + 5.0, m_cy, 1.2, pal.text_primary);

        if self.hovered == Some(ActionId::WinClose) {
            d2d.fill_rect(close_rect.x, close_rect.y, close_rect.w, close_rect.h, pal.close_hover);
        }
        let c_cx = close_rect.x + close_rect.w * 0.5;
        let c_cy = close_rect.y + close_rect.h * 0.5;
        let c_col = if self.hovered == Some(ActionId::WinClose) {
            pal.accent_text
        } else {
            pal.text_primary
        };
        d2d.draw_line(c_cx - 4.5, c_cy - 4.5, c_cx + 4.5, c_cy + 4.5, 1.3, c_col);
        d2d.draw_line(c_cx + 4.5, c_cy - 4.5, c_cx - 4.5, c_cy + 4.5, 1.3, c_col);

        // --- 2. Sidebar ---
        let body_y = TITLEBAR_H + 1.0;
        let body_h = (h - body_y).max(1.0);
        d2d.fill_rect(0.0, body_y, SIDEBAR_W, body_h, pal.bg_sidebar);
        d2d.draw_line(SIDEBAR_W, body_y, SIDEBAR_W, h, 1.0, pal.border);

        d2d.draw_text(
            s.subtitle_tag,
            &d2d.styles.small,
            18.0,
            body_y + 14.0,
            SIDEBAR_W - 36.0,
            18.0,
            pal.text_muted,
            AlignH::Left,
            AlignV::Center,
        );

        let nav_items = [
            (Page::Overview, ActionId::NavOverview, "\u{E80F}", s.nav_overview),
            (Page::Voices, ActionId::NavVoices, "\u{E720}", s.nav_voices),
            (Page::Fish, ActionId::NavFish, "\u{E774}", s.nav_fish),
            (Page::Logs, ActionId::NavLogs, "\u{E756}", s.nav_logs),
        ];
        for (idx, (p, id, icon, label)) in nav_items.iter().enumerate() {
            let ny = body_y + 42.0 + idx as f32 * 40.0;
            let nr = Rect::new(12.0, ny, SIDEBAR_W - 24.0, 34.0);
            self.hits.push(HitItem { id: *id, rect: nr });
            let active = self.page == *p;
            let hov = self.hovered == Some(*id);
            if active {
                d2d.fill_rounded_rect(nr.x, nr.y, nr.w, nr.h, 6.0, pal.accent);
            } else if hov {
                d2d.fill_rounded_rect(nr.x, nr.y, nr.w, nr.h, 6.0, pal.btn_ghost_hover);
            }
            let tc = if active { pal.accent_text } else { pal.text_primary };
            d2d.draw_text(icon, &d2d.styles.icon, nr.x + 10.0, nr.y, 18.0, nr.h, tc, AlignH::Center, AlignV::Center);
            d2d.draw_text(label, &d2d.styles.small_semibold, nr.x + 34.0, nr.y, nr.w - 42.0, nr.h, tc, AlignH::Left, AlignV::Center);
        }

        // Bottom share hint box
        let (_, hint_h) = d2d.measure_text(s.share_hint, &d2d.styles.small, SIDEBAR_W - 44.0);
        let hint_box_h = hint_h + 18.0;
        let hint_y = h - hint_box_h - 14.0;
        d2d.fill_rounded_rect(12.0, hint_y, SIDEBAR_W - 24.0, hint_box_h, 6.0, pal.bg_card);
        d2d.stroke_rounded_rect(12.0, hint_y, SIDEBAR_W - 24.0, hint_box_h, 6.0, 1.0, pal.border);
        d2d.draw_text(
            s.share_hint,
            &d2d.styles.small,
            21.0,
            hint_y + 8.0,
            SIDEBAR_W - 42.0,
            hint_box_h - 16.0,
            pal.text_muted,
            AlignH::Left,
            AlignV::Top,
        );

        // --- 3. Main Content Header ---
        let cx0 = SIDEBAR_W + 20.0;
        let cw = (w - cx0 - 20.0).max(200.0);
        let (h_title, h_sub) = match self.page {
            Page::Overview => (s.header_overview, s.sub_overview),
            Page::Voices => (s.header_voices, s.sub_voices),
            Page::Fish => (s.header_fish, s.sub_fish),
            Page::Logs => (s.header_logs, s.sub_logs),
        };
        let top_y = body_y + 14.0;
        d2d.draw_text(h_title, &d2d.styles.title_lg, cx0, top_y, cw - 150.0, 26.0, pal.text_primary, AlignH::Left, AlignV::Center);
        d2d.draw_text(h_sub, &d2d.styles.small, cx0, top_y + 27.0, cw - 150.0, 18.0, pal.text_muted, AlignH::Left, AlignV::Center);

        let lang_lbl = match self.cfg.language {
            Language::Ru => "RU",
            Language::En => "EN",
        };
        let theme_lbl = match self.cfg.theme {
            ThemeMode::Dark => "☾ Dark",
            ThemeMode::Light => "☀ Light",
        };
        let btn_thm_w = 82.0;
        let btn_lng_w = 42.0;
        let thm_x = cx0 + cw - btn_thm_w;
        self.draw_button(&d2d, &pal, ActionId::ToggleTheme, Rect::new(thm_x, top_y + 6.0, btn_thm_w, 28.0), theme_lbl, BtnVariant::Secondary, false);
        let lng_x = thm_x - btn_lng_w - 6.0;
        self.draw_button(&d2d, &pal, ActionId::ToggleLang, Rect::new(lng_x, top_y + 6.0, btn_lng_w, 28.0), lang_lbl, BtnVariant::Secondary, false);

        // --- 4. Page Body ---
        let area_y = top_y + 54.0;
        let area_h = (h - area_y - 14.0).max(100.0);
        self.content_clip_rect = Rect::new(cx0, area_y, cw, area_h);

        match self.page {
            Page::Overview => self.render_overview(&d2d, &pal, cx0, area_y, cw, area_h, dt, &mut need_anim),
            Page::Voices => self.render_voices(&d2d, &pal, cx0, area_y, cw, area_h),
            Page::Fish => self.render_fish(&d2d, &pal, cx0, area_y, cw, area_h),
            Page::Logs => self.render_logs(&d2d, &pal, cx0, area_y, cw, area_h, dt, &mut need_anim),
        }

        // --- 5. Open Select Popup (overlay) ---
        if let Some(open_id) = self.any_select_open() {
            // Draw popup on top of everything
            match open_id {
                ActionId::SelectPrimary => self.primary_select.draw_popup(&d2d, &pal, h),
                ActionId::SelectNpc => self.npc_select.draw_popup(&d2d, &pal, h),
                ActionId::SelectFallback => self.fallback_select.draw_popup(&d2d, &pal, h),
                ActionId::SelectModel => self.model_select.draw_popup(&d2d, &pal, h),
                ActionId::SelectCulture => self.culture_select.draw_popup(&d2d, &pal, h),
                ActionId::SelectGender => self.gender_select.draw_popup(&d2d, &pal, h),
                _ => {}
            }
        }

        // --- 6. Chart Hover Voice Tooltip ---
        if self.page == Page::Overview && self.any_select_open().is_none() {
            if let Some(idx) = self.hovered_bar {
                if let Some((br, rec)) = self.chart_bars.get(idx) {
                    let tag = if !rec.ok {
                        "ERR"
                    } else if rec.cached {
                        "Cache"
                    } else if rec.engine == "sapi" {
                        "Silero"
                    } else {
                        "Fish Audio"
                    };
                    let tip = format!("{} • {} • {} ms", rec.voice, tag, rec.duration_ms);
                    let (tw, _) = d2d.measure_text(&tip, &d2d.styles.small, 380.0);
                    let box_w = tw + 16.0;
                    let tx = (br.x + br.w * 0.5 - box_w * 0.5).clamp(cx0, cx0 + cw - box_w);
                    let ty = (br.y - 26.0).max(area_y);
                    d2d.fill_rounded_rect(tx, ty, box_w, 22.0, 5.0, pal.bg_dropdown);
                    d2d.stroke_rounded_rect(tx, ty, box_w, 22.0, 5.0, 1.0, pal.border);
                    d2d.draw_text(
                        &tip,
                        &d2d.styles.small,
                        tx + 8.0,
                        ty,
                        tw + 2.0,
                        22.0,
                        pal.text_primary,
                        AlignH::Left,
                        AlignV::Center,
                    );
                }
            }
        }

        d2d.end_draw();
        self.d2d = Some(d2d);

        self.set_anim_timer(need_anim);
    }

    fn draw_card(&self, d2d: &D2DRenderer, pal: &Palette, x: f32, y: f32, w: f32, h: f32, title: Option<&str>) {
        d2d.fill_rounded_rect(x, y, w, h, 8.0, pal.bg_card);
        d2d.stroke_rounded_rect(x, y, w, h, 8.0, 1.0, pal.border);
        if let Some(t) = title {
            d2d.draw_text(t, &d2d.styles.card_title, x + 16.0, y + 12.0, w - 32.0, 22.0, pal.text_primary, AlignH::Left, AlignV::Center);
        }
    }

    fn render_overview(
        &mut self,
        d2d: &D2DRenderer,
        pal: &Palette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        dt: f32,
        need_anim: &mut bool,
    ) {
        let s = self.t();
        let diag_h = 204.0;
        let actions_h = 62.0;
        let chart_h = 172.0;
        let total_h = diag_h + 12.0 + actions_h + 12.0 + chart_h;
        self.content_max_scroll = (total_h - h).max(0.0);
        self.content_scroll_y = self.content_scroll_y.clamp(0.0, self.content_max_scroll);

        d2d.push_clip(x, y, w, h);
        let mut cy = y - self.content_scroll_y;

        // Card 1: Diagnostics
        self.draw_card(d2d, pal, x, cy, w, diag_h, Some(s.card_diagnostics));
        let (wrap_text, wrap_color) = match self.wrapper_state {
            WrapperState::Installed => (s.status_installed, pal.green),
            WrapperState::OriginalOrOutdated => (s.status_outdated, pal.amber),
            WrapperState::TargetMissing => (s.status_missing, pal.amber),
        };
        let (dll_text, dll_color) = match self.dll_timeout {
            Some(v) if v >= 14.5 => (s.status_dll_patched, pal.green),
            Some(_) => (s.status_dll_original, pal.amber),
            None => (s.status_dll_missing, pal.red),
        };
        let (cloud_text, cloud_color) = if self.cloud_disabled {
            (s.status_cloud_off, pal.green)
        } else {
            (s.status_cloud_on, pal.amber)
        };
        let fish_summary = if self.cfg.api_key.trim().is_empty() {
            "Fish Audio: —".to_string()
        } else {
            format!("Fish Audio: {} ({})", self.cfg.voices.len(), self.cfg.model)
        };
        let engines_text = format!("Silero: {}  •  {}", self.silero_count, fish_summary);
        let dir_text = self
            .game_dir
            .clone()
            .unwrap_or_else(|| s.status_dir_missing.to_string());

        let mut ry = cy + 44.0;
        let row_h = 29.0;

        // Row 1: Wrapper
        d2d.draw_text(s.lbl_wrapper, &d2d.styles.small, x + 16.0, ry, 130.0, row_h, pal.text_muted, AlignH::Left, AlignV::Center);
        d2d.draw_text(wrap_text, &d2d.styles.small, x + 154.0, ry, w - 230.0, row_h, wrap_color, AlignH::Left, AlignV::Center);
        self.draw_switch(d2d, pal, ActionId::SwitchWrapper, "sw-wrap", Rect::new(x + w - 58.0, ry + 4.0, 40.0, 21.0), self.wrapper_state == WrapperState::Installed, false, dt, need_anim);
        ry += row_h;

        // Row 2: Timeout DLL
        let patch_on = self.dll_timeout.map(|v| v >= 14.5).unwrap_or(false);
        let patch_disabled = self.dll_timeout.is_none() || self.game_running;
        d2d.draw_text(s.lbl_timeout_dll, &d2d.styles.small, x + 16.0, ry, 130.0, row_h, pal.text_muted, AlignH::Left, AlignV::Center);
        d2d.draw_text(dll_text, &d2d.styles.small, x + 154.0, ry, w - 230.0, row_h, dll_color, AlignH::Left, AlignV::Center);
        self.draw_switch(d2d, pal, ActionId::SwitchPatch, "sw-patch", Rect::new(x + w - 58.0, ry + 4.0, 40.0, 21.0), patch_on, patch_disabled, dt, need_anim);
        ry += row_h;

        // Row 3: Cloud TTS
        d2d.draw_text(s.lbl_cloud_tts, &d2d.styles.small, x + 16.0, ry, 130.0, row_h, pal.text_muted, AlignH::Left, AlignV::Center);
        d2d.draw_text(cloud_text, &d2d.styles.small, x + 154.0, ry, w - 230.0, row_h, cloud_color, AlignH::Left, AlignV::Center);
        self.draw_switch(d2d, pal, ActionId::SwitchCloud, "sw-cloud", Rect::new(x + w - 58.0, ry + 4.0, 40.0, 21.0), self.cloud_disabled, false, dt, need_anim);
        ry += row_h;

        // Row 4: Engines
        d2d.draw_text(s.lbl_engines, &d2d.styles.small, x + 16.0, ry, 130.0, row_h, pal.text_muted, AlignH::Left, AlignV::Center);
        d2d.draw_text(&engines_text, &d2d.styles.small, x + 154.0, ry, w - 170.0, row_h, if self.silero_count > 0 { pal.green } else { pal.blue }, AlignH::Left, AlignV::Center);
        ry += row_h;

        // Row 5: Game dir
        d2d.draw_text(s.lbl_game_dir, &d2d.styles.small, x + 16.0, ry, 130.0, row_h, pal.text_muted, AlignH::Left, AlignV::Center);
        d2d.draw_text(&dir_text, &d2d.styles.small, x + 154.0, ry, w - 270.0, row_h, pal.text_muted, AlignH::Left, AlignV::Center);
        self.draw_button(d2d, pal, ActionId::BrowseGameDir, Rect::new(x + w - 108.0, ry + 2.0, 92.0, 25.0), s.btn_browse, BtnVariant::Secondary, false);

        cy += diag_h + 12.0;

        // Card 2: Quick actions
        self.draw_card(d2d, pal, x, cy, w, actions_h, None);
        let (b1_w, _) = d2d.measure_text(s.btn_one_click, &d2d.styles.small_semibold, 300.0);
        let (b2_w, _) = d2d.measure_text(s.btn_restore_all, &d2d.styles.small_semibold, 300.0);
        let w1 = (b1_w + 28.0).max(150.0);
        let w2 = (b2_w + 28.0).max(115.0);
        self.draw_button(d2d, pal, ActionId::OneClickInstall, Rect::new(x + 16.0, cy + 14.0, w1, 34.0), s.btn_one_click, BtnVariant::Primary, false);
        self.draw_button(d2d, pal, ActionId::RestoreAll, Rect::new(x + 26.0 + w1, cy + 14.0, w2, 34.0), s.btn_restore_all, BtnVariant::Danger, false);

        cy += actions_h + 12.0;

        // Card 3: Latency chart
        self.draw_card(d2d, pal, x, cy, w, chart_h, Some(s.card_latency));
        let avg_ms = if self.metrics.is_empty() {
            0
        } else {
            self.metrics.iter().map(|r| r.duration_ms).sum::<u64>() / self.metrics.len() as u64
        };
        let last_ms = self.metrics.last().map(|r| r.duration_ms).unwrap_or(0);
        let stats_lbl = format!("Avg: {avg_ms} ms    Last: {last_ms} ms");
        d2d.draw_text(&stats_lbl, &d2d.styles.small, x + w - 240.0, cy + 12.0, 224.0, 22.0, pal.text_muted, AlignH::Right, AlignV::Center);

        let plot_x = x + 16.0;
        let plot_y = cy + 44.0;
        let plot_w = w - 32.0;
        let plot_h = 72.0;
        d2d.draw_line(plot_x, plot_y + plot_h, plot_x + plot_w, plot_y + plot_h, 1.0, pal.border);

        if self.metrics.is_empty() {
            d2d.draw_text(s.latency_empty, &d2d.styles.small, plot_x, plot_y, plot_w, plot_h, pal.text_muted, AlignH::Center, AlignV::Center);
        } else {
            let max_ms = self
                .metrics
                .iter()
                .map(|r| r.duration_ms)
                .max()
                .unwrap_or(100)
                .max(100) as f32;
            let gap = 4.0;
            let max_bars = ((plot_w + gap) / 34.0).floor().clamp(8.0, 28.0) as usize;
            let slice: Vec<MetricRecord> = self
                .metrics
                .iter()
                .rev()
                .take(max_bars)
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let count = slice.len().max(1);
            let bar_w = ((plot_w - gap * (count as f32 - 1.0)) / count as f32).max(12.0);
            for (i, rec) in slice.into_iter().enumerate() {
                let frac = (rec.duration_ms as f32 / max_ms).clamp(0.07, 1.0);
                let bh = 5.0 + frac * (plot_h - 8.0);
                let bx = plot_x + i as f32 * (bar_w + gap);
                let by = plot_y + plot_h - bh;
                let col = if !rec.ok {
                    pal.red
                } else if rec.cached {
                    pal.chart_cache
                } else if rec.engine == "sapi" {
                    pal.green
                } else {
                    pal.accent
                };
                d2d.fill_rounded_rect(bx, by, bar_w, bh, 2.0, col);
                self.chart_bars.push((Rect::new(bx, plot_y, bar_w, plot_h + 18.0), rec.clone()));

                let num_lbl = if bar_w < 28.0 && rec.duration_ms >= 1000 {
                    format!("{:.1}s", rec.duration_ms as f32 / 1000.0)
                } else {
                    rec.duration_ms.to_string()
                };
                d2d.draw_text(
                    &num_lbl,
                    &d2d.styles.chart_num,
                    bx - 2.0,
                    plot_y + plot_h + 2.0,
                    bar_w + 4.0,
                    16.0,
                    pal.text_muted,
                    AlignH::Center,
                    AlignV::Center,
                );
            }
        }

        d2d.draw_text(s.latency_legend, &d2d.styles.small, x + 16.0, cy + 144.0, w - 32.0, 20.0, pal.text_muted, AlignH::Left, AlignV::Center);

        d2d.pop_clip();
    }

    fn render_voices(&mut self, d2d: &D2DRenderer, pal: &Palette, x: f32, y: f32, w: f32, h: f32) {
        let s = self.t();
        let c1_h = 128.0;
        let c2_h = 114.0;
        let c3_h = 114.0;
        let total_h = c1_h + c2_h + c3_h + 24.0;
        self.content_max_scroll = (total_h - h).max(0.0);
        self.content_scroll_y = self.content_scroll_y.clamp(0.0, self.content_max_scroll);

        d2d.push_clip(x, y, w, h);
        let mut cy = y - self.content_scroll_y;

        // Card 1: Narrator
        self.draw_card(d2d, pal, x, cy, w, c1_h, Some(s.card_narrator));
        let row1_y = cy + 44.0;
        d2d.draw_text(s.lbl_voice, &d2d.styles.small, x + 16.0, row1_y, 82.0, 32.0, pal.text_muted, AlignH::Left, AlignV::Center);
        let apply_w = 148.0;
        let test_w = 80.0;
        let sel_w = (w - 32.0 - 88.0 - apply_w - test_w - 16.0).max(120.0);
        let sel_rect = Rect::new(x + 102.0, row1_y, sel_w, 32.0);
        self.hits.push(HitItem { id: ActionId::SelectPrimary, rect: sel_rect });
        self.primary_select.draw_box(d2d, pal, sel_rect, self.hovered == Some(ActionId::SelectPrimary));
        self.draw_button(d2d, pal, ActionId::TestPrimary, Rect::new(sel_rect.x + sel_w + 8.0, row1_y, test_w, 32.0), s.btn_test, BtnVariant::Secondary, self.busy_preview);
        self.draw_button(d2d, pal, ActionId::ApplyPrimary, Rect::new(x + w - apply_w - 16.0, row1_y, apply_w, 32.0), s.btn_apply_game, BtnVariant::Primary, false);

        // Cloud disable checkbox/switch row inside Card 1
        let row2_y = cy + 88.0;
        let mut dummy_anim = false;
        self.draw_switch(d2d, pal, ActionId::SwitchCloud, "sw-cloud-v", Rect::new(x + 16.0, row2_y + 2.0, 40.0, 21.0), self.cloud_disabled, false, 1.0, &mut dummy_anim);
        d2d.draw_text(s.chk_disable_cloud, &d2d.styles.small, x + 66.0, row2_y, w - 82.0, 24.0, pal.text_primary, AlignH::Left, AlignV::Center);

        cy += c1_h + 12.0;

        // Card 2: NPC voice
        self.draw_card(d2d, pal, x, cy, w, c2_h, Some(s.card_npc));
        let ny = cy + 44.0;
        d2d.draw_text(s.lbl_npc_voice, &d2d.styles.small, x + 16.0, ny, 82.0, 32.0, pal.text_muted, AlignH::Left, AlignV::Center);
        let save_w = 104.0;
        let npc_sel_w = (w - 32.0 - 88.0 - save_w - test_w - 16.0).max(120.0);
        let npc_rect = Rect::new(x + 102.0, ny, npc_sel_w, 32.0);
        self.hits.push(HitItem { id: ActionId::SelectNpc, rect: npc_rect });
        self.npc_select.draw_box(d2d, pal, npc_rect, self.hovered == Some(ActionId::SelectNpc));
        self.draw_button(d2d, pal, ActionId::TestNpc, Rect::new(npc_rect.x + npc_sel_w + 8.0, ny, test_w, 32.0), s.btn_test, BtnVariant::Secondary, self.busy_preview);
        self.draw_button(d2d, pal, ActionId::SaveNpc, Rect::new(x + w - save_w - 16.0, ny, save_w, 32.0), s.btn_save, BtnVariant::Primary, false);
        d2d.draw_text(s.npc_hint, &d2d.styles.small, x + 16.0, cy + 84.0, w - 32.0, 22.0, pal.text_muted, AlignH::Left, AlignV::Center);

        cy += c2_h + 12.0;

        // Card 3: Fallback + Timeout
        self.draw_card(d2d, pal, x, cy, w, c3_h, Some(s.card_fallback));
        let fy = cy + 44.0;
        d2d.draw_text(s.lbl_fallback, &d2d.styles.small, x + 16.0, fy, 82.0, 32.0, pal.text_muted, AlignH::Left, AlignV::Center);
        let in_w = 82.0;
        let lbl_t_w = 92.0;
        let fb_sel_w = (w - 32.0 - 88.0 - lbl_t_w - in_w - save_w - 24.0).max(100.0);
        let fb_rect = Rect::new(x + 102.0, fy, fb_sel_w, 32.0);
        self.hits.push(HitItem { id: ActionId::SelectFallback, rect: fb_rect });
        self.fallback_select.draw_box(d2d, pal, fb_rect, self.hovered == Some(ActionId::SelectFallback));

        let tx = fb_rect.x + fb_sel_w + 10.0;
        d2d.draw_text(s.lbl_timeout_ms, &d2d.styles.small, tx, fy, lbl_t_w, 32.0, pal.text_muted, AlignH::Left, AlignV::Center);
        let t_in_rect = Rect::new(tx + lbl_t_w + 4.0, fy, in_w, 32.0);
        self.hits.push(HitItem { id: ActionId::InputTimeout, rect: t_in_rect });
        self.timeout_input.draw(d2d, pal, t_in_rect);
        self.draw_button(d2d, pal, ActionId::SaveFallback, Rect::new(x + w - save_w - 16.0, fy, save_w, 32.0), s.btn_save, BtnVariant::Secondary, false);
        d2d.draw_text(s.fallback_hint, &d2d.styles.small, x + 16.0, cy + 84.0, w - 32.0, 22.0, pal.text_muted, AlignH::Left, AlignV::Center);

        d2d.pop_clip();
    }

    fn render_fish(&mut self, d2d: &D2DRenderer, pal: &Palette, x: f32, y: f32, w: f32, h: f32) {
        let s = self.t();
        self.content_max_scroll = 0.0;

        // Card 1: API Auth
        let c1_h = 112.0;
        self.draw_card(d2d, pal, x, y, w, c1_h, Some(s.card_fish_api));
        let r1_y = y + 44.0;
        d2d.draw_text(s.lbl_api_key, &d2d.styles.small, x + 16.0, r1_y, 58.0, 32.0, pal.text_muted, AlignH::Left, AlignV::Center);
        let save_w = 96.0;
        let model_w = 142.0;
        let lbl_m_w = 56.0;
        let key_w = (w - 32.0 - 60.0 - lbl_m_w - model_w - save_w - 22.0).max(120.0);
        let key_rect = Rect::new(x + 76.0, r1_y, key_w, 32.0);
        self.hits.push(HitItem { id: ActionId::InputApiKey, rect: key_rect });
        self.api_key_input.draw(d2d, pal, key_rect);

        let mx = key_rect.x + key_w + 10.0;
        d2d.draw_text(s.lbl_model, &d2d.styles.small, mx, r1_y, lbl_m_w, 32.0, pal.text_muted, AlignH::Left, AlignV::Center);
        let mod_rect = Rect::new(mx + lbl_m_w + 4.0, r1_y, model_w, 32.0);
        self.hits.push(HitItem { id: ActionId::SelectModel, rect: mod_rect });
        self.model_select.draw_box(d2d, pal, mod_rect, self.hovered == Some(ActionId::SelectModel));
        self.draw_button(d2d, pal, ActionId::SaveFishAuth, Rect::new(x + w - save_w - 16.0, r1_y, save_w, 32.0), s.btn_save, BtnVariant::Primary, false);
        d2d.draw_text(s.model_hint, &d2d.styles.small, x + 16.0, y + 83.0, w - 32.0, 20.0, pal.text_muted, AlignH::Left, AlignV::Center);

        // Card 2: Voice Pack
        let c2_y = y + c1_h + 12.0;
        let c2_h = (h - c1_h - 12.0).max(200.0);
        self.draw_card(d2d, pal, x, c2_y, w, c2_h, Some(s.card_fish_pack));

        let imp_w = 92.0;
        let exp_w = 148.0;
        self.draw_button(d2d, pal, ActionId::ImportPack, Rect::new(x + w - imp_w - 16.0, c2_y + 10.0, imp_w, 26.0), s.btn_import, BtnVariant::Secondary, false);
        self.draw_button(d2d, pal, ActionId::ExportPack, Rect::new(x + w - imp_w - exp_w - 24.0, c2_y + 10.0, exp_w, 26.0), s.btn_export, BtnVariant::Secondary, false);

        // Add row
        let add_y = c2_y + 44.0;
        let add_w = 86.0;
        let gen_w = 84.0;
        let cul_w = 82.0;
        let name_w = 130.0;
        let ref_w = (w - 32.0 - name_w - cul_w - gen_w - add_w - 24.0).max(100.0);

        let nr = Rect::new(x + 16.0, add_y, name_w, 30.0);
        let rr = Rect::new(nr.x + name_w + 6.0, add_y, ref_w, 30.0);
        let cr = Rect::new(rr.x + ref_w + 6.0, add_y, cul_w, 30.0);
        let gr = Rect::new(cr.x + cul_w + 6.0, add_y, gen_w, 30.0);

        self.hits.push(HitItem { id: ActionId::InputVoiceName, rect: nr });
        self.voice_name_input.draw(d2d, pal, nr);
        self.hits.push(HitItem { id: ActionId::InputVoiceRef, rect: rr });
        self.voice_ref_input.draw(d2d, pal, rr);
        self.hits.push(HitItem { id: ActionId::SelectCulture, rect: cr });
        self.culture_select.draw_box(d2d, pal, cr, self.hovered == Some(ActionId::SelectCulture));
        self.hits.push(HitItem { id: ActionId::SelectGender, rect: gr });
        self.gender_select.draw_box(d2d, pal, gr, self.hovered == Some(ActionId::SelectGender));
        self.draw_button(d2d, pal, ActionId::AddFishVoice, Rect::new(x + w - add_w - 16.0, add_y, add_w, 30.0), s.btn_add, BtnVariant::Primary, false);

        // Scrollable voice list
        let list_y = add_y + 40.0;
        let list_h = (c2_h - 40.0 - (list_y - c2_y) - 12.0).max(60.0);
        let list_rect = Rect::new(x + 16.0, list_y, w - 32.0, list_h);
        self.voice_list_rect = list_rect;

        let item_h = 34.0;
        let total_list_h = self.cfg.voices.len() as f32 * (item_h + 6.0);
        self.voice_list_max_scroll = (total_list_h - list_h).max(0.0);
        self.voice_list_scroll_y = self.voice_list_scroll_y.clamp(0.0, self.voice_list_max_scroll);

        d2d.push_clip(list_rect.x, list_rect.y, list_rect.w, list_rect.h);
        let voices_snapshot = self.cfg.voices.clone();
        for (idx, fv) in voices_snapshot.iter().enumerate() {
            let iy = list_y + idx as f32 * (item_h + 6.0) - self.voice_list_scroll_y;
            if iy + item_h < list_y || iy > list_y + list_h {
                continue;
            }
            d2d.fill_rounded_rect(list_rect.x, iy, list_rect.w, item_h, 6.0, pal.bg_input);
            d2d.stroke_rounded_rect(list_rect.x, iy, list_rect.w, item_h, 6.0, 1.0, pal.border);

            if self.editing_voice_idx == Some(idx) {
                let save_w = 88.0;
                let cancel_w = 78.0;
                let name_w = 200.0;
                let edit_rect = Rect::new(list_rect.x + 6.0, iy + 4.0, name_w, 26.0);
                self.hits.push(HitItem { id: ActionId::InputEditVoiceName, rect: edit_rect });
                self.edit_voice_name_input.draw(d2d, pal, edit_rect);

                let meta = format!("[{}, {}]  {}", fv.culture, fv.gender, fv.reference_id);
                let meta_x = edit_rect.x + name_w + 10.0;
                let meta_w = (list_rect.w - (meta_x - list_rect.x) - save_w - cancel_w - 22.0).max(20.0);
                d2d.draw_text(&meta, &d2d.styles.small, meta_x, iy, meta_w, item_h, pal.text_muted, AlignH::Left, AlignV::Center);

                let cancel_x = list_rect.x + list_rect.w - cancel_w - 8.0;
                let save_x = cancel_x - save_w - 6.0;
                self.draw_button(d2d, pal, ActionId::SaveEditFishVoice, Rect::new(save_x, iy + 5.0, save_w, 24.0), s.btn_save, BtnVariant::Primary, false);
                self.draw_button(d2d, pal, ActionId::CancelEditFishVoice, Rect::new(cancel_x, iy + 5.0, cancel_w, 24.0), s.btn_cancel, BtnVariant::Secondary, false);
            } else {
                let (nw, _) = d2d.measure_text(&fv.name, &d2d.styles.small_semibold, 220.0);
                d2d.draw_text(&fv.name, &d2d.styles.small_semibold, list_rect.x + 10.0, iy, nw + 4.0, item_h, pal.text_primary, AlignH::Left, AlignV::Center);

                let del_w = 72.0;
                let edt_w = 78.0;
                let tst_w = 68.0;
                let btns_total = del_w + edt_w + tst_w + 26.0;

                let meta = format!("[{}, {}]  {}", fv.culture, fv.gender, fv.reference_id);
                let meta_x = list_rect.x + 18.0 + nw;
                let meta_w = (list_rect.w - (meta_x - list_rect.x) - btns_total).max(20.0);
                d2d.draw_text(&meta, &d2d.styles.small, meta_x, iy, meta_w, item_h, pal.text_muted, AlignH::Left, AlignV::Center);

                let del_x = list_rect.x + list_rect.w - del_w - 8.0;
                let edt_x = del_x - edt_w - 6.0;
                let tst_x = edt_x - tst_w - 6.0;
                self.draw_button(d2d, pal, ActionId::TestFishVoice(idx), Rect::new(tst_x, iy + 5.0, tst_w, 24.0), s.btn_test, BtnVariant::Secondary, self.busy_preview);
                self.draw_button(d2d, pal, ActionId::EditFishVoice(idx), Rect::new(edt_x, iy + 5.0, edt_w, 24.0), s.btn_edit, BtnVariant::Secondary, false);
                self.draw_button(d2d, pal, ActionId::DeleteFishVoice(idx), Rect::new(del_x, iy + 5.0, del_w, 24.0), s.btn_delete, BtnVariant::Danger, false);
            }
        }
        d2d.pop_clip();

        // Test phrase input at bottom of Card 2
        let phr_y = c2_y + c2_h - 42.0;
        let phr_rect = Rect::new(x + 16.0, phr_y, w - 32.0, 30.0);
        self.hits.push(HitItem { id: ActionId::InputTestPhrase, rect: phr_rect });
        self.test_phrase_input.draw(d2d, pal, phr_rect);
    }

    fn render_logs(
        &mut self,
        d2d: &D2DRenderer,
        pal: &Palette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        dt: f32,
        need_anim: &mut bool,
    ) {
        let s = self.t();
        self.content_max_scroll = 0.0;

        // Card 1: Cache
        let c1_h = 88.0;
        self.draw_card(d2d, pal, x, y, w, c1_h, Some(s.card_cache));
        let cy = y + 44.0;
        self.draw_switch(d2d, pal, ActionId::SwitchCache, "sw-cache", Rect::new(x + 16.0, cy + 4.0, 40.0, 21.0), self.cfg.cache_enabled, false, dt, need_anim);

        let clr_w = 124.0;
        let mb = self.cache_bytes as f64 / (1024.0 * 1024.0);
        let stats = format!("{} files • {:.2} MB", self.cache_files, mb);
        let (st_w, _) = d2d.measure_text(&stats, &d2d.styles.small, 200.0);
        let lbl_w = (w - 32.0 - 52.0 - st_w - clr_w - 24.0).max(100.0);
        d2d.draw_text(s.chk_cache_enabled, &d2d.styles.small, x + 64.0, cy, lbl_w, 28.0, pal.text_primary, AlignH::Left, AlignV::Center);
        d2d.draw_text(&stats, &d2d.styles.small, x + w - clr_w - st_w - 26.0, cy, st_w + 4.0, 28.0, pal.text_muted, AlignH::Right, AlignV::Center);
        self.draw_button(d2d, pal, ActionId::ClearCache, Rect::new(x + w - clr_w - 16.0, cy + 1.0, clr_w, 27.0), s.btn_clear_cache, BtnVariant::Secondary, false);

        // Card 2: Logs
        let c2_y = y + c1_h + 12.0;
        let c2_h = (h - c1_h - 12.0).max(160.0);
        self.draw_card(d2d, pal, x, c2_y, w, c2_h, Some(s.card_log));

        let clr_log_w = 112.0;
        let tst_v_w = 96.0;
        self.draw_button(d2d, pal, ActionId::ClearLog, Rect::new(x + w - clr_log_w - 16.0, c2_y + 10.0, clr_log_w, 26.0), s.btn_clear_log, BtnVariant::Secondary, false);
        self.draw_button(d2d, pal, ActionId::TestVoicesCli, Rect::new(x + w - clr_log_w - tst_v_w - 24.0, c2_y + 10.0, tst_v_w, 26.0), "--voices", BtnVariant::Secondary, false);

        let log_rect = Rect::new(x + 16.0, c2_y + 44.0, w - 32.0, (c2_h - 58.0).max(60.0));
        self.log_rect = log_rect;
        d2d.fill_rounded_rect(log_rect.x, log_rect.y, log_rect.w, log_rect.h, 6.0, pal.bg_log);
        d2d.stroke_rounded_rect(log_rect.x, log_rect.y, log_rect.w, log_rect.h, 6.0, 1.0, pal.border);

        let line_h = 20.0;
        let total_log_h = self.logs.len() as f32 * line_h + 12.0;
        self.log_max_scroll = (total_log_h - log_rect.h).max(0.0);
        self.log_scroll_y = self.log_scroll_y.clamp(0.0, self.log_max_scroll);

        d2d.push_clip(log_rect.x + 8.0, log_rect.y + 6.0, log_rect.w - 16.0, log_rect.h - 12.0);
        for (i, line) in self.logs.iter().enumerate() {
            let ly = log_rect.y + 6.0 + i as f32 * line_h - self.log_scroll_y;
            if ly + line_h < log_rect.y || ly > log_rect.y + log_rect.h {
                continue;
            }
            d2d.draw_text(line, &d2d.styles.mono, log_rect.x + 10.0, ly, log_rect.w - 20.0, line_h, pal.text_muted, AlignH::Left, AlignV::Center);
        }
        d2d.pop_clip();
    }

    fn set_anim_timer(&mut self, enable: bool) {
        if enable && !self.anim_timer_active {
            unsafe {
                SetTimer(Some(self.hwnd), ANIM_TIMER_ID, 16, None);
            }
            self.anim_timer_active = true;
        } else if !enable && self.anim_timer_active {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), ANIM_TIMER_ID);
            }
            self.anim_timer_active = false;
        }
    }

    fn on_lbutton_down(&mut self, px: f32, py: f32, double_click: bool) {
        // 1. Check open dropdown popup first
        if let Some(open_id) = self.any_select_open() {
            let popup_hit = match open_id {
                ActionId::SelectPrimary => self.primary_select.popup_hit_index(px, py),
                ActionId::SelectNpc => self.npc_select.popup_hit_index(px, py),
                ActionId::SelectFallback => self.fallback_select.popup_hit_index(px, py),
                ActionId::SelectModel => self.model_select.popup_hit_index(px, py),
                ActionId::SelectCulture => self.culture_select.popup_hit_index(px, py),
                ActionId::SelectGender => self.gender_select.popup_hit_index(px, py),
                _ => None,
            };
            if let Some(idx) = popup_hit {
                if let Some(sel) = self.select_mut(open_id) {
                    sel.selected = Some(idx);
                    sel.open = false;
                }
                self.invalidate();
                return;
            }
            let clicked_own_box = self
                .select_mut(open_id)
                .map(|s| s.rect.contains(px, py))
                .unwrap_or(false);
            self.close_all_selects();
            if clicked_own_box {
                self.invalidate();
                return;
            }
        }

        // 2. Check TextInput clicks (focus + cursor placement + eye toggle)
        self.unfocus_all_inputs();
        if let Some(hit) = self.hit_test(px, py) {
            self.pressed = Some(hit);
            match hit {
                ActionId::InputTimeout => {
                    self.timeout_input.focused = true;
                    if double_click {
                        self.timeout_input.select_all();
                    } else if let Some(d2d) = &self.d2d {
                        self.timeout_input.hit_test_click(px, d2d);
                    }
                    self.invalidate();
                    return;
                }
                ActionId::InputApiKey => {
                    if self.api_key_input.eye_rect.contains(px, py) {
                        self.api_key_input.reveal = !self.api_key_input.reveal;
                        self.api_key_input.focused = true;
                        self.pressed = None;
                        self.invalidate();
                        return;
                    }
                    self.api_key_input.focused = true;
                    if double_click {
                        self.api_key_input.select_all();
                    } else if let Some(d2d) = &self.d2d {
                        self.api_key_input.hit_test_click(px, d2d);
                    }
                    self.invalidate();
                    return;
                }
                ActionId::InputVoiceName => {
                    self.voice_name_input.focused = true;
                    if double_click {
                        self.voice_name_input.select_all();
                    } else if let Some(d2d) = &self.d2d {
                        self.voice_name_input.hit_test_click(px, d2d);
                    }
                    self.invalidate();
                    return;
                }
                ActionId::InputVoiceRef => {
                    self.voice_ref_input.focused = true;
                    if double_click {
                        self.voice_ref_input.select_all();
                    } else if let Some(d2d) = &self.d2d {
                        self.voice_ref_input.hit_test_click(px, d2d);
                    }
                    self.invalidate();
                    return;
                }
                ActionId::InputTestPhrase => {
                    self.test_phrase_input.focused = true;
                    if double_click {
                        self.test_phrase_input.select_all();
                    } else if let Some(d2d) = &self.d2d {
                        self.test_phrase_input.hit_test_click(px, d2d);
                    }
                    self.invalidate();
                    return;
                }
                ActionId::InputEditVoiceName => {
                    self.edit_voice_name_input.focused = true;
                    if double_click {
                        self.edit_voice_name_input.select_all();
                    } else if let Some(d2d) = &self.d2d {
                        self.edit_voice_name_input.hit_test_click(px, d2d);
                    }
                    self.invalidate();
                    return;
                }
                _ => {}
            }
        }
        self.invalidate();
    }

    fn on_lbutton_up(&mut self, px: f32, py: f32) {
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        if self.hit_test(px, py) == Some(pressed) {
            self.handle_action(pressed);
        } else {
            self.invalidate();
        }
    }

    fn on_mouse_move(&mut self, px: f32, py: f32) {
        self.mouse_x = px;
        self.mouse_y = py;

        if !self.tracking_leave {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
            self.tracking_leave = true;
        }

        if let Some(open_id) = self.any_select_open() {
            let idx = match open_id {
                ActionId::SelectPrimary => self.primary_select.popup_hit_index(px, py),
                ActionId::SelectNpc => self.npc_select.popup_hit_index(px, py),
                ActionId::SelectFallback => self.fallback_select.popup_hit_index(px, py),
                ActionId::SelectModel => self.model_select.popup_hit_index(px, py),
                ActionId::SelectCulture => self.culture_select.popup_hit_index(px, py),
                ActionId::SelectGender => self.gender_select.popup_hit_index(px, py),
                _ => None,
            };
            if let Some(sel) = self.select_mut(open_id) {
                if sel.hover_idx != idx {
                    sel.hover_idx = idx;
                    self.invalidate();
                }
            }
            return;
        }

        let new_hov = self.hit_test(px, py);
        let new_bar = if self.page == Page::Overview {
            self.chart_bars.iter().position(|(r, _)| r.contains(px, py))
        } else {
            None
        };
        if new_hov != self.hovered || new_bar != self.hovered_bar {
            self.hovered = new_hov;
            self.hovered_bar = new_bar;
            self.invalidate();
        }
    }

    fn on_mouse_wheel(&mut self, delta: i16) {
        let lines = delta as f32 / 120.0;
        let mx = self.mouse_x;
        let my = self.mouse_y;
        if let Some(open_id) = self.any_select_open() {
            let inside = self
                .select_mut(open_id)
                .map(|s| s.popup_rect.contains(mx, my))
                .unwrap_or(false);
            if inside {
                if let Some(sel) = self.select_mut(open_id) {
                    sel.scroll_popup(lines);
                }
                self.invalidate();
                return;
            }
        }

        if self.page == Page::Fish && self.voice_list_rect.contains(self.mouse_x, self.mouse_y) {
            self.voice_list_scroll_y =
                (self.voice_list_scroll_y - lines * 42.0).clamp(0.0, self.voice_list_max_scroll);
            self.invalidate();
        } else if self.page == Page::Logs && self.log_rect.contains(self.mouse_x, self.mouse_y) {
            self.log_scroll_y =
                (self.log_scroll_y - lines * 42.0).clamp(0.0, self.log_max_scroll);
            self.invalidate();
        } else if self.content_clip_rect.contains(self.mouse_x, self.mouse_y) {
            self.content_scroll_y =
                (self.content_scroll_y - lines * 42.0).clamp(0.0, self.content_max_scroll);
            self.invalidate();
        }
    }

    fn on_worker_event(&mut self) {
        let mut events = Vec::new();
        if let Some(w) = &self.worker {
            while let Ok(ev) = w.rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                WorkerEvent::Refreshed(snap) => {
                    self.busy_worker = false;
                    self.apply_snapshot(snap);
                }
                WorkerEvent::Log(msg) => {
                    self.push_log(msg);
                }
                WorkerEvent::PreviewFinished { msg, snapshot } => {
                    self.busy_preview = false;
                    self.push_log(msg);
                    self.metrics = snapshot.metrics;
                    self.cache_files = snapshot.cache_files;
                    self.cache_bytes = snapshot.cache_bytes;
                    self.game_running = snapshot.game_running;
                }
                WorkerEvent::WrapperVoicesResult(output, snapshot) => {
                    for line in output.lines() {
                        self.push_log(line.to_string());
                    }
                    self.apply_snapshot(snapshot);
                }
            }
        }
        self.invalidate();
    }
}

fn loword(v: usize) -> i16 {
    (v & 0xFFFF) as i16
}

fn hiword(v: usize) -> i16 {
    ((v >> 16) & 0xFFFF) as i16
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut AppWindow;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *ptr };

    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: loword(lparam.0 as usize) as i32,
                y: hiword(lparam.0 as usize) as i32,
            };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let dip_x = pt.x as f32 * 96.0 / state.dpi;
            let dip_y = pt.y as f32 * 96.0 / state.dpi;
            let w = state.width_dip;
            let h = state.height_dip;
            let border = 6.0;

            let left = dip_x < border;
            let right = dip_x >= w - border;
            let top = dip_y < border;
            let bottom = dip_y >= h - border;

            if top && left {
                return LRESULT(HTTOPLEFT as isize);
            }
            if top && right {
                return LRESULT(HTTOPRIGHT as isize);
            }
            if bottom && left {
                return LRESULT(HTBOTTOMLEFT as isize);
            }
            if bottom && right {
                return LRESULT(HTBOTTOMRIGHT as isize);
            }
            if left {
                return LRESULT(HTLEFT as isize);
            }
            if right {
                return LRESULT(HTRIGHT as isize);
            }
            if top {
                return LRESULT(HTTOP as isize);
            }
            if bottom {
                return LRESULT(HTBOTTOM as isize);
            }
            if dip_y < TITLEBAR_H && dip_x < w - 92.0 {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_GETMINMAXINFO => {
            let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let scale = state.dpi / 96.0;
            mmi.ptMinTrackSize.x = (820.0 * scale) as i32;
            mmi.ptMinTrackSize.y = (580.0 * scale) as i32;
            LRESULT(0)
        }
        WM_SIZE => {
            let w_px = (lparam.0 as usize & 0xFFFF) as u32;
            let h_px = ((lparam.0 as usize >> 16) & 0xFFFF) as u32;
            if w_px > 0 && h_px > 0 {
                let dpi = unsafe { GetDpiForWindow(hwnd) as f32 }.max(96.0);
                state.dpi = dpi;
                state.width_dip = w_px as f32 * 96.0 / dpi;
                state.height_dip = h_px as f32 * 96.0 / dpi;
                if let Some(d2d) = &mut state.d2d {
                    d2d.resize(w_px, h_px, dpi);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as f32;
            state.dpi = new_dpi.max(96.0);
            let rect = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
            }
            state.render();
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let px = loword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            let py = hiword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            state.on_mouse_move(px, py);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            state.hovered = None;
            state.hovered_bar = None;
            state.invalidate();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let px = loword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            let py = hiword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            unsafe {
                let _ = SetCapture(hwnd);
            }
            state.on_lbutton_down(px, py, false);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let px = loword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            let py = hiword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            state.on_lbutton_down(px, py, true);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            unsafe {
                let _ = ReleaseCapture();
            }
            let px = loword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            let py = hiword(lparam.0 as usize) as f32 * 96.0 / state.dpi;
            state.on_lbutton_up(px, py);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = hiword(wparam.0);
            state.on_mouse_wheel(delta);
            LRESULT(0)
        }
        WM_CHAR => {
            let code = wparam.0 as u32;
            if let Some(ch) = char::from_u32(code) {
                if let Some(inp) = state.focused_input_mut() {
                    if inp.on_char(ch) {
                        state.invalidate();
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            if state.edit_voice_name_input.focused {
                if vk == 0x0D {
                    // VK_RETURN
                    state.commit_voice_rename();
                    state.invalidate();
                    return LRESULT(0);
                }
                if vk == 0x1B {
                    // VK_ESCAPE
                    state.editing_voice_idx = None;
                    state.edit_voice_name_input.focused = false;
                    state.invalidate();
                    return LRESULT(0);
                }
            }
            if let Some(inp) = state.focused_input_mut() {
                if inp.on_keydown(vk, hwnd) {
                    state.invalidate();
                    return LRESULT(0);
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_TIMER => {
            if wparam.0 == ANIM_TIMER_ID {
                state.invalidate();
            }
            LRESULT(0)
        }
        crate::worker::WM_APP_WORKER => {
            state.on_worker_event();
            LRESULT(0)
        }
        WM_DESTROY => {
            state.set_anim_timer(false);
            state.worker.take();
            state.d2d.take();
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn run_app(embedded_wrapper: &'static [u8]) -> i32 {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = HSTRING::from("DungeonBoxVoiceStudioD2DClass");
        let bg_brush: HBRUSH = CreateSolidBrush(COLORREF(0x001C1513)); // RGB(19,21,28) in 0x00BBGGRR

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: bg_brush,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let mut app_box = Box::new(AppWindow::new(HWND::default()));
        let app_ptr: *mut AppWindow = &mut *app_box;

        let title = HSTRING::from("DungeonBox Voice Studio");
        let style = WS_OVERLAPPEDWINDOW;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class_name,
            &title,
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            920,
            660,
            None,
            None,
            Some(hinstance),
            Some(app_ptr as *const _),
        )
        .unwrap_or_default();

        if hwnd.0.is_null() {
            let _ = DeleteObject(bg_brush.into());
            return 1;
        }

        app_box.hwnd = hwnd;
        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        app_box.dpi = dpi;

        // Center window scaled to monitor DPI
        let w_px = (920.0 * dpi / 96.0) as i32;
        let h_px = (660.0 * dpi / 96.0) as i32;
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: w_px,
            bottom: h_px,
        };
        let _ = AdjustWindowRectExForDpi(&mut wr, WS_POPUP, false, WINDOW_EX_STYLE(0), dpi as u32);
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((screen_w - w_px) / 2).max(0);
        let y = ((screen_h - h_px) / 2).max(0);
        let _ = SetWindowPos(hwnd, None, x, y, w_px, h_px, SWP_NOZORDER | SWP_FRAMECHANGED);

        let mut cr = RECT::default();
        let _ = GetClientRect(hwnd, &mut cr);
        let cw_px = (cr.right - cr.left).max(1) as u32;
        let ch_px = (cr.bottom - cr.top).max(1) as u32;
        app_box.width_dip = cw_px as f32 * 96.0 / dpi;
        app_box.height_dip = ch_px as f32 * 96.0 / dpi;

        app_box.apply_dwm_attributes();
        app_box.d2d = D2DRenderer::new(hwnd, cw_px, ch_px, dpi).ok();
        app_box.worker = Some(spawn_worker(hwnd.0 as usize, embedded_wrapper));
        app_box.request_refresh();

        let _ = ShowWindow(hwnd, SW_SHOW);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        drop(app_box);
        let _ = DeleteObject(bg_brush.into());
        msg.wParam.0 as i32
    }
}
