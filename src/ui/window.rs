//! The Win32 window: messages, menus, dialogs and carrying out actions.

use super::app::{App, Effect};
use super::live_icon::IconMode;
use super::pages::{Item, Page};
use crate::model::actions::{self, Target, PRIORITIES};
use crate::model::replace::{Replacement, Status};
use crate::model::services::{self, Control};
use crate::model::{startup, users};
use crate::sys::wide;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[link(name = "ntdll")]
extern "system" {
    fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32;
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

const TIMER: usize = 1;
/// Slow tick used while minimised, only to keep the icon current.
const MINIMISED_MS: u32 = 2000;
const WM_SERVICE_DONE: u32 = WM_APP + 1;
const WM_MOUSELEAVE_: u32 = 0x02A3;

/// Runs `f` on the state. Returns `None` if a message arrives while the state is
/// already in use, which is then safe to ignore.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut app| app.as_mut().map(f)))
}

/// Paints at once: input is delivered before WM_PAINT, so a delayed paint would
/// let a click land on rows that have already moved.
fn repaint(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, null(), 0);
        UpdateWindow(hwnd);
    }
}

fn set_timer(hwnd: HWND) {
    let (ms, icon) = with(|a| (a.settings.speed_ms, a.settings.icon)).unwrap_or((1000, IconMode::Off));
    unsafe {
        KillTimer(hwnd, TIMER);
        let ms = match (IsIconic(hwnd) != 0, icon) {
            _ if ms == 0 => 0,
            (false, _) => ms,
            (true, IconMode::Off) => 0,
            (true, _) => ms.max(MINIMISED_MS),
        };
        if ms != 0 {
            SetTimer(hwnd, TIMER, ms, None);
        }
    }
}

/// Redraws the title bar and taskbar icon when the load has visibly changed.
fn update_icon(hwnd: HWND) {
    let Some(Some(change)) = with(|a| a.icon_change()) else { return };
    unsafe {
        for (which, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let size = GetSystemMetricsForDpi(metric, GetDpiForWindow(hwnd));
            // A null icon falls back to the one in the program file.
            let icon = change.map_or(null_mut(), |gauge| gauge.icon(size));
            let old = SendMessageW(hwnd, WM_SETICON, which as WPARAM, icon as LPARAM);
            if old != 0 {
                DestroyIcon(old as HICON);
            }
        }
    }
}

/// Title bar and popup menus follow the theme.
fn style_window(hwnd: HWND) {
    let Some((dark, caption)) = with(|a| (a.theme.dark, a.theme.nav)) else { return };
    unsafe {
        let value = dark as i32;
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&value as *const i32).cast(), 4);
        let color = super::canvas::colorref(caption);
        DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR as u32, (&color as *const u32).cast(), 4);
        // Undocumented uxtheme ordinals 135 and 136; menus stay light without them.
        let uxtheme = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if !uxtheme.is_null() {
            if let Some(f) = GetProcAddress(uxtheme, 135 as *const u8) {
                let set_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
                set_mode(if dark { 2 } else { 3 });
            }
            if let Some(f) = GetProcAddress(uxtheme, 136 as *const u8) {
                let flush: extern "system" fn() = std::mem::transmute(f);
                flush();
            }
        }
    }
}

fn message(hwnd: HWND, text: &str) {
    unsafe { MessageBoxW(hwnd, wide(text).as_ptr(), wide("Mote").as_ptr(), MB_ICONWARNING) };
}

/// Defaults to No.
fn confirm(hwnd: HWND, text: &str) -> bool {
    let flags = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2;
    unsafe { MessageBoxW(hwnd, wide(text).as_ptr(), wide("Mote").as_ptr(), flags) == IDYES }
}

fn refused(hwnd: HWND) {
    let hint = if with(|a| a.elevated) == Some(true) {
        "Windows protects this one, or it has already exited."
    } else {
        "It may have exited already. If not, open the menu (...) and choose Restart as administrator."
    };
    message(hwnd, &format!("Windows refused the request. {hint}"));
}

