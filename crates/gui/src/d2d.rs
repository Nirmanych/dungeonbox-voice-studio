use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows_numerics::Vector2;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_core::{BOOL, HSTRING};

#[derive(Clone, Copy)]
pub enum AlignH {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub enum AlignV {
    Top,
    Center,
}

pub struct TextStyles {
    pub title_lg: IDWriteTextFormat,
    pub card_title: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub small: IDWriteTextFormat,
    pub small_semibold: IDWriteTextFormat,
    pub chart_num: IDWriteTextFormat,
    pub mono: IDWriteTextFormat,
    pub icon: IDWriteTextFormat,
}

pub struct D2DRenderer {
    hwnd: HWND,
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    pub styles: TextStyles,
    width_px: u32,
    height_px: u32,
    dpi: f32,
}

fn font_exists(dwrite: &IDWriteFactory, family: &str) -> bool {
    unsafe {
        let mut coll: Option<IDWriteFontCollection> = None;
        if dwrite.GetSystemFontCollection(&mut coll, false).is_err() {
            return false;
        }
        let Some(coll) = coll else {
            return false;
        };
        let fam = HSTRING::from(family);
        let mut idx: u32 = 0;
        let mut exists = BOOL(0);
        coll.FindFamilyName(&fam, &mut idx, &mut exists).is_ok() && exists.as_bool()
    }
}

fn make_format(
    dwrite: &IDWriteFactory,
    family: &str,
    size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    wrap: bool,
) -> windows_core::Result<IDWriteTextFormat> {
    unsafe {
        let fam = HSTRING::from(family);
        let loc = HSTRING::from("en-US");
        let fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
            &fam,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            &loc,
        )?;
        let _ = fmt.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        });
        Ok(fmt)
    }
}

impl D2DRenderer {
    pub fn new(hwnd: HWND, width_px: u32, height_px: u32, dpi: f32) -> windows_core::Result<Self> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let ui_font = if font_exists(&dwrite, "Segoe UI Variable") {
                "Segoe UI Variable"
            } else {
                "Segoe UI"
            };
            let icon_font = if font_exists(&dwrite, "Segoe Fluent Icons") {
                "Segoe Fluent Icons"
            } else {
                "Segoe MDL2 Assets"
            };

            let styles = TextStyles {
                title_lg: make_format(&dwrite, ui_font, 19.0, DWRITE_FONT_WEIGHT_BOLD, false)?,
                card_title: make_format(&dwrite, ui_font, 14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                body: make_format(&dwrite, ui_font, 13.0, DWRITE_FONT_WEIGHT_REGULAR, false)?,
                small: make_format(&dwrite, ui_font, 12.0, DWRITE_FONT_WEIGHT_REGULAR, true)?,
                small_semibold: make_format(&dwrite, ui_font, 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                chart_num: make_format(&dwrite, ui_font, 10.0, DWRITE_FONT_WEIGHT_REGULAR, false)?,
                mono: make_format(&dwrite, "Consolas", 11.5, DWRITE_FONT_WEIGHT_REGULAR, true)?,
                icon: make_format(&dwrite, icon_font, 12.0, DWRITE_FONT_WEIGHT_REGULAR, false)?,
            };

            let mut renderer = Self {
                hwnd,
                factory,
                dwrite,
                rt: None,
                brush: None,
                styles,
                width_px: width_px.max(1),
                height_px: height_px.max(1),
                dpi,
            };
            renderer.ensure_target()?;
            Ok(renderer)
        }
    }

    pub fn ensure_target(&mut self) -> windows_core::Result<()> {
        if self.rt.is_some() {
            return Ok(());
        }
        unsafe {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                ..Default::default()
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U {
                    width: self.width_px,
                    height: self.height_px,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let rt = self.factory.CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
            rt.SetDpi(self.dpi, self.dpi);
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let brush = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )?;
            self.rt = Some(rt);
            self.brush = Some(brush);
            Ok(())
        }
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: f32) {
        self.width_px = width_px.max(1);
        self.height_px = height_px.max(1);
        self.dpi = dpi;
        if let Some(rt) = &self.rt {
            unsafe {
                rt.SetDpi(dpi, dpi);
                let sz = D2D_SIZE_U {
                    width: self.width_px,
                    height: self.height_px,
                };
                if rt.Resize(&sz).is_err() {
                    self.rt = None;
                    self.brush = None;
                }
            }
        }
    }

