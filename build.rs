// Compiles the icon and manifest with rc.exe from the Windows SDK.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=res");
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut tools: Vec<PathBuf> = fs::read_dir(&kits)
        .expect("Windows SDK not found")
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.exists())
        .collect();
    tools.sort();
    let rc = tools.pop().expect("rc.exe not found in the Windows SDK");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.res");
    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("app.rc")
        .current_dir("res")
        .status()
        .expect("could not run rc.exe");
    assert!(status.success(), "rc.exe failed");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:pdh.dll");
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
}