fn end_processes(hwnd: HWND, targets: &[Target], question: Option<&str>) {
    if targets.is_empty() {
        return;
    }
    let dangerous = targets.iter().any(|&t| actions::is_critical(t) || with(|a| a.is_system(t)) == Some(true));
    if dangerous && !confirm(hwnd, "This includes a Windows process. Ending it can crash or restart your PC. End it anyway?")
    {
        return;
    }
    if !dangerous && question.is_some_and(|q| !confirm(hwnd, q)) {
        return;
    }
    let me = std::process::id();
    let mut failed = 0;
    for &t in targets.iter().filter(|t| t.pid != me) {
        if !actions::end(t) {
            failed += 1;
        }
    }
    // With several processes, some children exit on their own once the parent ends.
    if failed == targets.len() {
        refused(hwnd);
    }
}

// ---- menus -------------------------------------------------------------

struct Menu(HMENU);

impl Menu {
    fn new() -> Menu {
        Menu(unsafe { CreatePopupMenu() })
    }
    fn item(&self, id: u32, text: &str, checked: bool) -> &Menu {
        let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
        unsafe { AppendMenuW(self.0, flags, id as usize, wide(text).as_ptr()) };
        self
    }
    fn separator(&self) -> &Menu {
        unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, null()) };
        self
    }
    /// The parent menu owns the submenu from here on.
    fn submenu(&self, text: &str, sub: Menu) -> &Menu {
        unsafe { AppendMenuW(self.0, MF_POPUP, sub.0 as usize, wide(text).as_ptr()) };
        std::mem::forget(sub);
        self
    }
    /// Shows at client coordinates and returns the chosen id, 0 for none.
    fn run(&self, hwnd: HWND, x: i32, y: i32, align_right: bool) -> u32 {
        unsafe {
            let mut p = POINT { x, y };
            ClientToScreen(hwnd, &mut p);
            SetForegroundWindow(hwnd);
            let mut flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
            if align_right {
                flags |= TPM_RIGHTALIGN;
            }
            TrackPopupMenu(self.0, flags, p.x, p.y, 0, hwnd, null()) as u32
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe { DestroyMenu(self.0) };
    }
}

const M_END: u32 = 1;
const M_TREE: u32 = 2;
const M_SUSPEND: u32 = 3;
const M_RESUME: u32 = 4;
const M_EFFICIENCY_ON: u32 = 5;
const M_EFFICIENCY_OFF: u32 = 6;
const M_LOCATION: u32 = 7;
const M_SEARCH: u32 = 8;
const M_PROPERTIES: u32 = 9;
const M_DETAILS: u32 = 10;
const M_EXPAND: u32 = 11;
const M_PRIMARY: u32 = 12;
const M_SECONDARY: u32 = 13;
const M_REMOVE: u32 = 14;
const M_PRIORITY: u32 = 20; // ..25
const M_CPU_ALL: u32 = 99;
const M_CPU: u32 = 100; // ..163