    pub fn begin_draw(&mut self, clear: D2D1_COLOR_F) -> bool {
        if self.ensure_target().is_err() {
            return false;
        }
        if let Some(rt) = &self.rt {
            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&clear));
            }
            true
        } else {
            false
        }
    }

    pub fn end_draw(&mut self) {
        if let Some(rt) = &self.rt {
            let res = unsafe { rt.EndDraw(None, None) };
            if res.is_err() {
                self.rt = None;
                self.brush = None;
            }
        }
    }

    fn set_color(&self, color: D2D1_COLOR_F) -> Option<(&ID2D1HwndRenderTarget, &ID2D1SolidColorBrush)> {
        let rt = self.rt.as_ref()?;
        let brush = self.brush.as_ref()?;
        unsafe {
            brush.SetColor(&color);
        }
        Some((rt, brush))
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, color: D2D1_COLOR_F) {
        if let Some((rt, brush)) = self.set_color(color) {
            let r = D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            unsafe {
                rt.FillRectangle(&r, brush);
            }
        }
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: D2D1_COLOR_F) {
        if let Some((rt, brush)) = self.set_color(color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                rt.FillRoundedRectangle(&rr, brush);
            }
        }
    }

    pub fn stroke_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke: f32,
        color: D2D1_COLOR_F,
    ) {
        if let Some((rt, brush)) = self.set_color(color) {
            let half = stroke * 0.5;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x + half,
                    top: y + half,
                    right: x + w - half,
                    bottom: y + h - half,
                },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                rt.DrawRoundedRectangle(&rr, brush, stroke, None);
            }
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: D2D1_COLOR_F) {
        if let Some((rt, brush)) = self.set_color(color) {
            let e = D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                rt.FillEllipse(&e, brush);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, color: D2D1_COLOR_F) {
        if let Some((rt, brush)) = self.set_color(color) {
            unsafe {
                rt.DrawLine(
                    Vector2 { X: x1, Y: y1 },
                    Vector2 { X: x2, Y: y2 },
                    brush,
                    stroke,
                    None,
                );
            }
        }
    }

    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Some(rt) = &self.rt {
            let r = D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            unsafe {
                rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
        }
    }

    pub fn pop_clip(&self) {
        if let Some(rt) = &self.rt {
            unsafe {
                rt.PopAxisAlignedClip();
            }
        }
    }

    pub fn create_text_layout(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.dwrite
                .CreateTextLayout(&utf16, fmt, max_w.max(1.0), max_h.max(1.0))
                .ok()
        }
    }

    pub fn measure_text(&self, text: &str, fmt: &IDWriteTextFormat, max_w: f32) -> (f32, f32) {
        let Some(layout) = self.create_text_layout(text, fmt, max_w, 4096.0) else {
            return (0.0, 16.0);
        };
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                (m.widthIncludingTrailingWhitespace, m.height)
            } else {
                (0.0, 16.0)
            }
        }
    }

    pub fn draw_text(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: D2D1_COLOR_F,
        align_h: AlignH,
        align_v: AlignV,
    ) {
        let Some((rt, brush)) = self.set_color(color) else {
            return;
        };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let _ = fmt.SetTextAlignment(match align_h {
                AlignH::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                AlignH::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                AlignH::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(match align_v {
                AlignV::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                AlignV::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            });
            let rect = D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            rt.DrawText(
                &utf16,
                fmt,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn draw_text_layout_at(
        &self,
        layout: &IDWriteTextLayout,
        x: f32,
        y: f32,
        color: D2D1_COLOR_F,
    ) {
        let Some((rt, brush)) = self.set_color(color) else {
            return;
        };
        unsafe {
            rt.DrawTextLayout(
                Vector2 { X: x, Y: y },
                layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
}
