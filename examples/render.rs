//! Draws a page to a bitmap without opening a window:
//! cargo run --release --example render -- <page 1-6> <resource 0-5> <out.bmp> [gpu]
use mote::ui::{app::App, pages::Page};
use std::io::Write;
use windows_sys::Win32::Graphics::Gdi::*;

const W: i32 = 1200;
const H: i32 = 800;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let page = Page::ALL[args[0].parse::<usize>().unwrap() - 1];
    let resource: i32 = args[1].parse().unwrap();
    let mut app = App::new(120, true, Some(page), Some(true));
    (app.width, app.height) = (W, H);
    if args.get(3).is_some_and(|a| a == "gpu") {
        app.toggle_gpu_column();
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (W, H);
        (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount) = (1, 32);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        SelectObject(dc, bitmap);
        app.paint(dc);
        // Click the wanted entry in the resource list.
        if page == Page::Performance {
            app.mouse_down(365, 107 + resource * 85, false);
            app.mouse_up(365, 107 + resource * 85);
        }
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            app.refresh();
        }
        app.paint(dc);
        GdiFlush();
        let pixels = std::slice::from_raw_parts(bits as *const u8, (W * H * 4) as usize);
        let mut file = std::fs::File::create(&args[2]).unwrap();
        let mut header = b"BM".to_vec();
        for v in [54 + pixels.len() as u32, 0, 54] {
            header.extend(v.to_le_bytes());
        }
        file.write_all(&header).unwrap();
        file.write_all(std::slice::from_raw_parts((&info.bmiHeader as *const BITMAPINFOHEADER).cast(), 40)).unwrap();
        file.write_all(pixels).unwrap();
    }
}
