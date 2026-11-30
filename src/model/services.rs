use crate::sys::{from_wide_ptr, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Services::*;

#[derive(Clone)]
pub struct Service {
    pub name: String,
    pub title: String,
    pub pid: u32,
    pub state: u32,
}

impl Service {
    pub fn state_name(&self) -> &'static str {
        match self.state {
            SERVICE_RUNNING => "Running",
            SERVICE_STOPPED => "Stopped",
            SERVICE_START_PENDING => "Starting",
            SERVICE_STOP_PENDING => "Stopping",
            SERVICE_PAUSED => "Paused",
            _ => "Changing",
        }
    }
}

struct ScHandle(SC_HANDLE);

impl Drop for ScHandle {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn manager(access: u32) -> Option<ScHandle> {
    let h = unsafe { OpenSCManagerW(null(), null(), access) };
    (!h.is_null()).then_some(ScHandle(h))
}

pub fn list() -> Vec<Service> {
    let Some(scm) = manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) else { return Vec::new() };
    let mut buffer = vec![0u64; 32 * 1024]; // 256 KB, the API maximum
    let (mut needed, mut count, mut resume) = (0u32, 0u32, 0u32);
    let mut result = Vec::new();
    loop {
        let ok = unsafe {
            EnumServicesStatusExW(
                scm.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut needed,
                &mut count,
                &mut resume,
                null(),
            )
        };
        let rows = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, count as usize)
        };
        for row in rows {
            result.push(Service {
                name: unsafe { from_wide_ptr(row.lpServiceName) },
                title: unsafe { from_wide_ptr(row.lpDisplayName) },
                pid: row.ServiceStatusProcess.dwProcessId,
                state: row.ServiceStatusProcess.dwCurrentState,
            });
        }
        // More to come only when the call failed for lack of room.
        if ok != 0 || resume == 0 || count == 0 {
            break;
        }
    }
    result
}

#[derive(Clone, Copy, PartialEq)]
pub enum Control {
    Start,
    Stop,
    Restart,
}

/// Blocking; run it off the UI thread. Needs administrator rights for most services.
pub fn control(name: &str, what: Control) -> bool {
    let Some(scm) = manager(SC_MANAGER_CONNECT) else { return false };
    let access = match what {
        Control::Start => SERVICE_START,
        Control::Stop => SERVICE_STOP,
        Control::Restart => SERVICE_START | SERVICE_STOP,
    } | SERVICE_QUERY_STATUS;
    let h = unsafe { OpenServiceW(scm.0, wide(name).as_ptr(), access) };
    if h.is_null() {
        return false;
    }
    let service = ScHandle(h);
    let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
    let running = unsafe { QueryServiceStatus(service.0, &mut status) } != 0 && status.dwCurrentState != SERVICE_STOPPED;
    // Restarting something that is already stopped is just a start.
    if what == Control::Stop || (what == Control::Restart && running) {
        if unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) } == 0 {
            return false;
        }
        for _ in 0..100 {
            if unsafe { QueryServiceStatus(service.0, &mut status) } == 0 || status.dwCurrentState == SERVICE_STOPPED {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    what == Control::Stop || unsafe { StartServiceW(service.0, 0, null_mut()) } != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_services_including_event_log() {
        let all = list();
        assert!(all.len() > 50, "{}", all.len());
        let log = all.iter().find(|s| s.name.eq_ignore_ascii_case("EventLog")).expect("EventLog service");
        assert_eq!(log.state_name(), "Running");
        assert!(log.pid > 0 && !log.title.is_empty());
    }
}
