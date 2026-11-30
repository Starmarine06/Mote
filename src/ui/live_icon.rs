//! A window icon that is a tiny load meter: bars that fill with CPU and memory
//! use, turning amber and then red. Drawn straight into pixels.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconMode {
    Both,
    Cpu,
    Memory,
    Off,
}

impl From<u32> for IconMode {
    fn from(value: u32) -> IconMode {
        match value {
            1 => IconMode::Cpu,
            2 => IconMode::Memory,
            3 => IconMode::Off,
            _ => IconMode::Both,
        }
    }
}

const TILE: u32 = 0xFF20_2228;
const TRACK: u32 = 0xFF3E_424C;
const CPU: u32 = 0xFF60_B8FF;
const MEMORY: u32 = 0xFF7E_DB9C;
const BUSY: u32 = 0xFFFF_C14D;
const FULL: u32 = 0xFFFF_6B5E;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bar {
    /// Filled height in steps; coarse so that small jitter does not redraw.
    level: u8,
    color: u32,
}

const STEPS: u8 = 20;

fn bar(percent: f32, normal: u32) -> Bar {
    let color = if percent >= 90.0 {
        FULL
    } else if percent >= 75.0 {
        BUSY
    } else {
        normal
    };
    Bar { level: (percent.clamp(0.0, 100.0) / 100.0 * STEPS as f32).round() as u8, color }
}

/// Everything the picture depends on, so equal gauges mean equal icons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gauge {
    first: Bar,
    second: Option<Bar>,
}

impl Gauge {
    /// `None` means show the ordinary program icon.
    pub fn new(mode: IconMode, cpu: f32, memory: f32) -> Option<Gauge> {
        let (first, second) = match mode {
            IconMode::Both => (bar(cpu, CPU), Some(bar(memory, MEMORY))),
            IconMode::Cpu => (bar(cpu, CPU), None),
            IconMode::Memory => (bar(memory, MEMORY), None),
            IconMode::Off => return None,
        };
        Some(Gauge { first, second })
    }

    /// Top-down 0xAARRGGBB pixels.
    pub fn pixels(&self, size: i32) -> Vec<u32> {
        let mut pixels = vec![0u32; (size * size) as usize];
        let mut fill = |x0: i32, y0: i32, x1: i32, y1: i32, color: u32| {
            for y in y0.max(0)..y1.min(size) {
                for x in x0.max(0)..x1.min(size) {
                    pixels[(y * size + x) as usize] = color;
                }
            }
        };
        // Tile with the corner pixels left clear.
        let corner = (size / 8).max(1);
        fill(corner, 0, size - corner, size, TILE);
        fill(0, corner, size, size - corner, TILE);

        let pad = (size / 8).max(2);
        let inner = size - 2 * pad;
        let mut draw = |x0: i32, x1: i32, bar: Bar| {
            // Any load at all shows at least one pixel.
            let height = ((inner * bar.level as i32 + STEPS as i32 / 2) / STEPS as i32).max(1);
            fill(x0, pad, x1, pad + inner, TRACK);
            fill(x0, pad + inner - height, x1, pad + inner, bar.color);
        };
        match self.second {
            Some(second) => {
                let gap = (size / 10).max(2);
                let width = (inner - gap) / 2;
                draw(pad, pad + width, self.first);
                draw(size - pad - width, size - pad, second);
            }
            None => draw(pad + inner / 6, size - pad - inner / 6, self.first),
        }
        pixels
    }

    /// The caller owns the icon and destroys it.
    pub fn icon(&self, size: i32) -> HICON {
        let pixels = self.pixels(size);
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = size;
            info.bmiHeader.biHeight = -size;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let color = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if color.is_null() {
                return null_mut();
            }
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
            let mask = CreateBitmap(size, size, 1, 1, null());
            let description = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let icon = CreateIconIndirect(&description);
            DeleteObject(color);
            DeleteObject(mask);
            icon
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(pixels: &[u32], color: u32) -> usize {
        pixels.iter().filter(|&&p| p == color).count()
    }

    #[test]
    fn bars_grow_with_load_and_change_colour() {
        for size in [16, 20, 24, 32, 48] {
            let low = Gauge::new(IconMode::Both, 10.0, 40.0).unwrap().pixels(size);
            let high = Gauge::new(IconMode::Both, 60.0, 40.0).unwrap().pixels(size);
            assert!(count(&high, CPU) > count(&low, CPU), "size {size}");
            assert_eq!(count(&high, MEMORY), count(&low, MEMORY));
            assert_eq!(low[0], 0, "corner stays clear");
        }
        let hot = Gauge::new(IconMode::Cpu, 97.0, 0.0).unwrap().pixels(32);
        assert!(count(&hot, FULL) > 0 && count(&hot, CPU) == 0);
    }

    #[test]
    fn small_jitter_does_not_redraw_and_off_means_plain() {
        let a = Gauge::new(IconMode::Both, 41.0, 60.0);
        assert_eq!(a, Gauge::new(IconMode::Both, 41.9, 60.4));
        assert_ne!(a, Gauge::new(IconMode::Both, 52.0, 60.0));
        assert_eq!(Gauge::new(IconMode::Off, 50.0, 50.0), None);
        assert!(!Gauge::new(IconMode::Memory, 0.0, 50.0).unwrap().icon(32).is_null());
    }
}
