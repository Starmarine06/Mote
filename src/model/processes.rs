//! One NtQuerySystemInformation call per refresh. Anything that needs a process
//! handle (path, owner, description) is looked up once and cached.

use crate::sys::{from_wide, from_wide_ptr, wide, Handle};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[link(name = "ntdll")]
extern "system" {
    pub fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum: u16,
    buffer: *const u16,
}

#[repr(C)]
struct SystemProcess {
    next: u32,
    threads: u32,
    private_working_set: i64,
    hard_faults: u32,
    threads_high: u32,
    cycles: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    name: UnicodeString,
    base_priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    peak_virtual: usize,
    virtual_size: usize,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
    private_pages: usize,
    read_ops: i64,
    write_ops: i64,
    other_ops: i64,
    read_bytes: i64,
    write_bytes: i64,
    other_bytes: i64,
}

#[repr(C)]
struct SystemThread {
    times: [i64; 3],
    wait_time: u32,
    start: usize,
    client: [usize; 2],
    priority: i32,
    base_priority: i32,
    switches: u32,
    state: u32,
    wait_reason: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Category {
    App,
    Background,
    Windows,
}

/// Facts about a process that never change, fetched once.
#[derive(Default)]
struct Identity {
    name: Rc<str>,
    path: Rc<str>,
    title: Rc<str>,
    user: Rc<str>,
}

#[derive(Clone)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub created: i64,
    /// Image name, such as `chrome.exe`.
    pub name: Rc<str>,
    pub path: Rc<str>,
    /// File description, such as `Google Chrome`; the image name when there is none.
    pub title: Rc<str>,
    pub user: Rc<str>,
    pub cpu: f32,
    /// Filled in from the GPU counters when that column is showing.
    pub gpu: f32,
    /// Network bytes per second; filled in while that column is showing.
    pub network: u64,
    pub memory: u64,
    pub io: u64,
    pub threads: u32,
    pub handles: u32,
    pub session: u32,
    pub suspended: bool,
    pub has_window: bool,
}

impl Process {
    pub fn category(&self) -> Category {
        if self.has_window {
            Category::App
        } else if self.pid <= 4 || self.session == 0 {
            Category::Windows
        } else {
            Category::Background
        }
    }

    pub fn key(&self) -> u64 {
        (self.created as u64).wrapping_mul(31) ^ self.pid as u64
    }
}

#[derive(Default)]
pub struct Sampler {
    buffer: Vec<u64>,
    identities: HashMap<(u32, i64), Identity>,
    previous: HashMap<(u32, i64), (i64, i64)>,
    descriptions: HashMap<Rc<str>, Rc<str>>,
    users: HashMap<Vec<u8>, Rc<str>>,
    last_total: u64,
    last_tick: u64,
}

impl Sampler {
    pub fn refresh(&mut self, out: &mut Vec<Process>) {
        out.clear();
        if self.buffer.is_empty() {
            self.buffer.resize(64 * 1024, 0);
        }
        loop {
            let mut needed = 0;
            let len = (self.buffer.len() * 8) as u32;
            let status = unsafe { NtQuerySystemInformation(5, self.buffer.as_mut_ptr().cast(), len, &mut needed) };
            if status == 0xC000_0004u32 as i32 && self.buffer.len() < 8 << 20 {
                self.buffer.resize((needed as usize + 32 * 1024) / 8, 0);
                continue;
            }
            if status < 0 {
                return;
            }
            break;
        }

        let total = system_time();
        let elapsed_total = total.saturating_sub(self.last_total).max(1);
        self.last_total = total;
        let tick = unsafe { GetTickCount64() };
        let elapsed_ms = tick.saturating_sub(self.last_tick).max(1);
        self.last_tick = tick;

        let windows = windowed_processes();
        let mut current = HashMap::with_capacity(self.previous.len() + 16);
        let base = self.buffer.as_ptr() as *const u8;
        let mut offset = 0usize;
        loop {
            // The kernel lays these records out back to back inside our buffer.
            let record = unsafe { &*(base.add(offset) as *const SystemProcess) };
            let pid = record.pid as u32;
            let id = (pid, record.create_time);
            let cpu_time = record.user_time + record.kernel_time;
            let io_bytes = record.read_bytes + record.write_bytes;
            let (cpu, io) = match self.previous.get(&id) {
                Some(&(old_cpu, old_io)) => (
                    ((cpu_time - old_cpu).max(0) as f64 * 100.0 / elapsed_total as f64).min(100.0) as f32,
                    (io_bytes - old_io).max(0) as u64 * 1000 / elapsed_ms,
                ),
                None => (0.0, 0),
            };
            current.insert(id, (cpu_time, io_bytes));

            if !self.identities.contains_key(&id) {
                let name: Rc<str> = if record.name.buffer.is_null() {
                    "System Idle Process".into()
                } else {
                    let units = unsafe {
                        std::slice::from_raw_parts(record.name.buffer, record.name.length as usize / 2)
                    };
                    String::from_utf16_lossy(units).into()
                };
                let identity = self.identify(pid, name);
                self.identities.insert(id, identity);
            }
            let identity = &self.identities[&id];

            let threads = unsafe {
                std::slice::from_raw_parts(
                    base.add(offset + std::mem::size_of::<SystemProcess>()) as *const SystemThread,
                    record.threads as usize,
                )
            };
            let suspended = !threads.is_empty() && threads.iter().all(|t| t.state == 5 && t.wait_reason == 5);

            // The idle process is bookkeeping, not something to list.
            if pid != 0 {
                out.push(Process {
                    pid,
                    parent: record.parent as u32,
                    created: record.create_time,
                    name: identity.name.clone(),
                    path: identity.path.clone(),
                    title: identity.title.clone(),
                    user: identity.user.clone(),
                    cpu,
                    gpu: 0.0,
                    network: 0,
                    memory: record.private_working_set.max(0) as u64,
                    io,
                    threads: record.threads,
                    handles: record.handles,
                    session: record.session,
                    suspended,
                    has_window: windows.contains(&pid),
                });
            }
            if record.next == 0 {
                break;
            }
            offset += record.next as usize;
        }
        self.identities.retain(|id, _| current.contains_key(id));
        self.previous = current;
    }

