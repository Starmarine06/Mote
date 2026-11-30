//! Startup apps from the Run keys and Startup folders. Enabling and disabling
//! writes the same StartupApproved values Task Manager uses, so both agree.

use crate::sys::{from_wide, wide, Key};
use std::path::PathBuf;
use windows_sys::Win32::System::Registry::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub command: String,
    /// Executable or shortcut on disk, for the icon and "Open file location".
    pub path: String,
    pub scope: &'static str,
    pub enabled: bool,
    machine: bool,
    approved: &'static str,
    /// Registry key of a Microsoft Store startup task; the other kinds have none.
    task: Option<String>,
}

fn root(machine: bool) -> HKEY {
    if machine {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    }
}

/// An odd first byte means disabled; a missing value means enabled.
fn enabled(machine: bool, approved: &str, name: &str) -> bool {
    Key::open(root(machine), &format!(r"{APPROVED}\{approved}"), false)
        .and_then(|k| k.bytes(name))
        .and_then(|(_, data)| data.first().copied())
        .is_none_or(|first| first & 1 == 0)
}

/// The program named at the start of a command line.
pub fn program_of(command: &str) -> String {
    let command = command.trim();
    let program = if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        match command.to_ascii_lowercase().find(".exe") {
            Some(i) => &command[..i + 4],
            None => command.split(' ').next().unwrap_or(""),
        }
    };
    expand(program)
}

fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(value) => out.push_str(&value),
            Err(_) => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out + rest
}

pub fn list() -> Vec<Entry> {
    let mut result = Vec::new();
    let keys = [
        (false, RUN, "Run", "Current user"),
        (true, RUN, "Run", "All users"),
        (true, RUN32, "Run32", "All users"),
    ];
    for (machine, path, approved, scope) in keys {
        let Some(key) = Key::open(root(machine), path, false) else { continue };
        for name in key.value_names() {
            if name.is_empty() {
                continue;
            }
            let command = key.string(&name).unwrap_or_default();
            result.push(Entry {
                enabled: enabled(machine, approved, &name),
                path: program_of(&command),
                name,
                command,
                scope,
                machine,
                approved,
                task: None,
            });
        }
    }
    for (machine, variable, scope) in [(false, "APPDATA", "Current user"), (true, "ProgramData", "All users")] {
        let Ok(base) = std::env::var(variable) else { continue };
        let folder = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = item.file_name().to_string_lossy().into_owned();
            if file.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let path = item.path().to_string_lossy().into_owned();
            result.push(Entry {
                enabled: enabled(machine, "StartupFolder", &file),
                name: file,
                command: path.clone(),
                path,
                scope,
                machine,
                approved: "StartupFolder",
                task: None,
            });
        }
    }
    result.extend(store_apps());
    result
}

// ---- Microsoft Store apps ---------------------------------------------------

const APP_DATA: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

// State of a startup task: 0 never enabled, 1 turned off by the user, 2 on,
// 3 and 4 off and on by policy.
const TASK_OFF: u32 = 1;
const TASK_ON: u32 = 2;

/// `Vendor.App_hash` becomes `App` when Windows has no friendlier name.
fn short_name(family: &str) -> &str {
    let name = family.rsplit_once('_').map_or(family, |(n, _)| n);
    name.rsplit('.').next().unwrap_or(name)
}

/// The name the app declares, resolving `@{...}` resource references.
fn display_name(family: &str, packages: &[String]) -> Option<String> {
    let (name, publisher) = family.rsplit_once('_')?;
    let full = packages
        .iter()
        .find(|p| p.starts_with(&format!("{name}_")) && p.ends_with(&format!("__{publisher}")))?;
    let raw = Key::open(HKEY_CURRENT_USER, &format!(r"{PACKAGES}\{full}"), false)?.string("DisplayName")?;
    resource_references(&raw, full, name)
        .iter()
        .find_map(|reference| load_indirect(reference))
        .or_else(|| Some(raw).filter(|r| !r.is_empty() && !r.starts_with('@') && !r.starts_with("ms-resource:")))
}

