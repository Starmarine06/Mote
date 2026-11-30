use crate::sys::from_wide_ptr;
use std::ptr::null_mut;
use windows_sys::Win32::System::RemoteDesktop::*;

#[derive(Clone)]
pub struct Session {
    pub id: u32,
    pub user: String,
    pub active: bool,
}

/// Sessions that have somebody signed in.
pub fn list() -> Vec<Session> {
    let mut result = Vec::new();
    let mut info: *mut WTS_SESSION_INFOW = null_mut();
    let mut count = 0;
    unsafe {
        if WTSEnumerateSessionsW(WTS_CURRENT_SERVER_HANDLE, 0, 1, &mut info, &mut count) == 0 {
            return result;
        }
        for session in std::slice::from_raw_parts(info, count as usize) {
            let mut name = null_mut();
            let mut len = 0;
            if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, session.SessionId, WTSUserName, &mut name, &mut len)
                == 0
            {
                continue;
            }
            let user = from_wide_ptr(name);
            WTSFreeMemory(name.cast());
            if !user.is_empty() {
                result.push(Session { id: session.SessionId, user, active: session.State == WTSActive });
            }
        }
        WTSFreeMemory(info.cast());
    }
    result
}

pub fn disconnect(id: u32) -> bool {
    unsafe { WTSDisconnectSession(WTS_CURRENT_SERVER_HANDLE, id, 0) != 0 }
}

pub fn sign_off(id: u32) -> bool {
    unsafe { WTSLogoffSession(WTS_CURRENT_SERVER_HANDLE, id, 0) != 0 }
}
