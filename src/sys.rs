//! Small wrappers over the Win32 calls used in several places.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Registry::*;

/// True when running from a Microsoft Store (MSIX) package.
pub fn is_packaged() -> bool {
    const NO_PACKAGE: u32 = 15700;
    let mut len = 0;
    let rc = unsafe { windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut len, null_mut()) };
    rc != NO_PACKAGE
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Text up to the first NUL.
pub fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// # Safety
/// `p` must be null or point to a NUL-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

/// A kernel handle that closes itself.
pub struct Handle(pub HANDLE);

impl Handle {
    pub fn new(h: HANDLE) -> Option<Handle> {
        if h.is_null() || h as isize == -1 {
            None
        } else {
            Some(Handle(h))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub struct Key(HKEY);

impl Key {
    pub fn open(root: HKEY, path: &str, write: bool) -> Option<Key> {
        let access = if write { KEY_READ | KEY_WRITE } else { KEY_READ };
        let mut key = null_mut();
        let rc = unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, access, &mut key) };
        (rc == 0).then_some(Key(key))
    }

    pub fn create(root: HKEY, path: &str) -> Option<Key> {
        let mut key = null_mut();
        let rc = unsafe {
            RegCreateKeyExW(root, wide(path).as_ptr(), 0, null(), 0, KEY_READ | KEY_WRITE, null(), &mut key, null_mut())
        };
        (rc == 0).then_some(Key(key))
    }

    pub fn bytes(&self, name: &str) -> Option<(u32, Vec<u8>)> {
        let name = wide(name);
        let (mut kind, mut len) = (0u32, 0u32);
        unsafe {
            if RegQueryValueExW(self.0, name.as_ptr(), null(), &mut kind, null_mut(), &mut len) != 0 {
                return None;
            }
            let mut data = vec![0u8; len as usize];
            if RegQueryValueExW(self.0, name.as_ptr(), null(), &mut kind, data.as_mut_ptr(), &mut len) != 0 {
                return None;
            }
            data.truncate(len as usize);
            Some((kind, data))
        }
    }

    pub fn string(&self, name: &str) -> Option<String> {
        let (_, data) = self.bytes(name)?;
        let units: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(from_wide(&units))
    }

    pub fn dword(&self, name: &str) -> Option<u32> {
        let (_, data) = self.bytes(name)?;
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
    }

    pub fn set(&self, name: &str, kind: u32, data: &[u8]) -> bool {
        unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) == 0 }
    }

    pub fn set_dword(&self, name: &str, value: u32) -> bool {
        self.set(name, REG_DWORD, &value.to_le_bytes())
    }

    pub fn subkey_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(self.0, index, name.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut())
            };
            if rc != 0 {
                break;
            }
            names.push(from_wide(&name));
        }
        names
    }

    /// Names of the string values under this key.
    pub fn value_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            let mut name = [0u16; 512];
            let mut len = name.len() as u32;
            let rc = unsafe {
                RegEnumValueW(self.0, index, name.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut())
            };
            if rc != 0 {
                break;
            }
            names.push(from_wide(&name));
        }
        names
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}