/// The `@{...}` forms to try for a declared name. Plain text needs none.
fn resource_references(raw: &str, full: &str, package: &str) -> Vec<String> {
    if raw.starts_with('@') {
        return vec![raw.to_string()];
    }
    let Some(key) = raw.strip_prefix("ms-resource:") else { return Vec::new() };
    if key.starts_with("//") {
        return vec![format!("@{{{full}?{raw}}}")];
    }
    let key = key.trim_start_matches('/');
    // Short keys usually live under Resources, but not always.
    vec![
        format!("@{{{full}?ms-resource://{package}/Resources/{key}}}"),
        format!("@{{{full}?ms-resource://{package}/{key}}}"),
    ]
}

fn load_indirect(reference: &str) -> Option<String> {
    let mut out = [0u16; 256];
    let ok = unsafe {
        windows_sys::Win32::UI::Shell::SHLoadIndirectString(wide(reference).as_ptr(), out.as_mut_ptr(), 256, std::ptr::null())
    };
    (ok >= 0).then(|| from_wide(&out)).filter(|s| !s.is_empty() && !s.starts_with('@'))
}

fn store_apps() -> Vec<Entry> {
    let mut result = Vec::new();
    let Some(root) = Key::open(HKEY_CURRENT_USER, APP_DATA, false) else { return result };
    let packages = Key::open(HKEY_CURRENT_USER, PACKAGES, false).map(|k| k.subkey_names()).unwrap_or_default();
    for family in root.subkey_names() {
        let base = format!(r"{APP_DATA}\{family}");
        let Some(app) = Key::open(HKEY_CURRENT_USER, &base, false) else { continue };
        for task in app.subkey_names() {
            let path = format!(r"{base}\{task}");
            let Some(key) = Key::open(HKEY_CURRENT_USER, &path, false) else { continue };
            // Only startup tasks carry both values.
            let (Some(state), Some(_)) = (key.dword("State"), key.dword("UserEnabledStartupOnce")) else { continue };
            result.push(Entry {
                name: display_name(&family, &packages).unwrap_or_else(|| short_name(&family).to_string()),
                command: format!("{family} ({task})"),
                path: String::new(),
                scope: "Store app",
                enabled: state == TASK_ON || state == 4,
                machine: false,
                approved: "",
                task: Some(path),
            });
        }
    }
    result
}

fn set_task(path: &str, on: bool) -> bool {
    let Some(key) = Key::open(HKEY_CURRENT_USER, path, true) else { return false };
    // Policy decides states 3 and 4.
    if matches!(key.dword("State"), Some(3 | 4)) {
        return false;
    }
    if on {
        key.set_dword("UserEnabledStartupOnce", 1);
    }
    key.set_dword("State", if on { TASK_ON } else { TASK_OFF })
}

// ---- adding and removing ----------------------------------------------------

/// The command line that runs a file of this kind at sign-in.
pub fn command_for(path: &str) -> String {
    let extension = path.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    match extension.as_str() {
        "exe" | "com" | "scr" => format!("\"{path}\""),
        // cmd strips the outer pair of quotes, leaving the path quoted.
        "bat" | "cmd" => format!("\"{system}\\System32\\cmd.exe\" /c \"\"{path}\"\""),
        "ps1" => format!(
            "\"{system}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe\" -NoProfile -ExecutionPolicy Bypass -File \"{path}\""
        ),
        "vbs" | "js" | "wsf" => format!("\"{system}\\System32\\wscript.exe\" \"{path}\""),
        // Anything else opens in whatever program Windows uses for it.
        _ => format!("\"{system}\\explorer.exe\" \"{path}\""),
    }
}

