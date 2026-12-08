use std::collections::HashMap;

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};

use crate::d2d::{AlignH, AlignV, D2DRenderer};
use crate::theme::Palette;

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub fn is_ctrl_down() -> bool {
    unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 }
}

pub fn is_shift_down() -> bool {
    unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 }
}

const CF_UNICODETEXT_ID: u32 = 13;

fn clipboard_get_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return None;
        }
        let res = (|| {
            let h = GetClipboardData(CF_UNICODETEXT_ID).ok()?;
            let hglob = HGLOBAL(h.0);
            let ptr = GlobalLock(hglob) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglob);
            Some(s)
        })();
        let _ = CloseClipboard();
        res
    }
}

fn clipboard_set_text(hwnd: HWND, text: &str) {
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = utf16.len() * 2;
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(hglob) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hglob) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                let _ = GlobalUnlock(hglob);
                let _ = SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hglob.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

pub struct TextInput {
    pub text: String,
    pub placeholder: &'static str,
    pub masked: bool,
    pub reveal: bool,
    pub has_mask_toggle: bool,
    pub cursor: usize, // char index
    pub anchor: usize, // char index for selection
    pub scroll_x: f32,
    pub rect: Rect,
    pub eye_rect: Rect,
    pub focused: bool,
}

impl TextInput {
    pub fn new(default: impl Into<String>, placeholder: &'static str) -> Self {
        let text = default.into();
        let len = text.chars().count();
        Self {
            text,
            placeholder,
            masked: false,
            reveal: false,
            has_mask_toggle: false,
            cursor: len,
            anchor: len,
            scroll_x: 0.0,
            rect: Rect::default(),
            eye_rect: Rect::default(),
            focused: false,
        }
    }

    pub fn with_mask_toggle(mut self) -> Self {
        self.masked = true;
        self.has_mask_toggle = true;
        self
    }

    pub fn set_value(&mut self, val: impl Into<String>) {
        self.text = val.into();
        let len = self.text.chars().count();
        self.cursor = len;
        self.anchor = len;
        self.scroll_x = 0.0;
    }

    fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    fn display_text(&self) -> String {
        if self.masked && !self.reveal {
            "•".repeat(self.char_len())
        } else {
            self.text.clone()
        }
    }

