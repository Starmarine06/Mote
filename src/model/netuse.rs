//! Network bytes per process, from the kernel's network events. Windows only
//! allows this for administrators, and it runs only while the column is shown.

use crate::sys::wide;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows_sys::Win32::System::Diagnostics::Etw::*;

const SESSION: &str = "MoteNetwork";
/// Microsoft-Windows-Kernel-Network
const PROVIDER: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
const IPV4_AND_IPV6: u64 = 0x10 | 0x20;

type Totals = Mutex<HashMap<u32, u64>>;

/// Send and receive over TCP and UDP, IPv4 and IPv6.
fn is_transfer(id: u16) -> bool {
    matches!(id, 10 | 11 | 26 | 27 | 42 | 43 | 58 | 59)
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    let record = &*record;
    if !is_transfer(record.EventHeader.EventDescriptor.Id) || record.UserDataLength < 8 {
        return;
    }
    // The payload starts with the owning process and the byte count.
    let data = record.UserData as *const u32;
    let (pid, size) = (data.read_unaligned(), data.add(1).read_unaligned());
    let totals = &*(record.UserContext as *const Totals);
    if let Ok(mut map) = totals.lock() {
        *map.entry(pid).or_default() += size as u64;
    }
}

#[repr(C)]
struct Properties {
    base: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

fn properties() -> Properties {
    let mut p: Properties = unsafe { std::mem::zeroed() };
    p.base.Wnode.BufferSize = std::mem::size_of::<Properties>() as u32;
    p.base.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.base.Wnode.ClientContext = 1;
    p.base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.base.FlushTimer = 1;
    p.base.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
    p
}

fn stop_session(name: &str) {
    let mut p = properties();
    unsafe {
        ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, wide(name).as_ptr(), &mut p.base, EVENT_TRACE_CONTROL_STOP)
    };
}

pub struct NetMonitor {
    session: &'static str,
    consumer: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
    totals: Arc<Totals>,
}

impl NetMonitor {
    /// `None` without administrator rights.
    pub fn start() -> Option<NetMonitor> {
        NetMonitor::start_named(SESSION)
    }

    pub fn start_named(session: &'static str) -> Option<NetMonitor> {
        let name = wide(session);
        let mut handle = CONTROLTRACE_HANDLE { Value: 0 };
        let mut p = properties();
        let mut status = unsafe { StartTraceW(&mut handle, name.as_ptr(), &mut p.base) };
        if status == ERROR_ALREADY_EXISTS {
            // Left behind by a copy that was killed.
            stop_session(session);
            p = properties();
            status = unsafe { StartTraceW(&mut handle, name.as_ptr(), &mut p.base) };
        }
        if status != 0 {
            return None;
        }
        let enabled = unsafe {
            EnableTraceEx2(handle, &PROVIDER, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 4, IPV4_AND_IPV6, 0, 0, std::ptr::null())
        };
        let totals: Arc<Totals> = Arc::default();
        let mut name = wide(session);
        let mut log: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
        log.LoggerName = name.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        log.Context = Arc::as_ptr(&totals) as *mut _;
        let consumer = unsafe { OpenTraceW(&mut log) };
        if enabled != 0 || consumer.Value == u64::MAX {
            stop_session(session);
            return None;
        }
        // ProcessTrace blocks until the session stops.
        let value = consumer.Value;
        let thread = std::thread::spawn(move || {
            let handle = PROCESSTRACE_HANDLE { Value: value };
            unsafe { ProcessTrace(&handle, 1, std::ptr::null(), std::ptr::null()) };
        });
        Some(NetMonitor { session, consumer, thread: Some(thread), totals })
    }

    /// Bytes per process since the previous call.
    pub fn take(&self) -> HashMap<u32, u64> {
        self.totals.lock().map(|mut m| std::mem::take(&mut *m)).unwrap_or_default()
    }
}

impl Drop for NetMonitor {
    fn drop(&mut self) {
        stop_session(self.session);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        unsafe { CloseTrace(self.consumer) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_data_transfer_events() {
        for id in [10, 11, 26, 27, 42, 43, 58, 59] {
            assert!(is_transfer(id));
        }
        for id in [12, 13, 15, 16, 17] {
            assert!(!is_transfer(id), "connect and disconnect carry no data");
        }
        assert_eq!(std::mem::offset_of!(Properties, name), std::mem::size_of::<EVENT_TRACE_PROPERTIES>());
    }
}