fn process_menu(hwnd: HWND, x: i32, y: i32) {
    // Everything is copied out first: the list keeps refreshing under the menu.
    let Some(Some((row, targets, name, path, page))) = with(|a| {
        let row = a.selected_row()?;
        let (name, path) = match row.item {
            Item::Process(i) => (a.data.processes[i].name.to_string(), a.data.processes[i].path.to_string()),
            Item::Group(g) => {
                let p = &a.data.processes[a.data.groups[g].members[0]];
                (p.name.to_string(), p.path.to_string())
            }
            Item::Startup(i) => (a.data.startup[i].name.clone(), a.data.startup[i].path.clone()),
            Item::Service(i) => (a.data.services[i].name.clone(), String::new()),
            _ => (String::new(), String::new()),
        };
        Some((row, a.targets(&row), name, path, a.page))
    }) else {
        return;
    };

    let menu = Menu::new();
    let single = (targets.len() == 1).then(|| targets[0]);
    let mut affinity = None;
    match row.item {
        Item::Process(_) | Item::Group(_) => {
            if row.expandable {
                menu.item(M_EXPAND, if row.expanded { "Collapse" } else { "Expand" }, false).separator();
            }
            menu.item(M_END, "End task\tDel", false).item(M_TREE, "End process tree", false).separator();
            menu.item(M_SUSPEND, "Suspend", false).item(M_RESUME, "Resume", false);
            menu.item(M_EFFICIENCY_ON, "Turn on efficiency mode", false);
            menu.item(M_EFFICIENCY_OFF, "Turn off efficiency mode", false);
            if let Some(target) = single {
                let current = actions::priority(target);
                let sub = Menu::new();
                for (i, (label, class)) in PRIORITIES.iter().enumerate() {
                    sub.item(M_PRIORITY + i as u32, label, *class == current);
                }
                menu.submenu("Set priority", sub);
                affinity = actions::affinity(target);
                if let Some((mine, system)) = affinity {
                    let sub = Menu::new();
                    sub.item(M_CPU_ALL, "All processors", mine == system).separator();
                    for cpu in (0..usize::BITS).filter(|i| system >> i & 1 == 1) {
                        sub.item(M_CPU + cpu, &format!("CPU {cpu}"), mine >> cpu & 1 == 1);
                    }
                    menu.submenu("Set affinity", sub);
                }
            }
            menu.separator().item(M_LOCATION, "Open file location", false).item(M_SEARCH, "Search online", false);
            menu.item(M_PROPERTIES, "Properties", false);
            if page != Page::Details && single.is_some() {
                menu.separator().item(M_DETAILS, "Go to details", false);
            }
        }
        Item::Startup(_) | Item::Service(_) | Item::Session(_) => {
            let Some((primary, secondary)) = with(|a| a.page_buttons()) else { return };
            if let Some(label) = primary {
                menu.item(M_PRIMARY, label, false);
            }
            if let Some(label) = secondary {
                menu.item(M_SECONDARY, label, false);
            }
            if let Item::Startup(i) = row.item {
                if with(|a| a.data.startup.get(i).is_some_and(|e| e.removable())) == Some(true) {
                    menu.item(M_REMOVE, "Remove from startup", false);
                }
            }
            if matches!(row.item, Item::Startup(_)) && !path.is_empty() {
                menu.separator().item(M_LOCATION, "Open file location", false).item(M_PROPERTIES, "Properties", false);
            }
            if !matches!(row.item, Item::Session(_)) {
                menu.item(M_SEARCH, "Search online", false);
            }
        }
        Item::Header(..) => return,
    }

    let choice = menu.run(hwnd, x, y, false);
    let mut ok = true;
    match choice {
        0 => return,
        M_END => end_processes(hwnd, &targets, None),
        M_TREE => {
            let all = with(|a| {
                let mut all: Vec<Target> = Vec::new();
                for &root in &targets {
                    for t in actions::tree(&a.data.processes, root) {
                        if !all.contains(&t) {
                            all.push(t);
                        }
                    }
                }
                all
            })
            .unwrap_or_default();
            end_processes(hwnd, &all, Some("End this process and every process it started?"));
        }
        M_SUSPEND | M_RESUME => {
            let me = std::process::id();
            let dangerous = targets.iter().any(|&t| with(|a| a.is_system(t)) == Some(true));
            if choice == M_SUSPEND && dangerous && !confirm(hwnd, "Suspending a Windows process can freeze your PC. Suspend it anyway?") {
                return;
            }
            for &t in targets.iter().filter(|t| t.pid != me) {
                ok &= if choice == M_SUSPEND { actions::suspend(t) } else { actions::resume(t) };
            }
        }
        M_EFFICIENCY_ON | M_EFFICIENCY_OFF => {
            for &t in &targets {
                ok &= actions::set_efficiency(t, choice == M_EFFICIENCY_ON);
            }
        }
        M_LOCATION => ok = actions::open_location(hwnd, &path),
        M_SEARCH => ok = actions::search_online(hwnd, &name),
        M_PROPERTIES => ok = actions::properties(hwnd, &path),
        M_DETAILS => {
            with(|a| a.go_to_details(targets[0].pid));
        }
        M_EXPAND => {
            with(|a| a.toggle_expanded(row.key));
        }
        M_PRIMARY => return run(hwnd, Effect::Primary),
        M_REMOVE => {
            if let Item::Startup(i) = row.item {
                remove_from_startup(hwnd, i);
            }
            return;
        }
        M_SECONDARY => return run(hwnd, Effect::Secondary),
        M_CPU_ALL => ok = single.zip(affinity).is_some_and(|(t, (_, system))| actions::set_affinity(t, system)),
        c if c >= M_CPU => {
            if let (Some(t), Some((mine, _))) = (single, affinity) {
                // At least one processor has to stay selected.
                let mask = mine ^ (1usize << (c - M_CPU));
                ok = mask != 0 && actions::set_affinity(t, mask);
            }
        }
        c if (M_PRIORITY..M_PRIORITY + 6).contains(&c) => {
            ok = single.is_some_and(|t| actions::set_priority(t, PRIORITIES[(c - M_PRIORITY) as usize].1));
        }
        _ => {}
    }
    if !ok {
        refused(hwnd);
    }
    run(hwnd, Effect::Refresh);
}

