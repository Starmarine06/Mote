//! GDI for text and flat fills, GDI+ only where anti-aliasing shows (rounded
//! shapes and graph lines). Coordinates are physical pixels.

use crate::sys::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL, HICON};

#[derive(Clone, Copy, Default, Debug)]
pub struct R {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl R {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> R {
        R { x, y, w, h }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn inset(&self, dx: i32, dy: i32) -> R {
        R::new(self.x + dx, self.y + dy, self.w - 2 * dx, self.h - 2 * dy)
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    fn rect(&self) -> RECT {
        RECT { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub enum Face {
    Body,
    Strong,
    Small,
    Title,
    Large,
    Icon,
}

pub struct Fonts {
    handles: [HFONT; 6],
    pub dpi: u32,
}

impl Fonts {
    pub fn new(dpi: u32, windows11: bool) -> Fonts {
        let (text, display) = if windows11 {
            ("Segoe UI Variable Text", "Segoe UI Variable Display")
        } else {
            ("Segoe UI", "Segoe UI")
        };
        let icons = if windows11 { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
        let make = |face: &str, size: i32, weight: u32| unsafe {
            let height = -(size * dpi as i32 + 48) / 96;
            CreateFontW(
                height, 0, 0, 0, weight as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0,
                wide(face).as_ptr(),
            )
        };
        Fonts {
            handles: [
                make(text, 13, 400),
                make(text, 13, 600),
                make(text, 12, 400),
                make(display, 20, 600),
                make(display, 28, 600),
                make(icons, 15, 400),
            ],
            dpi,
        }
    }

    pub fn get(&self, face: Face) -> HFONT {
        self.handles[face as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for &h in &self.handles {
            unsafe { DeleteObject(h) };
        }
    }
}

pub fn colorref(rgb: u32) -> u32 {
    (rgb & 0xFF) << 16 | (rgb & 0xFF00) | (rgb >> 16 & 0xFF)
}

pub struct Canvas<'a> {
    pub dc: HDC,
    pub fonts: &'a Fonts,
    scratch: Vec<u16>,
}

impl<'a> Canvas<'a> {
    pub fn new(dc: HDC, fonts: &'a Fonts) -> Canvas<'a> {
        unsafe { SetBkMode(dc, TRANSPARENT as i32) };
        Canvas { dc, fonts, scratch: Vec::with_capacity(128) }
    }

    /// Logical (96 DPI) units to pixels.
    pub fn px(&self, v: i32) -> i32 {
        (v * self.fonts.dpi as i32 + 48) / 96
    }

    pub fn fill(&self, r: R, color: u32) {
        unsafe {
            SetBkColor(self.dc, colorref(color));
            ExtTextOutW(self.dc, 0, 0, ETO_OPAQUE, &r.rect(), null(), 0, null());
        }
    }

    pub fn text(&mut self, r: R, s: &str, face: Face, color: u32, align: Align) {
        if s.is_empty() || r.w <= 0 {
            return;
        }
        self.scratch.clear();
        self.scratch.extend(s.encode_utf16());
        let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS
            | match align {
                Align::Left => DT_LEFT,
                Align::Center => DT_CENTER,
                Align::Right => DT_RIGHT,
            };
        unsafe {
            SelectObject(self.dc, self.fonts.get(face));
            SetTextColor(self.dc, colorref(color));
            let mut rect = r.rect();
            DrawTextW(self.dc, self.scratch.as_ptr(), self.scratch.len() as i32, &mut rect, flags);
        }
    }

    pub fn text_width(&mut self, s: &str, face: Face) -> i32 {
        self.scratch.clear();
        self.scratch.extend(s.encode_utf16());
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        unsafe {
            SelectObject(self.dc, self.fonts.get(face));
            GetTextExtentPoint32W(self.dc, self.scratch.as_ptr(), self.scratch.len() as i32, &mut size);
        }
        size.cx
    }

    /// A glyph from the Windows icon font.
    pub fn glyph(&mut self, r: R, code: u16, color: u32) {
        let mut buf = [0u8; 4];
        if let Some(c) = char::from_u32(code as u32) {
            self.text(r, c.encode_utf8(&mut buf), Face::Icon, color, Align::Center);
        }
    }

    pub fn icon(&self, x: i32, y: i32, size: i32, icon: HICON) {
        unsafe { DrawIconEx(self.dc, x, y, icon, size, size, 0, null_mut(), DI_NORMAL) };
    }

    fn smooth(&self, draw: impl FnOnce(*mut GpGraphics)) {
        unsafe {
            let mut g = null_mut();
            if GdipCreateFromHDC(self.dc, &mut g) == Ok {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                draw(g);
                GdipDeleteGraphics(g);
            }
        }
    }

    pub fn round(&self, r: R, radius: i32, color: u32) {
        let d = (radius * 2).min(r.w).min(r.h);
        if d <= 1 {
            return self.fill(r, color);
        }
        self.smooth(|g| unsafe {
            let (mut path, mut brush) = (null_mut(), null_mut());
            GdipCreatePath(FillModeAlternate, &mut path);
            let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            let d = d as f32;
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            GdipCreateSolidFill(0xFF00_0000 | color, &mut brush);
            GdipFillPath(g, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
        });
    }

    /// A line graph with a faint fill under it. `values` are 0..=1, newest last,
    /// and are right-aligned in a window of `slots` samples.
    pub fn graph(&self, r: R, values: impl Iterator<Item = f32> + ExactSizeIterator, slots: usize, color: u32) {
        let count = values.len();
        if count < 2 || r.w <= 0 || r.h <= 0 {
            return;
        }
        let step = r.w as f32 / (slots - 1) as f32;
        let start = r.right() as f32 - step * (count - 1) as f32;
        let mut points: Vec<PointF> = values
            .enumerate()
            .map(|(i, v)| PointF {
                X: start + step * i as f32,
                Y: r.bottom() as f32 - 1.0 - v.clamp(0.0, 1.0) * (r.h - 2) as f32,
            })
            .collect();
        let width = self.px(3) as f32 / 2.0;
        self.smooth(|g| unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(0xFF00_0000 | color, width, UnitPixel, &mut pen);
            GdipDrawLines(g, pen, points.as_ptr(), count as i32);
            GdipDeletePen(pen);
            points.push(PointF { X: r.right() as f32, Y: r.bottom() as f32 });
            points.push(PointF { X: start, Y: r.bottom() as f32 });
            let mut brush = null_mut();
            GdipCreateSolidFill(0x2800_0000 | color, &mut brush);
            GdipFillPolygon(g, brush.cast(), points.as_ptr(), points.len() as i32, FillModeAlternate);
            GdipDeleteBrush(brush.cast());
        });
    }
}

pub fn start_gdiplus() {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: 0,
        SuppressExternalCodecs: 1,
    };
    let mut token = 0usize;
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}