    fn selection_range(&self) -> Option<(usize, usize)> {
        if self.cursor == self.anchor {
            None
        } else {
            Some((self.cursor.min(self.anchor), self.cursor.max(self.anchor)))
        }
    }

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection_range() else {
            return false;
        };
        let ba = self.char_to_byte(a);
        let bb = self.char_to_byte(b);
        self.text.replace_range(ba..bb, "");
        self.cursor = a;
        self.anchor = a;
        true
    }

    fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        let filtered: String = s.chars().filter(|&c| c != '\r' && c != '\n').collect();
        if filtered.is_empty() {
            return;
        }
        let b = self.char_to_byte(self.cursor);
        self.text.insert_str(b, &filtered);
        self.cursor += filtered.chars().count();
        self.anchor = self.cursor;
    }

    pub fn on_char(&mut self, ch: char) -> bool {
        if !self.focused || ch < ' ' || ch == '\u{7f}' {
            return false;
        }
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        self.insert_str(s);
        true
    }

    pub fn on_keydown(&mut self, vk: u32, hwnd: HWND) -> bool {
        if !self.focused {
            return false;
        }
        let ctrl = is_ctrl_down();
        let shift = is_shift_down();
        let len = self.char_len();

        match vk {
            0x25 => {
                // VK_LEFT
                if !shift && self.cursor != self.anchor {
                    let pos = self.cursor.min(self.anchor);
                    self.cursor = pos;
                    self.anchor = pos;
                } else {
                    self.cursor = self.cursor.saturating_sub(1);
                    if !shift {
                        self.anchor = self.cursor;
                    }
                }
                true
            }
            0x27 => {
                // VK_RIGHT
                if !shift && self.cursor != self.anchor {
                    let pos = self.cursor.max(self.anchor);
                    self.cursor = pos;
                    self.anchor = pos;
                } else {
                    self.cursor = (self.cursor + 1).min(len);
                    if !shift {
                        self.anchor = self.cursor;
                    }
                }
                true
            }
            0x24 => {
                // VK_HOME
                self.cursor = 0;
                if !shift {
                    self.anchor = 0;
                }
                true
            }
            0x23 => {
                // VK_END
                self.cursor = len;
                if !shift {
                    self.anchor = len;
                }
                true
            }
            0x08 => {
                // VK_BACK
                if !self.delete_selection() && self.cursor > 0 {
                    let a = self.char_to_byte(self.cursor - 1);
                    let b = self.char_to_byte(self.cursor);
                    self.text.replace_range(a..b, "");
                    self.cursor -= 1;
                    self.anchor = self.cursor;
                }
                true
            }
            0x2E => {
                // VK_DELETE
                if !self.delete_selection() && self.cursor < len {
                    let a = self.char_to_byte(self.cursor);
                    let b = self.char_to_byte(self.cursor + 1);
                    self.text.replace_range(a..b, "");
                }
                true
            }
            0x41 if ctrl => {
                // Ctrl+A
                self.anchor = 0;
                self.cursor = len;
                true
            }
            0x43 if ctrl => {
                // Ctrl+C
                if !self.masked || self.reveal {
                    if let Some((a, b)) = self.selection_range() {
                        let ba = self.char_to_byte(a);
                        let bb = self.char_to_byte(b);
                        clipboard_set_text(hwnd, &self.text[ba..bb]);
                    }
                }
                true
            }
            0x58 if ctrl => {
                // Ctrl+X
                if !self.masked || self.reveal {
                    if let Some((a, b)) = self.selection_range() {
                        let ba = self.char_to_byte(a);
                        let bb = self.char_to_byte(b);
                        clipboard_set_text(hwnd, &self.text[ba..bb]);
                        self.delete_selection();
                    }
                }
                true
            }
            0x56 if ctrl => {
                // Ctrl+V
                if let Some(clip) = clipboard_get_text(hwnd) {
                    self.insert_str(&clip);
                }
                true
            }
            _ => false,
        }
    }

    pub fn hit_test_click(&mut self, px: f32, d2d: &D2DRenderer) {
        let pad_l = 10.0;
        let local_x = (px - (self.rect.x + pad_l) + self.scroll_x).max(0.0);
        let disp = self.display_text();
        if disp.is_empty() {
            self.cursor = 0;
            self.anchor = 0;
            return;
        }
        if let Some(layout) = d2d.create_text_layout(&disp, &d2d.styles.body, 8192.0, self.rect.h) {
            let mut trailing = windows_core::BOOL(0);
            let mut inside = windows_core::BOOL(0);
            let mut metrics = DWRITE_HIT_TEST_METRICS::default();
            unsafe {
                if layout
                    .HitTestPoint(local_x, self.rect.h * 0.5, &mut trailing, &mut inside, &mut metrics)
                    .is_ok()
                {
                    let utf16_pos = metrics.textPosition as usize + if trailing.as_bool() { 1 } else { 0 };
                    let char_pos = utf16_index_to_char(&disp, utf16_pos);
                    self.cursor = char_pos.min(self.char_len());
                    if !is_shift_down() {
                        self.anchor = self.cursor;
                    }
                }
            }
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.char_len();
    }

    pub fn draw(&mut self, d2d: &D2DRenderer, pal: &Palette, rect: Rect) {
        self.rect = rect;
        let eye_w = if self.has_mask_toggle { 28.0 } else { 0.0 };
        self.eye_rect = if self.has_mask_toggle {
            Rect::new(rect.x + rect.w - eye_w - 2.0, rect.y + 2.0, eye_w, rect.h - 4.0)
        } else {
            Rect::default()
        };

        d2d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, pal.bg_input);
        let border_col = if self.focused { pal.border_focus } else { pal.border };
        d2d.stroke_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, if self.focused { 1.4 } else { 1.0 }, border_col);

        let pad_l = 10.0;
        let pad_r = 10.0 + eye_w;
        let inner_w = (rect.w - pad_l - pad_r).max(10.0);

        d2d.push_clip(rect.x + pad_l - 1.0, rect.y + 2.0, inner_w + 2.0, rect.h - 4.0);

        let disp = self.display_text();
        if disp.is_empty() {
            d2d.draw_text(
                self.placeholder,
                &d2d.styles.body,
                rect.x + pad_l,
                rect.y,
                inner_w,
                rect.h,
                pal.text_muted,
                AlignH::Left,
                AlignV::Center,
            );
            if self.focused {
                d2d.draw_line(
                    rect.x + pad_l,
                    rect.y + 7.0,
                    rect.x + pad_l,
                    rect.y + rect.h - 7.0,
                    1.5,
                    pal.text_primary,
                );
            }
        } else if let Some(layout) = d2d.create_text_layout(&disp, &d2d.styles.body, 8192.0, rect.h) {
            unsafe {
                let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            }
            let cursor_u16 = char_index_to_utf16(&disp, self.cursor);
            let caret_x = hit_test_x(&layout, cursor_u16);

            // Keep caret visible inside inner_w
            if caret_x - self.scroll_x > inner_w - 4.0 {
                self.scroll_x = (caret_x - inner_w + 8.0).max(0.0);
            } else if caret_x - self.scroll_x < 0.0 {
                self.scroll_x = (caret_x - 8.0).max(0.0);
            }

            if self.focused {
                if let Some((a, b)) = self.selection_range() {
                    let x1 = hit_test_x(&layout, char_index_to_utf16(&disp, a)) - self.scroll_x;
                    let x2 = hit_test_x(&layout, char_index_to_utf16(&disp, b)) - self.scroll_x;
                    let sel_col = D2D1_COLOR_F {
                        r: pal.accent.r,
                        g: pal.accent.g,
                        b: pal.accent.b,
                        a: 0.35,
                    };
                    d2d.fill_rect(
                        rect.x + pad_l + x1,
                        rect.y + 5.0,
                        (x2 - x1).max(2.0),
                        rect.h - 10.0,
                        sel_col,
                    );
                }
            }

            d2d.draw_text_layout_at(
                &layout,
                rect.x + pad_l - self.scroll_x,
                rect.y,
                pal.text_primary,
            );

            if self.focused {
                let cx = rect.x + pad_l + caret_x - self.scroll_x;
                d2d.draw_line(
                    cx,
                    rect.y + 7.0,
                    cx,
                    rect.y + rect.h - 7.0,
                    1.5,
                    pal.text_primary,
                );
            }
        }

        d2d.pop_clip();

        if self.has_mask_toggle {
            let glyph = if self.reveal { "\u{ED1A}" } else { "\u{E7B3}" };
            d2d.draw_text(
                glyph,
                &d2d.styles.icon,
                self.eye_rect.x,
                self.eye_rect.y,
                self.eye_rect.w,
                self.eye_rect.h,
                pal.text_muted,
                AlignH::Center,
                AlignV::Center,
            );
        }
    }
}