fn options_menu(hwnd: HWND, x: i32, y: i32) {
    let Some((speed, theme, on_top, elevated)) =
        with(|a| (a.settings.speed_ms, a.settings.theme, a.settings.on_top, a.elevated))
    else {
        return;
    };
    let speeds = [("High", 500), ("Normal", 1000), ("Low", 4000), ("Paused", 0)];
    let speed_menu = Menu::new();
    for (i, (label, ms)) in speeds.iter().enumerate() {
        speed_menu.item(10 + i as u32, label, speed == *ms);
    }
    let theme_menu = Menu::new();
    for (i, label) in ["Same as Windows", "Light", "Dark"].iter().enumerate() {
        theme_menu.item(20 + i as u32, label, theme == i as u32);
    }
    let menu = Menu::new();
    menu.item(1, "Refresh now\tF5", false).submenu("Update speed", speed_menu).submenu("Theme", theme_menu);
    let icon_menu = Menu::new();
    let shown = with(|a| a.settings.icon);
    for (i, label) in ["CPU and memory", "CPU only", "Memory only", "Plain Mote icon"].iter().enumerate() {
        icon_menu.item(30 + i as u32, label, shown == Some(IconMode::from(i as u32)));
    }
    menu.submenu("Live icon", icon_menu);
    menu.item(2, "Always on top", on_top);
    menu.item(5, "Show GPU column", with(|a| a.settings.gpu_column) == Some(true));
    let network = with(|a| a.settings.net_column && a.elevated) == Some(true);
    menu.item(6, "Show network column", network);
    let replaced = Replacement::system().status() == Status::Mote;
    menu.separator();
    // A Store package may not take over a system shortcut.
    if !crate::sys::is_packaged() {
        menu.item(4, "Open on Ctrl+Shift+Esc instead of Task Manager", replaced);
    }
    if !elevated {
        menu.item(3, "Restart as administrator", false);
    }
    match menu.run(hwnd, x, y, true) {
        1 => run(hwnd, Effect::Refresh),
        2 => {
            with(|a| a.settings.on_top = !a.settings.on_top);
            apply_on_top(hwnd);
        }
        3 => {
            if actions::restart_elevated(hwnd) {
                unsafe { DestroyWindow(hwnd) };
            }
        }
        4 => toggle_replacement(hwnd),
        6 => toggle_network(hwnd),
        5 => {
            with(App::toggle_gpu_column);
            repaint(hwnd);
        }
        c @ 10..=13 => {
            with(|a| a.settings.speed_ms = speeds[(c - 10) as usize].1);
            set_timer(hwnd);
        }
        c @ 30..=33 => {
            with(|a| a.settings.icon = IconMode::from(c - 30));
            update_icon(hwnd);
            set_timer(hwnd);
        }
        c @ 20..=22 => {
            with(|a| {
                a.settings.theme = c - 20;
                a.apply_theme();
            });
            style_window(hwnd);
            repaint(hwnd);
        }
        _ => {}
    }
}

/// The Windows "Open" box, for anything that can be started.
fn pick_file(hwnd: HWND) -> Option<String> {
    let filter: Vec<u16> = "Apps and scripts\0*.exe;*.lnk;*.bat;*.cmd;*.ps1;*.vbs;*.js;*.py;*.pyw;*.jar\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = wide("Add to startup");
    let mut path = [0u16; 1024];
    unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = hwnd;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = path.as_mut_ptr();
        dialog.nMaxFile = path.len() as u32;
        dialog.lpstrTitle = title.as_ptr();
        // A chosen shortcut stays a shortcut, and the working folder stays put.
        dialog.Flags = OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS | OFN_EXPLORER;
        (GetOpenFileNameW(&mut dialog) != 0).then(|| crate::sys::from_wide(&path))
    }
}

/// Shows exactly what will run before anything is written.
fn add_to_startup(hwnd: HWND, path: &str) {
    let command = startup::command_for(path);
    let question = format!("Start this every time you sign in?\n\n{path}\n\nWindows will run:\n{command}");
    let flags = MB_YESNO | MB_ICONQUESTION;
    if unsafe { MessageBoxW(hwnd, wide(&question).as_ptr(), wide("Mote").as_ptr(), flags) } != IDYES {
        return;
    }
    match startup::add(path) {
        Ok(name) => {
            with(|a| a.show_startup(&name));
        }
        Err(problem) => message(hwnd, &problem),
    }
    repaint(hwnd);
}

