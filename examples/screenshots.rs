//! Store screenshots drawn from made-up data, so nothing from this PC appears:
//! cargo run --release --example screenshots -- <folder>
use mote::model::perf::History;
use mote::model::processes::Process;
use mote::model::services::Service;
use mote::model::startup;
use mote::ui::app::App;
use mote::ui::pages::Page;
use std::io::Write;
use windows_sys::Win32::Graphics::Gdi::*;

const W: i32 = 1920;
const H: i32 = 1080;
const MB: u64 = 1 << 20;

fn process(pid: u32, title: &str, count: u32, memory: u64, cpu: f32, window: bool, session: u32) -> Vec<Process> {
    (0..count)
        .map(|i| Process {
            pid: pid + i * 4,
            parent: 0,
            created: (pid + i) as i64,
            name: format!("{}.exe", title.to_lowercase().replace(' ', "")).into(),
            path: format!(r"C:\Demo\{title}.exe").into(),
            title: title.into(),
            user: if session == 0 { "SYSTEM".into() } else { "alex".into() },
            cpu: cpu / count as f32,
            gpu: 0.0,
            network: 0,
            memory: memory * MB / count as u64,
            io: (cpu * 40_000.0) as u64,
            threads: 8 + pid % 30,
            handles: 200 + pid % 700,
            session,
            suspended: false,
            has_window: window && i == 0,
        })
        .collect()
}

fn processes() -> Vec<Process> {
    [
        process(4120, "Sky Raiders", 1, 2310, 31.0, true, 1),
        process(5216, "Web Browser", 12, 1180, 4.2, true, 1),
        process(6012, "Photo Studio", 1, 640, 1.3, true, 1),
        process(7044, "Music Player", 3, 214, 0.6, true, 1),
        process(8128, "Notes", 1, 86, 0.0, true, 1),
        process(9004, "Chat", 5, 402, 0.8, false, 1),
        process(9500, "Cloud Sync", 2, 168, 0.3, false, 1),
        process(9800, "Game Launcher", 4, 236, 0.2, false, 1),
        process(10240, "Audio Driver Panel", 1, 42, 0.0, false, 1),
        process(11000, "Update Helper", 1, 18, 0.0, false, 1),
        process(1200, "Service Host", 24, 380, 0.9, false, 0),
        process(1600, "Antivirus Engine", 1, 244, 0.5, false, 0),
        process(1800, "Search Indexer", 1, 96, 0.1, false, 0),
    ]
    .concat()
}

/// A wavy minute of history around `middle`.
fn wave(history: &mut History, middle: f32, swing: f32) {
    history.0.clear();
    for i in 0..60 {
        let x = i as f32;
        history.0.push_back((middle + swing * ((x / 3.1).sin() * 0.7 + (x / 1.3).sin() * 0.3)).max(0.0));
    }
}

fn fill(app: &mut App) {
    app.data.processes = processes();
    app.data.services = [
        ("AudioSrv", "Audio", 1204, 4),
        ("BackupSvc", "Backup Service", 0, 1),
        ("Dhcp", "DHCP Client", 1388, 4),
        ("Dnscache", "DNS Client", 1450, 4),
        ("EventLog", "Windows Event Log", 1512, 4),
        ("PrintSpooler", "Print Spooler", 0, 1),
        ("Themes", "Themes", 1760, 4),
        ("WlanSvc", "WLAN AutoConfig", 1912, 4),
    ]
    .iter()
    .map(|&(name, title, pid, state)| Service { name: name.into(), title: title.into(), pid, state })
    .collect();
    // Borrow the shape of a real entry, then replace everything in it.
    if let Some(model) = startup::list().first().cloned() {
        app.data.startup = [("Chat", true), ("Cloud Sync", true), ("Game Launcher", false), ("Music Player", false)]
            .iter()
            .map(|&(name, enabled)| {
                let mut e = model.clone();
                e.name = name.into();
                e.command = format!(r"C:\Demo\{name}.exe");
                e.path = e.command.clone();
                e.scope = "Current user";
                e.enabled = enabled;
                e
            })
            .collect();
    }
    let p = &mut app.perf;
    p.cpu = 42.0;
    p.cpu_name = "8-core processor".into();
    p.base_mhz = 3200;
    (p.physical_cores, p.processes, p.threads, p.handles, p.uptime) = (8, 186, 2714, 91_320, 15_840);
    (p.memory_total, p.memory_used) = (16 << 30, 9 << 30);
    (p.committed, p.commit_limit, p.cached) = (12 << 30, 24 << 30, 4 << 30);
    (p.paged_pool, p.nonpaged_pool) = (620 * MB, 410 * MB);
    (p.disk_active, p.disk_available, p.net_name) = (6.0, true, "Wi-Fi adapter".into());
    wave(&mut p.cpu_history, 42.0, 18.0);
    wave(&mut p.memory_history, 56.0, 2.0);
    wave(&mut p.disk_history, 9.0, 8.0);
    wave(&mut p.net_history, 300_000.0, 240_000.0);
    (p.net_receive, p.net_send) = (262_000, 41_000);
    // No made-up graphics figures: leave the adapters off the picture.
    p.watch_gpu(false);
    app.rebuild();
}

fn save(path: &str, info: &BITMAPINFOHEADER, pixels: &[u8]) {
    let mut out = b"BM".to_vec();
    for v in [54 + pixels.len() as u32, 0, 54] {
        out.extend(v.to_le_bytes());
    }
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(&out).unwrap();
    file.write_all(unsafe { std::slice::from_raw_parts((info as *const BITMAPINFOHEADER).cast(), 40) }).unwrap();
    file.write_all(pixels).unwrap();
}

fn main() {
    let folder = std::env::args().nth(1).expect("output folder");
    let shots = [
        ("1-processes", Page::Processes, true),
        ("2-performance", Page::Performance, true),
        ("3-startup", Page::Startup, true),
        ("4-services", Page::Services, true),
        ("5-processes-light", Page::Processes, false),
    ];
    for (name, page, dark) in shots {
        let mut app = App::new(144, true, Some(page), Some(dark));
        (app.width, app.height) = (W, H);
        app.settings.gpu_column = false;
        app.settings.net_column = false;
        fill(&mut app);
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = 40;
            (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (W, H);
            (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount) = (1, 32);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            SelectObject(dc, bitmap);
            app.paint(dc);
            GdiFlush();
            let pixels = std::slice::from_raw_parts(bits as *const u8, (W * H * 4) as usize);
            save(&format!(r"{folder}\{name}.bmp"), &info.bmiHeader, pixels);
            DeleteDC(dc);
            DeleteObject(bitmap);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
    }
}
