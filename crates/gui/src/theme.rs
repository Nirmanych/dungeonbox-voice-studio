use dungeonbox_core::config::ThemeMode;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

pub const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_window: D2D1_COLOR_F,
    pub bg_titlebar: D2D1_COLOR_F,
    pub bg_sidebar: D2D1_COLOR_F,
    pub bg_card: D2D1_COLOR_F,
    pub bg_input: D2D1_COLOR_F,
    pub bg_log: D2D1_COLOR_F,
    pub bg_dropdown: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    pub border_focus: D2D1_COLOR_F,
    pub text_primary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub accent_hover: D2D1_COLOR_F,
    pub accent_text: D2D1_COLOR_F,
    pub btn_secondary: D2D1_COLOR_F,
    pub btn_secondary_hover: D2D1_COLOR_F,
    pub btn_ghost_hover: D2D1_COLOR_F,
    pub btn_danger_bg: D2D1_COLOR_F,
    pub btn_danger_hover: D2D1_COLOR_F,
    pub btn_danger_border: D2D1_COLOR_F,
    pub btn_danger_text: D2D1_COLOR_F,
    pub switch_off: D2D1_COLOR_F,
    pub switch_knob: D2D1_COLOR_F,
    pub green: D2D1_COLOR_F,
    pub amber: D2D1_COLOR_F,
    pub red: D2D1_COLOR_F,
    pub blue: D2D1_COLOR_F,
    pub chart_cache: D2D1_COLOR_F,
    pub close_hover: D2D1_COLOR_F,
}

pub const DARK: Palette = Palette {
    is_dark: true,
    bg_window: rgb(19, 21, 28),
    bg_titlebar: rgb(22, 24, 32),
    bg_sidebar: rgb(24, 27, 36),
    bg_card: rgb(30, 34, 46),
    bg_input: rgb(21, 24, 33),
    bg_log: rgb(16, 18, 24),
    bg_dropdown: rgb(34, 39, 53),
    border: rgb(46, 52, 70),
    border_focus: rgb(125, 111, 240),
    text_primary: rgb(235, 238, 245),
    text_muted: rgb(150, 160, 184),
    accent: rgb(108, 92, 231),
    accent_hover: rgb(125, 111, 240),
    accent_text: rgb(255, 255, 255),
    btn_secondary: rgb(42, 47, 64),
    btn_secondary_hover: rgb(56, 63, 86),
    btn_ghost_hover: rgba(255, 255, 255, 0.06),
    btn_danger_bg: rgb(58, 35, 40),
    btn_danger_hover: rgb(78, 42, 49),
    btn_danger_border: rgb(135, 58, 72),
    btn_danger_text: rgb(248, 170, 180),
    switch_off: rgb(56, 63, 84),
    switch_knob: rgb(244, 246, 250),
    green: rgb(46, 204, 113),
    amber: rgb(243, 156, 18),
    red: rgb(231, 76, 60),
    blue: rgb(93, 173, 226),
    chart_cache: rgb(240, 243, 250),
    close_hover: rgb(196, 43, 28),
};

pub const LIGHT: Palette = Palette {
    is_dark: false,
    bg_window: rgb(245, 246, 250),
    bg_titlebar: rgb(238, 240, 246),
    bg_sidebar: rgb(236, 239, 246),
    bg_card: rgb(255, 255, 255),
    bg_input: rgb(249, 250, 253),
    bg_log: rgb(242, 244, 249),
    bg_dropdown: rgb(255, 255, 255),
    border: rgb(216, 221, 232),
    border_focus: rgb(98, 82, 220),
    text_primary: rgb(24, 28, 38),
    text_muted: rgb(100, 110, 130),
    accent: rgb(98, 82, 220),
    accent_hover: rgb(82, 66, 204),
    accent_text: rgb(255, 255, 255),
    btn_secondary: rgb(232, 236, 244),
    btn_secondary_hover: rgb(218, 224, 236),
    btn_ghost_hover: rgba(0, 0, 0, 0.05),
    btn_danger_bg: rgb(253, 236, 238),
    btn_danger_hover: rgb(248, 218, 222),
    btn_danger_border: rgb(225, 140, 150),
    btn_danger_text: rgb(185, 42, 56),
    switch_off: rgb(196, 203, 218),
    switch_knob: rgb(255, 255, 255),
    green: rgb(22, 163, 74),
    amber: rgb(217, 119, 6),
    red: rgb(220, 38, 38),
    blue: rgb(37, 99, 235),
    chart_cache: rgb(148, 163, 184),
    close_hover: rgb(196, 43, 28),
};

pub fn palette(mode: ThemeMode) -> &'static Palette {
    match mode {
        ThemeMode::Dark => &DARK,
        ThemeMode::Light => &LIGHT,
    }
}