/// Files dragged onto the window are offered for startup.
fn dropped(hwnd: HWND, drop: HDROP) {
    let mut paths = Vec::new();
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
        for index in 0..count.min(10) {
            let mut path = [0u16; 1024];
            if DragQueryFileW(drop, index, path.as_mut_ptr(), path.len() as u32) > 0 {
                paths.push(crate::sys::from_wide(&path));
            }
        }
        DragFinish(drop);
        SetForegroundWindow(hwnd);
    }
    for path in paths {
        add_to_startup(hwnd, &path);
    }
}

fn remove_from_startup(hwnd: HWND, row: usize) {
    let Some(entry) = with(|a| a.data.startup.get(row).cloned()).flatten() else { return };
    let question = format!("Remove {} from startup? The program itself stays installed.", entry.name);
    if !confirm(hwnd, &question) {
        return;
    }
    if !startup::remove(&entry) {
        refused(hwnd);
    }
    run(hwnd, Effect::Refresh);
}

fn toggle_network(hwnd: HWND) {
    if with(|a| a.elevated) != Some(true) {
        if confirm(hwnd, "Windows only shows network use per app to administrators. Restart Mote as administrator now? Then choose this option again.")
            && actions::restart_elevated(hwnd)
        {
            unsafe { DestroyWindow(hwnd) };
        }
        return;
    }
    with(App::toggle_net_column);
    repaint(hwnd);
}

fn toggle_replacement(hwnd: HWND) {
    if with(|a| a.elevated) != Some(true) {
        if confirm(hwnd, "Changing what Ctrl+Shift+Esc opens needs administrator rights. Restart Mote as administrator now? Then choose this option again.")
            && actions::restart_elevated(hwnd)
        {
            unsafe { DestroyWindow(hwnd) };
        }
        return;
    }
    let replacement = Replacement::system();
    let question = match replacement.status() {
        Status::Mote => {
            if !replacement.disable() {
                refused(hwnd);
            }
            return;
        }
        Status::Off => "Open Mote instead of Task Manager from now on? A copy is installed in Program Files. You can switch this off here at any time.".to_string(),
        Status::Other(other) => format!("{other} currently opens instead of Task Manager. Replace it with Mote?"),
    };
    if confirm(hwnd, &question) {
        let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| replacement.enable(&exe));
        if let Err(problem) = result {
            message(hwnd, &problem);
        }
    }
}

/// Pressing Ctrl+Shift+Esc again brings the open window forward.
fn focus_existing() -> bool {
    unsafe {
        let hwnd = FindWindowW(wide("MoteWindow").as_ptr(), null());
        if hwnd.is_null() {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd) != 0
    }
}

