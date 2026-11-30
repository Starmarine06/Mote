//! Opening Mote wherever Windows would open Task Manager (Ctrl+Shift+Esc), the
//! same registry switch Process Explorer uses. Mote is first copied somewhere
//! only administrators can write, so the switch cannot be pointed at a file
//! that moves or that another program swaps out.

use crate::sys::{wide, Key};
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Registry::*;

const IFEO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

#[derive(PartialEq, Debug)]
pub enum Status {
    Off,
    Mote,
    /// Some other program already stands in for Task Manager.
    Other(String),
}

pub struct Replacement {
    root: HKEY,
    key: String,
    folder: PathBuf,
}

impl Replacement {
    pub fn system() -> Replacement {
        let programs = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        Replacement { root: HKEY_LOCAL_MACHINE, key: IFEO.into(), folder: PathBuf::from(programs).join("Mote") }
    }

    fn target(&self) -> PathBuf {
        self.folder.join("mote.exe")
    }

    fn command(&self) -> String {
        format!("\"{}\"", self.target().display())
    }

    pub fn status(&self) -> Status {
        match Key::open(self.root, &self.key, false).and_then(|k| k.string("Debugger")) {
            None => Status::Off,
            Some(value) if value.eq_ignore_ascii_case(&self.command()) => Status::Mote,
            Some(value) => Status::Other(value),
        }
    }

    /// Needs administrator rights for the real registry and Program Files.
    pub fn enable(&self, source: &Path) -> Result<(), String> {
        let target = self.target();
        std::fs::create_dir_all(&self.folder).map_err(|e| format!("Could not create {}: {e}", self.folder.display()))?;
        let same = std::fs::canonicalize(source).ok().zip(std::fs::canonicalize(&target).ok()).is_some_and(|(a, b)| a == b);
        if !same {
            std::fs::copy(source, &target).map_err(|e| format!("Could not copy Mote to {}: {e}", target.display()))?;
        }
        let data: Vec<u8> = wide(&self.command()).iter().flat_map(|u| u.to_le_bytes()).collect();
        match Key::create(self.root, &self.key) {
            Some(key) if key.set("Debugger", REG_SZ, &data) => Ok(()),
            _ => Err("Windows would not change the setting.".into()),
        }
    }

    /// Removes the switch only when it points at Mote.
    pub fn disable(&self) -> bool {
        if self.status() != Status::Mote {
            return false;
        }
        unsafe { RegDeleteKeyValueW(self.root, wide(&self.key).as_ptr(), wide("Debugger").as_ptr()) == 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs entirely against a scratch key under the current user and a temp folder.
    #[test]
    fn enable_disable_and_leave_other_tools_alone() {
        let key = r"Software\MoteSelfTestReplace";
        let folder = std::env::temp_dir().join("mote-replace-test");
        let it = Replacement { root: HKEY_CURRENT_USER, key: key.into(), folder: folder.clone() };
        let source = std::env::current_exe().unwrap();

        assert_eq!(it.status(), Status::Off);
        assert!(!it.disable());
        it.enable(&source).unwrap();
        assert_eq!(it.status(), Status::Mote);
        assert!(it.target().exists());
        it.enable(&it.target()).unwrap(); // enabling from the installed copy is fine
        assert!(it.disable());
        assert_eq!(it.status(), Status::Off);

        let other: Vec<u8> = wide("procexp.exe").iter().flat_map(|u| u.to_le_bytes()).collect();
        Key::create(HKEY_CURRENT_USER, key).unwrap().set("Debugger", REG_SZ, &other);
        assert_eq!(it.status(), Status::Other("procexp.exe".into()));
        assert!(!it.disable(), "must not remove someone else's setting");

        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
        let _ = std::fs::remove_dir_all(folder);
    }
}
