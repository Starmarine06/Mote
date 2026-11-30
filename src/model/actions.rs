//! Things you can do to a process. Every action checks the creation time first,
//! so a reused PID is never touched.

use super::processes::Process;
use crate::sys::{wide, Handle};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, HWND};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[link(name = "ntdll")]
extern "system" {
    fn NtSuspendProcess(process: HANDLE) -> i32;
    fn NtResumeProcess(process: HANDLE) -> i32;
}

/// The identity of a process, safe to keep across refreshes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub pid: u32,
    pub created: i64,
}

impl From<&Process> for Target {
    fn from(p: &Process) -> Target {
        Target { pid: p.pid, created: p.created }
    }
}

pub const PRIORITIES: [(&str, u32); 6] = [
    ("Realtime", REALTIME_PRIORITY_CLASS),
    ("High", HIGH_PRIORITY_CLASS),
    ("Above normal", ABOVE_NORMAL_PRIORITY_CLASS),
    ("Normal", NORMAL_PRIORITY_CLASS),
    ("Below normal", BELOW_NORMAL_PRIORITY_CLASS),
    ("Low", IDLE_PRIORITY_CLASS),
];

fn open(target: Target, access: u32) -> Option<Handle> {
    if target.pid <= 4 {
        return None;
    }
    let h = Handle::new(unsafe { OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, 0, target.pid) })?;
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
    if unsafe { GetProcessTimes(h.0, &mut created, &mut exit, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let value = (created.dwHighDateTime as i64) << 32 | created.dwLowDateTime as i64;
    (value == target.created).then_some(h)
}

pub fn end(target: Target) -> bool {
    open(target, PROCESS_TERMINATE).is_some_and(|h| unsafe { TerminateProcess(h.0, 1) } != 0)
}

/// Windows marks these as taking the system down with them.
pub fn is_critical(target: Target) -> bool {
    let mut critical = 0;
    if let Some(h) = open(target, 0) {
        unsafe { IsProcessCritical(h.0, &mut critical) };
    }
    critical != 0
}

pub fn suspend(target: Target) -> bool {
    open(target, PROCESS_SUSPEND_RESUME).is_some_and(|h| unsafe { NtSuspendProcess(h.0) } >= 0)
}

pub fn resume(target: Target) -> bool {
    open(target, PROCESS_SUSPEND_RESUME).is_some_and(|h| unsafe { NtResumeProcess(h.0) } >= 0)
}

pub fn set_priority(target: Target, class: u32) -> bool {
    open(target, PROCESS_SET_INFORMATION).is_some_and(|h| unsafe { SetPriorityClass(h.0, class) } != 0)
}

pub fn priority(target: Target) -> u32 {
    open(target, 0).map_or(0, |h| unsafe { GetPriorityClass(h.0) })
}

/// Efficiency mode: throttled execution speed and the lowest priority.
pub fn set_efficiency(target: Target, on: bool) -> bool {
    let Some(h) = open(target, PROCESS_SET_INFORMATION) else { return false };
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    unsafe {
        let size = std::mem::size_of_val(&state) as u32;
        let info = &state as *const _ as *const c_void;
        SetProcessInformation(h.0, ProcessPowerThrottling, info, size) != 0
            && SetPriorityClass(h.0, if on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) != 0
    }
}

/// CPU affinity as (process mask, system mask).
pub fn affinity(target: Target) -> Option<(usize, usize)> {
    let h = open(target, 0)?;
    let (mut process, mut system) = (0, 0);
    (unsafe { GetProcessAffinityMask(h.0, &mut process, &mut system) } != 0).then_some((process, system))
}

pub fn set_affinity(target: Target, mask: usize) -> bool {
    open(target, PROCESS_SET_INFORMATION).is_some_and(|h| unsafe { SetProcessAffinityMask(h.0, mask) } != 0)
}

/// The target and all its descendants, parents first.
pub fn tree(list: &[Process], root: Target) -> Vec<Target> {
    let mut found: Vec<Target> = list.iter().filter(|p| Target::from(*p) == root).map(Target::from).collect();
    let mut next = 0;
    while next < found.len() {
        let parent = found[next];
        for p in list {
            // A child is never older than its parent; this skips reused parent PIDs.
            let child = Target::from(p);
            if p.parent == parent.pid && p.pid > 4 && p.created >= parent.created && !found.contains(&child) {
                found.push(child);
            }
        }
        next += 1;
    }
    found
}

fn shell(owner: HWND, verb: &str, file: &str, parameters: &str) -> bool {
    let parameters = wide(parameters);
    let result = unsafe {
        ShellExecuteW(owner, wide(verb).as_ptr(), wide(file).as_ptr(), parameters.as_ptr(), null(), SW_SHOWNORMAL)
    };
    result as isize > 32
}

pub fn open_location(owner: HWND, path: &str) -> bool {
    !path.is_empty() && shell(owner, "open", "explorer.exe", &format!("/select,\"{path}\""))
}

pub fn properties(owner: HWND, path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let (verb, file) = (wide("properties"), wide(path));
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_INVOKEIDLIST;
    info.hwnd = owner;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut info) != 0 }
}