fn apply_on_top(hwnd: HWND) {
    let on_top = with(|a| a.settings.on_top) == Some(true);
    let after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// The Windows "Run" box (shell32 ordinal 61).
fn run_dialog(hwnd: HWND) {
    unsafe {
        let shell = LoadLibraryW(wide("shell32.dll").as_ptr());
        if let Some(f) = GetProcAddress(shell, 61 as *const u8) {
            let dialog: extern "system" fn(HWND, HICON, *const u16, *const u16, *const u16, u32) -> i32 =
                std::mem::transmute(f);
            dialog(hwnd, null_mut(), null(), null(), null(), 0);
        }
    }
}

/// What a header button does on the current page.
fn page_action(hwnd: HWND, secondary: bool) {
    let Some(Some(row)) = with(|a| a.selected_row()) else { return };
    match row.item {
        Item::Process(_) | Item::Group(_) => {
            let targets = with(|a| a.targets(&row)).unwrap_or_default();
            end_processes(hwnd, &targets, None);
        }
        Item::Startup(i) => {
            let Some(entry) = with(|a| a.data.startup.get(i).cloned()).flatten() else { return };
            if !startup::set_enabled(&entry, !entry.enabled) {
                refused(hwnd);
            }
            with(|a| a.reload_page_data());
        }
        Item::Session(i) => {
            let Some(session) = with(|a| a.data.sessions.get(i).cloned()).flatten() else { return };
            let question = if secondary {
                format!("Disconnect {}? Their programs keep running.", session.user)
            } else {
                format!("Sign off {}? Unsaved work in that session will be lost.", session.user)
            };
            if !confirm(hwnd, &question) {
                return;
            }
            let ok = if secondary { users::disconnect(session.id) } else { users::sign_off(session.id) };
            if !ok {
                refused(hwnd);
            }
        }
        Item::Service(i) => {
            let Some(service) = with(|a| a.data.services.get(i).cloned()).flatten() else { return };
            let what = match (secondary, service.state) {
                (false, _) => Control::Restart,
                (true, 4) => Control::Stop,
                _ => Control::Start,
            };
            let verb = match what {
                Control::Start => None,
                Control::Stop => Some("Stop"),
                Control::Restart => Some("Restart"),
            };
            if verb.is_some_and(|v| !confirm(hwnd, &format!("{v} the service {}?", service.name))) {
                return;
            }
            // Stopping can take seconds, so it happens off the UI thread.
            let window = hwnd as isize;
            std::thread::spawn(move || {
                let ok = services::control(&service.name, what);
                unsafe { PostMessageW(window as HWND, WM_SERVICE_DONE, ok as usize, 0) };
            });
            return;
        }
        Item::Header(..) => return,
    }
    run(hwnd, Effect::Refresh);
}

fn clipboard_text(hwnd: HWND) -> String {
    const CF_UNICODETEXT: u32 = 13;
    let mut text = String::new();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return text;
        }
        let data = GetClipboardData(CF_UNICODETEXT);
        if !data.is_null() {
            let locked = GlobalLock(data) as *const u16;
            if !locked.is_null() {
                text = crate::sys::from_wide_ptr(locked);
                GlobalUnlock(data);
            }
        }
        CloseClipboard();
    }
    text
}

fn run(hwnd: HWND, effect: Effect) {
    match effect {
        Effect::None => {}
        Effect::Primary => page_action(hwnd, false),
        Effect::Secondary => page_action(hwnd, true),
        Effect::AddStartup => {
            if let Some(path) = pick_file(hwnd) {
                add_to_startup(hwnd, &path);
            }
        }
        Effect::RunTask => {
            run_dialog(hwnd);
            run(hwnd, Effect::Refresh);
        }
        Effect::OptionsMenu(x, y) => options_menu(hwnd, x, y),
        Effect::ContextMenu(x, y) => process_menu(hwnd, x, y),
        Effect::Paste => {
            let text = clipboard_text(hwnd);
            with(|a| text.chars().take_while(|&c| c != '\r' && c != '\n').for_each(|c| a.character(c)));
        }
        Effect::Refresh => {
            with(|a| {
                a.reload_page_data();
                a.refresh();
            });
        }
    }
    repaint(hwnd);
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        if rc.right > 0 && rc.bottom > 0 {
            // The back buffer lives only for this paint, so it costs no idle memory.
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, rc.right, rc.bottom);
            let old = SelectObject(dc, bitmap);
            with(|a| {
                a.width = rc.right;
                a.height = rc.bottom;
                a.paint(dc);
            });
            BitBlt(screen, 0, 0, rc.right, rc.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
        EndPaint(hwnd, &ps);
    }
}

fn point(l: LPARAM) -> (i32, i32) {
    ((l & 0xFFFF) as i16 as i32, (l >> 16 & 0xFFFF) as i16 as i32)
}

