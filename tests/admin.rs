//! Checks that need administrator rights. Ignored by default; run them with
//! tests\admin.ps1. Everything they create is removed again.

use mote::model::netuse::NetMonitor;
use mote::model::replace::{Replacement, Status};
use mote::model::services::{self, Control};
use mote::sys::{wide, Key};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::System::Registry::*;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

const SERVICE: &str = "MoteTestService";

fn sc(args: &[&str]) -> bool {
    Command::new("sc.exe").args(args).output().is_ok_and(|o| o.status.success())
}

struct TestService;

impl Drop for TestService {
    fn drop(&mut self) {
        services::control(SERVICE, Control::Stop);
        sc(&["delete", SERVICE]);
    }
}

fn service() -> services::Service {
    services::list().into_iter().find(|s| s.name == SERVICE).expect("test service")
}

#[test]
#[ignore = "needs administrator"]
fn services_start_restart_and_stop() {
    let program = root().join(r"target\release\examples\test_service.exe");
    assert!(program.exists(), "build the example first");
    let path = format!("\"{}\"", program.display());
    assert!(sc(&["create", SERVICE, "binPath=", &path, "start=", "demand"]), "could not create the service");
    let _cleanup = TestService;

    assert!(services::control(SERVICE, Control::Restart), "restart while stopped should start it");
    pause(1000);
    let first = service();
    assert_eq!(first.state_name(), "Running");

    assert!(services::control(SERVICE, Control::Restart));
    pause(1000);
    let second = service();
    assert_eq!(second.state_name(), "Running");
    assert_ne!(first.pid, second.pid, "restart should give a new process");

    assert!(services::control(SERVICE, Control::Stop));
    pause(1000);
    assert_eq!(service().state_name(), "Stopped");

    assert!(services::control(SERVICE, Control::Start));
    pause(1000);
    assert_eq!(service().state_name(), "Running");
}

#[test]
#[ignore = "needs administrator"]
fn all_users_startup_entry_can_be_switched_off_and_on() {
    use mote::model::startup;
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    let name = "MoteAdminStartup";

    struct Cleanup(&'static str);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            for path in [RUN, APPROVED] {
                unsafe { RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, wide(path).as_ptr(), wide(self.0).as_ptr()) };
            }
        }
    }
    let _cleanup = Cleanup(name);

    let command: Vec<u8> = wide("cmd.exe /c exit").iter().flat_map(|u| u.to_le_bytes()).collect();
    assert!(Key::create(HKEY_LOCAL_MACHINE, RUN).expect("run key").set(name, REG_SZ, &command));
    let find = || startup::list().into_iter().find(|e| e.name == name).expect("entry");
    assert!(find().enabled);
    assert!(startup::set_enabled(&find(), false) && !find().enabled);
    assert!(startup::set_enabled(&find(), true) && find().enabled);
}

#[test]
#[ignore = "needs administrator"]
fn network_bytes_are_credited_to_the_sending_process() {
    let monitor = NetMonitor::start_named("MoteNetworkTest").expect("could not start the trace");
    pause(500);
    let receiver = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let sender = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let to = receiver.local_addr().unwrap();
    let mut buffer = [0u8; 2000];
    for _ in 0..100 {
        sender.send_to(&[7u8; 1000], to).unwrap();
        receiver.recv(&mut buffer).unwrap();
    }
    pause(2500);
    let bytes = monitor.take().get(&std::process::id()).copied().unwrap_or(0);
    println!("counted {bytes} bytes for 100 packets of 1000 sent and received");
    assert!(bytes >= 100_000, "{bytes}");
}

/// How many Mote processes run from the installed copy.
fn installed_motes() -> usize {
    let mut sampler = mote::model::processes::Sampler::default();
    let mut list = Vec::new();
    sampler.refresh(&mut list);
    list.iter().filter(|p| p.path.to_lowercase().ends_with(r"program files\mote\mote.exe")).count()
}

fn close_installed_motes() {
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-Command", r"Get-Process mote -EA 0 | Where-Object Path -like '*Program Files\Mote\*' | Stop-Process -Force"])
        .status();
}

#[test]
#[ignore = "needs administrator"]
fn ctrl_shift_esc_switch_opens_mote_once_and_switches_back() {
    let replacement = Replacement::system();
    if replacement.status() != Status::Off {
        println!("SKIPPED: Task Manager is already replaced on this PC ({:?})", replacement.status());
        return;
    }
    let installed = PathBuf::from(std::env::var("ProgramFiles").unwrap()).join("Mote");
    let existed = installed.exists();

    /// Whatever happens, Task Manager is given back.
    struct Restore(PathBuf, bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            Replacement::system().disable();
            close_installed_motes();
            if !self.1 {
                pause(500);
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
    let _restore = Restore(installed, existed);

    replacement.enable(&root().join(r"target\release\mote.exe")).unwrap();
    assert_eq!(replacement.status(), Status::Mote);

    let task_manager = std::env::var("SystemRoot").unwrap() + r"\System32\Taskmgr.exe";
    Command::new(&task_manager).spawn().unwrap();
    pause(2500);
    assert_eq!(installed_motes(), 1, "opening Task Manager should open Mote");
    Command::new(&task_manager).spawn().unwrap();
    pause(2500);
    assert_eq!(installed_motes(), 1, "a second press should reuse the window");

    assert!(replacement.disable());
    assert_eq!(replacement.status(), Status::Off);
}