pub fn search_online(owner: HWND, name: &str) -> bool {
    let query: String = name
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    shell(owner, "open", &format!("https://www.bing.com/search?q={query}"), "")
}

/// Starts this program again with administrator rights.
pub fn restart_elevated(owner: HWND) -> bool {
    std::env::current_exe().is_ok_and(|exe| shell(owner, "runas", &exe.to_string_lossy(), ""))
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let Some(token) = Handle::new(token) else { return false };
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0;
        GetTokenInformation(token.0, TokenElevation, (&mut elevation as *mut TOKEN_ELEVATION).cast(), 4, &mut len) != 0
            && elevation.TokenIsElevated != 0
    }
}

/// Lets an elevated Mote open processes owned by other accounts.
pub fn enable_debug_privilege() {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return;
        }
        let Some(token) = Handle::new(token) else { return };
        let mut privileges: TOKEN_PRIVILEGES = std::mem::zeroed();
        privileges.PrivilegeCount = 1;
        privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(null(), wide("SeDebugPrivilege").as_ptr(), &mut privileges.Privileges[0].Luid) != 0 {
            AdjustTokenPrivileges(token.0, 0, &privileges, 0, null_mut(), null_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::processes::Sampler;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    const NO_WINDOW: u32 = 0x0800_0000;

    fn snapshot() -> Vec<Process> {
        let mut list = Vec::new();
        Sampler::default().refresh(&mut list);
        list
    }

    /// A cmd that waits on a ping: a parent with one child, both throwaway.
    struct Tree {
        child: Child,
        root: Target,
    }

    impl Tree {
        fn start() -> Tree {
            let child = Command::new("cmd.exe")
                .args(["/c", "ping -n 60 127.0.0.1"])
                .stdout(Stdio::null())
                .creation_flags(NO_WINDOW)
                .spawn()
                .unwrap();
            std::thread::sleep(Duration::from_millis(900));
            let root = snapshot().iter().find(|p| p.pid == child.id()).map(Target::from).expect("test process");
            Tree { child, root }
        }

        fn suspended(&self) -> bool {
            snapshot().iter().any(|p| Target::from(p) == self.root && p.suspended)
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            for t in tree(&snapshot(), self.root) {
                end(t);
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    #[test]
    fn suspend_resume_priority_efficiency_and_affinity() {
        let it = Tree::start();
        let t = it.root;
        assert!(suspend(t) && it.suspended());
        assert!(resume(t) && !it.suspended());
        assert!(set_priority(t, BELOW_NORMAL_PRIORITY_CLASS) && priority(t) == BELOW_NORMAL_PRIORITY_CLASS);
        assert!(set_efficiency(t, true) && priority(t) == IDLE_PRIORITY_CLASS);
        assert!(set_efficiency(t, false) && priority(t) == NORMAL_PRIORITY_CLASS);
        let (_, system) = affinity(t).unwrap();
        assert!(set_affinity(t, 1) && affinity(t).unwrap().0 == 1);
        assert!(set_affinity(t, system) && affinity(t).unwrap().0 == system);
    }

    #[test]
    fn ending_a_tree_takes_the_child_too_and_ignores_stale_ids() {
        let mut it = Tree::start();
        let all = tree(&snapshot(), it.root);
        assert!(all.len() >= 2, "{all:?}");
        // Same PID with another creation time must not be touched.
        assert!(!end(Target { pid: it.root.pid, created: it.root.created + 1 }));
        assert!(it.child.try_wait().unwrap().is_none());
        for &t in &all {
            end(t);
        }
        std::thread::sleep(Duration::from_millis(500));
        let left = snapshot();
        assert!(all.iter().all(|&t| !left.iter().any(|p| Target::from(p) == t)));
        assert!(it.child.try_wait().unwrap().is_some());
    }
}