fn held(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_DROPFILES => dropped(hwnd, wparam as HDROP),
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(hwnd, &mut p);
            let beam = with(|a| a.over_search(p.x, p.y)) == Some(true);
            SetCursor(LoadCursorW(null_mut(), if beam { IDC_IBEAM } else { IDC_ARROW }));
            return 1;
        }
        WM_TIMER => {
            if IsIconic(hwnd) != 0 {
                with(App::refresh_for_icon);
            } else {
                with(App::refresh);
                repaint(hwnd);
            }
            update_icon(hwnd);
        }
        WM_SIZE => {
            // Minimised: no process polling and no painting.
            set_timer(hwnd);
            if wparam != SIZE_MINIMIZED as usize {
                repaint(hwnd);
            }
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd) as i32;
            info.ptMinTrackSize = POINT { x: 600 * dpi / 96, y: 420 * dpi / 96 };
        }
        WM_MOUSEMOVE => {
            let (x, y) = point(lparam);
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            if with(|a| a.mouse_move(x, y)) == Some(true) {
                repaint(hwnd);
            }
        }
        WM_MOUSELEAVE_ => {
            with(App::mouse_leave);
            repaint(hwnd);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            SetFocus(hwnd);
            if msg == WM_LBUTTONDOWN {
                SetCapture(hwnd);
            }
            let (x, y) = point(lparam);
            if let Some(effect) = with(|a| a.mouse_down(x, y, msg == WM_RBUTTONDOWN)) {
                run(hwnd, effect);
            }
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let (x, y) = point(lparam);
            if let Some(effect) = with(|a| a.mouse_up(x, y)) {
                run(hwnd, effect);
            }
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = point(lparam);
            with(|a| {
                a.mouse_down(x, y, false);
                a.double_click(x, y);
            });
            repaint(hwnd);
        }
        WM_RBUTTONUP => {
            let (x, y) = point(lparam);
            if let Some(effect) = with(|a| a.right_up(x, y)) {
                run(hwnd, effect);
            }
        }
        WM_MOUSEWHEEL => {
            let delta = (wparam >> 16) as i16 as i32;
            with(|a| a.wheel(delta));
            repaint(hwnd);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as u16;
            if msg == WM_SYSKEYDOWN && vk != VK_F10 {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            if let Some(effect) = with(|a| a.key(vk, held(VK_CONTROL), held(VK_SHIFT))) {
                run(hwnd, effect);
            }
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                with(|a| a.character(ch));
                repaint(hwnd);
            }
        }
        WM_SERVICE_DONE => {
            if wparam == 0 {
                refused(hwnd);
            }
            run(hwnd, Effect::Refresh);
        }
        WM_SETTINGCHANGE => {
            with(App::apply_theme);
            style_window(hwnd);
            repaint(hwnd);
        }
        WM_DPICHANGED => {
            with(|a| {
                a.fonts = super::canvas::Fonts::new((wparam & 0xFFFF) as u32, a.windows11);
                a.clear_icons();
                a.icon_shown = None;
            });
            update_icon(hwnd);
            let r = &*(lparam as *const RECT);
            SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_DESTROY => {
            with(App::shutdown);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    0
}

fn is_windows11() -> bool {
    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    unsafe { RtlGetVersion(&mut info) };
    info.dwBuildNumber >= 22000
}

/// `--page=2` and `--theme=dark` open a given view without saving settings.
fn arguments() -> (Option<Page>, Option<bool>) {
    let (mut page, mut dark) = (None, None);
    for arg in std::env::args().skip(1) {
        if let Some(n) = arg.strip_prefix("--page=").and_then(|v| v.parse::<usize>().ok()) {
            page = Page::ALL.get(n.wrapping_sub(1)).copied();
        } else if let Some(theme) = arg.strip_prefix("--theme=") {
            dark = Some(theme == "dark");
        }
    }
    (page, dark)
}

pub fn main() {
    // Standing in for Task Manager, Windows passes its path as the first argument.
    let as_task_manager = std::env::args().nth(1).is_some_and(|a| a.to_ascii_lowercase().ends_with("taskmgr.exe"));
    if as_task_manager && focus_existing() {
        return;
    }
    actions::enable_debug_privilege();
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("MoteWindow");
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DBLCLKS;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(instance, 1 as *const u16);
        wc.lpszClassName = class.as_ptr();
        RegisterClassExW(&wc);
        let title = if actions::is_elevated() { "Mote (Administrator)" } else { "Mote" };
        let hwnd = CreateWindowExW(
            0, class.as_ptr(), wide(title).as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 800, 600,
            null_mut(), null_mut(), instance, null(),
        );
        if hwnd.is_null() {
            return;
        }
        let dpi = GetDpiForWindow(hwnd);
        let (page, dark) = arguments();
        let app = App::new(dpi, is_windows11(), page, dark);
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        let scale = |v: i32| v * dpi as i32 / 96;
        SetWindowPos(hwnd, null_mut(), 0, 0, scale(980), scale(660), SWP_NOMOVE | SWP_NOZORDER);
        style_window(hwnd);
        apply_on_top(hwnd);
        DragAcceptFiles(hwnd, 1);
        update_icon(hwnd);
        ShowWindow(hwnd, SW_SHOWDEFAULT);
        set_timer(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