fn char_index_to_utf16(s: &str, char_idx: usize) -> u32 {
    s.chars().take(char_idx).map(|c| c.len_utf16() as u32).sum()
}

fn utf16_index_to_char(s: &str, u16_idx: usize) -> usize {
    let mut u16_count = 0usize;
    let mut chars = 0usize;
    for c in s.chars() {
        if u16_count >= u16_idx {
            break;
        }
        u16_count += c.len_utf16();
        chars += 1;
    }
    chars
}

fn hit_test_x(layout: &windows::Win32::Graphics::DirectWrite::IDWriteTextLayout, u16_pos: u32) -> f32 {
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut m = DWRITE_HIT_TEST_METRICS::default();
    unsafe {
        if layout
            .HitTestTextPosition(u16_pos, false, &mut x, &mut y, &mut m)
            .is_ok()
        {
            x
        } else {
            0.0
        }
    }
}

pub struct SelectBox {
    pub items: Vec<String>,
    pub selected: Option<usize>,
    pub open: bool,
    pub hover_idx: Option<usize>,
    pub scroll_y: f32,
    pub rect: Rect,
    pub popup_rect: Rect,
}

impl SelectBox {
    pub fn new(items: Vec<String>, selected: Option<usize>) -> Self {
        Self {
            items,
            selected,
            open: false,
            hover_idx: None,
            scroll_y: 0.0,
            rect: Rect::default(),
            popup_rect: Rect::default(),
        }
    }

    pub fn selected_value(&self) -> Option<&str> {
        self.selected.and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }

    pub fn set_items(&mut self, items: Vec<String>, selected: Option<usize>) {
        self.items = items;
        self.selected = selected.filter(|&i| i < self.items.len());
        self.scroll_y = 0.0;
    }