/// Adds the file for the current user and returns the name it was given.
pub fn add(path: &str) -> Result<String, String> {
    if !std::path::Path::new(path).is_file() {
        return Err(format!("{path} is not a file."));
    }
    let command = command_for(path);
    let key = Key::create(HKEY_CURRENT_USER, RUN).ok_or("Windows would not open the startup list.")?;
    let names = key.value_names();
    if let Some(existing) = names.iter().find(|n| key.string(n).is_some_and(|c| c.eq_ignore_ascii_case(&command))) {
        return Err(format!("It already starts with Windows, as {existing}."));
    }
    let stem = std::path::Path::new(path).file_stem().map_or("App".into(), |s| s.to_string_lossy().into_owned());
    let taken = |name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let mut name = stem.clone();
    for number in 2.. {
        if !taken(&name) {
            break;
        }
        name = format!("{stem} {number}");
    }
    // Windows ignores Run commands longer than this.
    if command.encode_utf16().count() > 260 {
        return Err("That path is too long for a startup entry. Move the file somewhere shorter.".into());
    }
    let data: Vec<u8> = crate::sys::wide(&command).iter().flat_map(|u| u.to_le_bytes()).collect();
    // A disabled flag left over from an older entry of this name must not apply.
    remove_value(&format!(r"{APPROVED}\Run"), &name);
    if key.set(&name, REG_SZ, &data) {
        Ok(name)
    } else {
        Err("Windows would not add the entry.".into())
    }
}

fn remove_value(path: &str, name: &str) -> bool {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(path).as_ptr(), wide(name).as_ptr()) == 0 }
}

impl Entry {
    /// Only the current user's own Run entries, which can be added back.
    pub fn removable(&self) -> bool {
        !self.machine && self.approved == "Run" && self.task.is_none()
    }
}

/// Takes the entry off the startup list. The program itself is untouched.
pub fn remove(entry: &Entry) -> bool {
    if !entry.removable() || !remove_value(RUN, &entry.name) {
        return false;
    }
    remove_value(&format!(r"{APPROVED}\Run"), &entry.name);
    true
}

