//! A service that does nothing, so the admin tests have something safe to
//! start, stop and restart.
use std::sync::atomic::{AtomicIsize, Ordering};
use windows_sys::Win32::System::Services::*;

static STATUS: AtomicIsize = AtomicIsize::new(0);

fn report(state: u32) {
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: SERVICE_ACCEPT_STOP,
        dwWin32ExitCode: 0,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 0,
    };
    unsafe { SetServiceStatus(STATUS.load(Ordering::SeqCst) as _, &status) };
}

unsafe extern "system" fn handler(control: u32) {
    if control == SERVICE_CONTROL_STOP {
        report(SERVICE_STOPPED);
    }
}

unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let name = mote::sys::wide("MoteTestService");
    STATUS.store(RegisterServiceCtrlHandlerW(name.as_ptr(), Some(handler)) as isize, Ordering::SeqCst);
    report(SERVICE_RUNNING);
}

fn main() {
    let mut name = mote::sys::wide("MoteTestService");
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(service_main) },
        SERVICE_TABLE_ENTRYW { lpServiceName: std::ptr::null_mut(), lpServiceProc: None },
    ];
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
}