    fn identify(&mut self, pid: u32, name: Rc<str>) -> Identity {
        let mut identity = Identity { title: name.clone(), name, ..Default::default() };
        if pid <= 4 {
            identity.user = "SYSTEM".into();
            return identity;
        }
        let Some(process) = Handle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }) else {
            return identity;
        };
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        if unsafe { QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut len) } != 0 {
            identity.path = from_wide(&path[..len as usize]).into();
            let title = self
                .descriptions
                .entry(identity.path.clone())
                .or_insert_with_key(|p| description(p).unwrap_or_default().into());
            if !title.is_empty() {
                identity.title = title.clone();
            }
        }
        identity.user = self.owner(&process).unwrap_or_default();
        identity
    }

    fn owner(&mut self, process: &Handle) -> Option<Rc<str>> {
        let mut token = null_mut();
        if unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) } == 0 {
            return None;
        }
        let token = Handle::new(token)?;
        let mut data = [0u64; 32];
        let mut len = 0;
        if unsafe { GetTokenInformation(token.0, TokenUser, data.as_mut_ptr().cast(), 256, &mut len) } == 0 {
            return None;
        }
        let sid = unsafe { (*(data.as_ptr() as *const TOKEN_USER)).User.Sid };
        let bytes = unsafe { std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize) }.to_vec();
        if let Some(user) = self.users.get(&bytes) {
            return Some(user.clone());
        }
        let (mut name, mut domain) = ([0u16; 128], [0u16; 128]);
        let (mut name_len, mut domain_len, mut kind) = (128u32, 128u32, 0);
        let ok = unsafe {
            LookupAccountSidW(null(), sid, name.as_mut_ptr(), &mut name_len, domain.as_mut_ptr(), &mut domain_len, &mut kind)
        };
        if ok == 0 {
            return None;
        }
        let user: Rc<str> = from_wide(&name).into();
        self.users.insert(bytes, user.clone());
        Some(user)
    }
}

/// Kernel plus user time over all processors, which includes idle time.
fn system_time() -> u64 {
    let zero = windows_sys::Win32::Foundation::FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (zero, zero, zero);
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    let value = |t: windows_sys::Win32::Foundation::FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    value(kernel) + value(user)
}

/// The `FileDescription` string from a program's version resource.
pub fn description(path: &str) -> Option<String> {
    let path = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeExW(FILE_VER_GET_NEUTRAL, path.as_ptr(), &mut 0);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoExW(FILE_VER_GET_NEUTRAL, path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut value: *mut c_void = null_mut();
        let mut len = 0;
        let block = data.as_ptr().cast();
        if VerQueryValueW(block, wide(r"\VarFileInfo\Translation").as_ptr(), &mut value, &mut len) == 0 || len < 4 {
            return None;
        }
        let pair = value as *const u16;
        let query = format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", *pair, *pair.add(1));
        if VerQueryValueW(block, wide(&query).as_ptr(), &mut value, &mut len) == 0 || len == 0 {
            return None;
        }
        let text = from_wide_ptr(value as *const u16).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

unsafe extern "system" fn collect_window(hwnd: HWND, data: LPARAM) -> BOOL {
    let set = &mut *(data as *mut HashSet<u32>);
    if IsWindowVisible(hwnd) == 0
        || hwnd == GetShellWindow()
        || !GetWindow(hwnd, GW_OWNER).is_null()
        || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
        || GetWindowTextLengthW(hwnd) == 0
    {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&mut cloaked as *mut u32).cast(), 4);
    if cloaked == 0 {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        set.insert(pid);
    }
    1
}

fn windowed_processes() -> HashSet<u32> {
    let mut set = HashSet::new();
    unsafe { EnumWindows(Some(collect_window), &mut set as *mut _ as LPARAM) };
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_includes_this_process_with_details() {
        let mut sampler = Sampler::default();
        let mut list = Vec::new();
        sampler.refresh(&mut list);
        let me = list.iter().find(|p| p.pid == std::process::id()).expect("own process missing");
        assert!(me.name.to_lowercase().starts_with("mote"), "{}", me.name);
        assert!(me.path.to_lowercase().ends_with(".exe"));
        assert!(!me.user.is_empty());
        assert!(me.memory > 0 && me.threads > 0 && me.handles > 0);
        assert!(!me.suspended);
        assert!(list.len() > 20);
    }

    #[test]
    fn cpu_use_shows_up_on_the_second_sample() {
        let mut sampler = Sampler::default();
        let mut list = Vec::new();
        sampler.refresh(&mut list);
        let start = std::time::Instant::now();
        while start.elapsed().as_millis() < 400 {
            std::hint::spin_loop();
        }
        sampler.refresh(&mut list);
        let me = list.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(me.cpu > 0.0 && me.cpu <= 100.0, "{}", me.cpu);
    }

    #[test]
    fn reads_a_file_description() {
        let path = std::env::var("SystemRoot").unwrap() + r"\System32\notepad.exe";
        assert!(description(&path).is_some());
    }
}
