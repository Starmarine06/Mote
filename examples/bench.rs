//! Times each part of a refresh: cargo run --release --example bench
use mote::model::{perf::Perf, processes::Sampler};
use mote::ui::{app::App, pages::Page};
use std::time::Instant;
use windows_sys::Win32::Graphics::Gdi::*;

fn time(label: &str, mut f: impl FnMut()) {
    f();
    let start = Instant::now();
    for _ in 0..50 {
        f();
    }
    println!("{label:<28}{:>7.2} ms", start.elapsed().as_secs_f64() * 20.0);
}

fn main() {
    let (mut sampler, mut list, mut perf) = (Sampler::default(), Vec::new(), Perf::new());
    time("process snapshot", || sampler.refresh(&mut list));
    time("all performance counters", || perf.refresh());
    perf.watch_gpu(true);
    time("gpu counters", || perf.watch_gpu(true));
    perf.watch_gpu(false);
    time("icon: read cpu and memory", || perf.refresh_for_icon());
    let gauge = mote::ui::live_icon::Gauge::new(mote::ui::live_icon::IconMode::Both, 50.0, 60.0).unwrap();
    time("icon: draw one", || unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon(gauge.icon(48));
    });
    let mut app = App::new(120, true, Some(Page::Processes), Some(true));
    app.width = 1200;
    app.height = 800;
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, app.width, app.height);
        SelectObject(dc, bitmap);
        time("whole refresh (data+rows)", || app.refresh());
        time("paint Processes", || app.paint(dc));
        time("back buffer create/destroy", || {
            let b = CreateCompatibleBitmap(screen, 1200, 800);
            DeleteObject(b);
        });
        ReleaseDC(std::ptr::null_mut(), screen);
    }
}
