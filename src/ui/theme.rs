//! Colours are 0xRRGGBB. Neutrals follow Windows 11; the accent is the user's.

use crate::sys::Key;
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub nav: u32,
    pub surface: u32,
    pub raised: u32,
    pub hover: u32,
    pub pressed: u32,
    pub selected: u32,
    pub line: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub danger: u32,
}

/// `t` of `over` on top of `base`.
pub fn mix(base: u32, over: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let a = (base >> shift & 255) as f32;
        let b = (over >> shift & 255) as f32;
        ((a + (b - a) * t.clamp(0.0, 1.0)).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn luminance(c: u32) -> f32 {
    let linear = |v: u32| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c >> 16 & 255) + 0.7152 * linear(c >> 8 & 255) + 0.0722 * linear(c & 255)
}

pub fn contrast(a: u32, b: u32) -> f32 {
    let (hi, lo) = (luminance(a).max(luminance(b)), luminance(a).min(luminance(b)));
    (hi + 0.05) / (lo + 0.05)
}

/// Nudge the accent until it reads on the given background.
fn readable(accent: u32, background: u32, toward: u32) -> u32 {
    (0..=10)
        .map(|step| mix(accent, toward, step as f32 / 10.0))
        .find(|&c| contrast(c, background) >= 4.5)
        .unwrap_or(toward)
}

/// An accent wash that backs off until secondary text still reads on it.
fn tint(surface: u32, accent: u32, strongest: f32, muted: u32) -> u32 {
    (0..=10)
        .map(|step| mix(surface, accent, strongest * (1.0 - step as f32 / 10.0)))
        .find(|&c| contrast(muted, c) >= 4.5)
        .unwrap_or(surface)
}

pub fn system_prefers_dark() -> bool {
    Key::open(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", false)
        .and_then(|k| k.dword("AppsUseLightTheme"))
        == Some(0)
}

fn system_accent() -> u32 {
    // Stored as 0xAABBGGRR.
    Key::open(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", false)
        .and_then(|k| k.dword("AccentColor"))
        .map_or(0x0067C0, |c| (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF))
}

impl Theme {
    pub fn new(dark: bool) -> Theme {
        Theme::with_accent(dark, system_accent())
    }

    pub fn with_accent(dark: bool, accent: u32) -> Theme {
        let surface = if dark { 0x272727 } else { 0xFFFFFF };
        let accent = readable(accent, surface, if dark { 0xFFFFFF } else { 0x000000 });
        let on_accent = if contrast(accent, 0xFFFFFF) >= 4.5 { 0xFFFFFF } else { 0x101010 };
        if dark {
            Theme {
                dark,
                nav: 0x1F1F1F,
                surface,
                raised: 0x303030,
                hover: 0x333333,
                pressed: 0x2D2D2D,
                selected: tint(surface, accent, 0.20, 0xB0B0B0),
                line: 0x3A3A3A,
                text: 0xF2F2F2,
                muted: 0xB0B0B0,
                accent,
                on_accent,
                danger: 0xFF8A80,
            }
        } else {
            Theme {
                dark,
                nav: 0xF1F2F4,
                surface,
                raised: 0xF5F6F8,
                hover: 0xEFF0F2,
                pressed: 0xE6E8EB,
                selected: tint(surface, accent, 0.13, 0x585C63),
                line: 0xE3E5E8,
                text: 0x1A1A1A,
                muted: 0x585C63,
                accent,
                on_accent,
                danger: 0xB3261E,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_in_both_themes_with_awkward_accents() {
        for dark in [false, true] {
            for accent in [0xFFFF00, 0x000080, 0x0078D4, 0x7F7F7F] {
                let t = Theme::with_accent(dark, accent);
                for bg in [t.surface, t.nav, t.hover, t.selected, t.raised] {
                    assert!(contrast(t.text, bg) >= 4.5);
                    assert!(contrast(t.muted, bg) >= 4.5, "muted {dark} {accent:06x} {bg:06x}");
                }
                assert!(contrast(t.accent, t.surface) >= 4.5);
                assert!(contrast(t.on_accent, t.accent) >= 4.0);
            }
        }
    }
}