/// All-users entries need administrator rights.
pub fn set_enabled(entry: &Entry, on: bool) -> bool {
    if let Some(task) = &entry.task {
        return set_task(task, on);
    }
    let Some(key) = Key::create(root(entry.machine), &format!(r"{APPROVED}\{}", entry.approved)) else { return false };
    let mut data = [0u8; 12];
    data[0] = if on { 2 } else { 3 };
    if !on {
        let mut now = windows_sys::Win32::Foundation::FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut now) };
        data[4..8].copy_from_slice(&now.dwLowDateTime.to_le_bytes());
        data[8..12].copy_from_slice(&now.dwHighDateTime.to_le_bytes());
    }
    key.set(&entry.name, REG_BINARY, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_program_in_a_command_line() {
        assert_eq!(program_of(r#""C:\A B\app.exe" -tray"#), r"C:\A B\app.exe");
        assert_eq!(program_of(r"C:\Program Files\x\y.EXE /s"), r"C:\Program Files\x\y.EXE");
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(program_of(r"%SystemRoot%\a.exe"), format!(r"{root}\a.exe"));
    }

    #[test]
    fn builds_resource_references() {
        assert!(resource_references("Blip", "f", "p").is_empty());
        assert_eq!(resource_references("@{x}", "f", "p"), ["@{x}"]);
        assert_eq!(resource_references("ms-resource:AppName", "f", "p")[0], "@{f?ms-resource://p/Resources/AppName}");
        assert_eq!(resource_references("ms-resource://a/b", "f", "p"), ["@{f?ms-resource://a/b}"]);
        assert_eq!(short_name("Microsoft.WindowsTerminal_8wekyb3d8bbwe"), "WindowsTerminal");
    }

    #[test]
    fn no_store_app_is_shown_as_a_resource_code() {
        for e in store_apps() {
            assert!(!e.name.starts_with("ms-resource") && !e.name.starts_with('@'), "{}: {}", e.command, e.name);
        }
    }

    /// Runs a startup command line the way Windows would, without a window.
    fn launch(command: &str) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::*;
        let mut line = wide(command);
        unsafe {
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessW(
                std::ptr::null(), line.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, CREATE_NO_WINDOW,
                std::ptr::null(), std::ptr::null(), &si, &mut pi,
            );
            assert!(ok != 0, "could not start {command}");
            WaitForSingleObject(pi.hProcess, 20_000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
    }

    /// Spaces and an ampersand in the path are where quoting usually breaks.
    #[test]
    fn added_scripts_really_run() {
        let folder = std::env::temp_dir().join("mote add & run test");
        std::fs::create_dir_all(&folder).unwrap();
        let scripts = [
            ("a.cmd", "@echo ok> \"%~dp0a.out\"\r\n"),
            ("b.ps1", "Set-Content (Join-Path $PSScriptRoot 'b.out') ok\r\n"),
            ("c.vbs", "Set f = CreateObject(\"Scripting.FileSystemObject\")\r\nf.CreateTextFile(f.BuildPath(f.GetParentFolderName(WScript.ScriptFullName), \"c.out\")).Write \"ok\"\r\n"),
        ];
        let mut missing = Vec::new();
        for (name, body) in scripts {
            let path = folder.join(name);
            std::fs::write(&path, body).unwrap();
            launch(&command_for(&path.to_string_lossy()));
            if !path.with_extension("out").exists() {
                missing.push(name);
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
        assert!(missing.is_empty(), "did not run: {missing:?}");
    }

    #[test]
    fn add_names_the_entry_refuses_duplicates_and_removes_it_again() {
        let folder = std::env::temp_dir().join("mote add test");
        std::fs::create_dir_all(folder.join("other")).unwrap();
        let first = folder.join("MoteAddSelfTest.cmd");
        let second = folder.join(r"other\MoteAddSelfTest.cmd");
        std::fs::write(&first, "@exit").unwrap();
        std::fs::write(&second, "@exit").unwrap();
        let find = |name: &str| list().into_iter().find(|e| e.name == name);

        let a = add(&first.to_string_lossy()).unwrap();
        let again = add(&first.to_string_lossy());
        let b = add(&second.to_string_lossy()).unwrap();
        let entry = find(&a).expect("listed");
        let listed = entry.enabled && entry.removable();
        let removed = remove(&entry) && remove(&find(&b).unwrap()) && find(&a).is_none() && find(&b).is_none();
        let _ = std::fs::remove_dir_all(&folder);

        assert_eq!((a.as_str(), b.as_str()), ("MoteAddSelfTest", "MoteAddSelfTest 2"));
        assert!(again.unwrap_err().contains("already"));
        assert!(listed && removed);
        assert!(add(r"C:\does\not\exist.exe").is_err());
    }

    /// A made-up package under the real location, removed afterwards.
    #[test]
    fn store_startup_task_is_listed_and_switched() {
        let family = "MoteSelfTest.Fake_abc123";
        let path = format!(r"{APP_DATA}\{family}\FakeTask");
        let key = Key::create(HKEY_CURRENT_USER, &path).unwrap();
        key.set_dword("State", 0);
        key.set_dword("UserEnabledStartupOnce", 0);
        let find = || list().into_iter().find(|e| e.command.starts_with(family)).expect("fake task");
        let first = find();
        let on = set_enabled(&find(), true) && find().enabled && key.dword("State") == Some(2);
        let off = set_enabled(&find(), false) && !find().enabled && key.dword("State") == Some(1);
        key.set_dword("State", 4);
        let policy = !set_enabled(&find(), false) && find().enabled;
        unsafe {
            RegDeleteKeyW(HKEY_CURRENT_USER, wide(&path).as_ptr());
            RegDeleteKeyW(HKEY_CURRENT_USER, wide(&format!(r"{APP_DATA}\{family}")).as_ptr());
        }
        assert_eq!((first.name.as_str(), first.scope, first.enabled), ("Fake", "Store app", false));
        assert!(on && off && policy);
    }

    /// Uses a throwaway value under the current user and removes it again.
    #[test]
    fn disable_and_enable_round_trip() {
        let name = "MoteSelfTest";
        let run = Key::create(HKEY_CURRENT_USER, RUN).unwrap();
        let command: Vec<u8> = crate::sys::wide("cmd.exe /c exit").iter().flat_map(|u| u.to_le_bytes()).collect();
        assert!(run.set(name, REG_SZ, &command));
        let find = || list().into_iter().find(|e| e.name == name).expect("test entry");
        let before = find().enabled;
        let off = set_enabled(&find(), false) && !find().enabled;
        let on = set_enabled(&find(), true) && find().enabled;
        unsafe {
            for path in [RUN.to_string(), format!(r"{APPROVED}\Run")] {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, crate::sys::wide(&path).as_ptr(), crate::sys::wide(name).as_ptr());
            }
        }
        assert!(before && off && on);
    }
}