    pub fn draw_box(&mut self, d2d: &D2DRenderer, pal: &Palette, rect: Rect, hovered: bool) {
        self.rect = rect;
        d2d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, pal.bg_input);
        let border = if self.open {
            pal.border_focus
        } else if hovered {
            pal.text_muted
        } else {
            pal.border
        };
        d2d.stroke_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, 1.0, border);

        let label = self.selected_value().unwrap_or("—");
        d2d.draw_text(
            label,
            &d2d.styles.body,
            rect.x + 10.0,
            rect.y,
            (rect.w - 32.0).max(10.0),
            rect.h,
            pal.text_primary,
            AlignH::Left,
            AlignV::Center,
        );
        d2d.draw_text(
            "\u{E70D}",
            &d2d.styles.icon,
            rect.x + rect.w - 26.0,
            rect.y,
            22.0,
            rect.h,
            pal.text_muted,
            AlignH::Center,
            AlignV::Center,
        );
    }

    pub fn draw_popup(&mut self, d2d: &D2DRenderer, pal: &Palette, win_h: f32) {
        if !self.open || self.items.is_empty() {
            self.popup_rect = Rect::default();
            return;
        }
        let item_h = 28.0f32;
        let max_h = 220.0f32;
        let total_h = self.items.len() as f32 * item_h + 8.0;
        let h = total_h.min(max_h);
        let below_y = self.rect.y + self.rect.h + 4.0;
        let y = if below_y + h <= win_h - 8.0 {
            below_y
        } else {
            (self.rect.y - h - 4.0).max(40.0)
        };
        let popup = Rect::new(self.rect.x, y, self.rect.w, h);
        self.popup_rect = popup;

        let max_scroll = (total_h - h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);

        // Shadow + card
        let shadow = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: if pal.is_dark { 0.45 } else { 0.16 },
        };
        d2d.fill_rounded_rect(popup.x + 1.0, popup.y + 3.0, popup.w, popup.h, 8.0, shadow);
        d2d.fill_rounded_rect(popup.x, popup.y, popup.w, popup.h, 8.0, pal.bg_dropdown);
        d2d.stroke_rounded_rect(popup.x, popup.y, popup.w, popup.h, 8.0, 1.0, pal.border);

        d2d.push_clip(popup.x + 2.0, popup.y + 4.0, popup.w - 4.0, popup.h - 8.0);
        for (i, item) in self.items.iter().enumerate() {
            let iy = popup.y + 4.0 + i as f32 * item_h - self.scroll_y;
            if iy + item_h < popup.y || iy > popup.y + popup.h {
                continue;
            }
            let is_sel = self.selected == Some(i);
            let is_hov = self.hover_idx == Some(i);
            if is_sel || is_hov {
                let bg = if is_sel {
                    D2D1_COLOR_F {
                        r: pal.accent.r,
                        g: pal.accent.g,
                        b: pal.accent.b,
                        a: 0.24,
                    }
                } else {
                    pal.btn_ghost_hover
                };
                d2d.fill_rounded_rect(popup.x + 4.0, iy + 1.0, popup.w - 8.0, item_h - 2.0, 5.0, bg);
            }
            d2d.draw_text(
                item,
                &d2d.styles.body,
                popup.x + 10.0,
                iy,
                popup.w - 20.0,
                item_h,
                if is_sel { pal.accent } else { pal.text_primary },
                AlignH::Left,
                AlignV::Center,
            );
        }
        d2d.pop_clip();
    }

    pub fn popup_hit_index(&self, px: f32, py: f32) -> Option<usize> {
        if !self.open || !self.popup_rect.contains(px, py) {
            return None;
        }
        let item_h = 28.0f32;
        let rel_y = py - (self.popup_rect.y + 4.0) + self.scroll_y;
        if rel_y < 0.0 {
            return None;
        }
        let idx = (rel_y / item_h) as usize;
        (idx < self.items.len()).then_some(idx)
    }

    pub fn scroll_popup(&mut self, delta_lines: f32) {
        let item_h = 28.0f32;
        let total_h = self.items.len() as f32 * item_h + 8.0;
        let max_scroll = (total_h - self.popup_rect.h).max(0.0);
        self.scroll_y = (self.scroll_y - delta_lines * 36.0).clamp(0.0, max_scroll);
    }
}

#[derive(Default)]
pub struct SwitchAnims {
    values: HashMap<&'static str, f32>,
}

impl SwitchAnims {
    pub fn get_and_step(&mut self, id: &'static str, target_on: bool, dt: f32) -> (f32, bool) {
        let target = if target_on { 1.0 } else { 0.0 };
        let cur = self.values.entry(id).or_insert(target);
        let diff = target - *cur;
        if diff.abs() < 0.01 {
            *cur = target;
            (target, false)
        } else {
            let step = (dt * 10.0).min(1.0);
            *cur += diff * step;
            (*cur, true)
        }
    }
}

pub fn lerp_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let t = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}
