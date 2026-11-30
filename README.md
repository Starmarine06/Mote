# Mote

A light task manager for Windows, written in Rust. It draws its own interface straight on Win32, with no UI framework and no web view.

## Build and run

Needs Rust (MSVC toolchain) and a Windows SDK.

    cargo build --release
    target\release\mote.exe

## Tests

    cargo test --release
    powershell -ExecutionPolicy Bypass -File tests\hidden.ps1 e2e.ps1          # menus and keys, unseen
    powershell -ExecutionPolicy Bypass -File tests\hidden.ps1 background.ps1   # buttons and pages, unseen
    powershell -ExecutionPolicy Bypass -File tests\admin.ps1   # services, all-users startup, Ctrl+Shift+Esc
    powershell -ExecutionPolicy Bypass -File tests\icon.ps1    # loads every core for a few seconds
    cargo run --release --example bench
    cargo run --release --example render -- 2 5 gpu.bmp       # draw a page without a window

## What it does

- Processes: apps, background and Windows groups, one expandable row per program, icons, usage shading
- Performance: CPU (overall or per processor), memory, disk, network, each GPU
- Startup apps: enable and disable, in agreement with Task Manager
- Add any app or script to startup with the Add button or by dropping it on the window
- Users, Details, Services
- End task, end tree, suspend, efficiency mode, priority, affinity, file location, properties
- Search, run new task, light and dark, system accent colour, always on top
- Optional GPU column per app, from the **...** menu (off by default to stay light)
- Optional network column per app, for administrators
- Microsoft Store startup apps are listed alongside the rest
- Optional: open on Ctrl+Shift+Esc instead of Task Manager
- Live icon: CPU and memory bars on the taskbar, also while minimised

## Keys

| Keys | Action |
|---|---|
| Ctrl+F, or just type | Search |
| Ctrl+1 to 6, Ctrl+Tab | Switch page |
| Up, Down, Page Up, Page Down | Move |
| Left, Right | Close or open a group |
| Delete | End the selected task |
| Menu key, Shift+F10 | Actions menu |
| F5, Ctrl+N | Refresh; run new task, or add to startup on that page |

## Ctrl+Shift+Esc

Turn it on from the **...** menu while running as administrator. Mote copies itself to `Program Files\Mote` and sets a `Debugger` value for `taskmgr.exe` under Image File Execution Options, as Process Explorer does. Some antivirus tools warn about that kind of change.

Switch it off in the same menu **before** deleting `Program Files\Mote`. If Task Manager ever stops opening, run this in an administrator terminal:

    reg delete "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe" /v Debugger /f

After rebuilding, switch it off and on again to update the installed copy.

## Not there yet

- App history
- Disk graph covers the first physical disk only
- Dump files and choosing columns
- Screen readers cannot read the hand-drawn tables
- A pinned taskbar shortcut may keep its own icon instead of the live one

`asm-v1` holds the earlier assembly version.

## Privacy and support

Mote collects nothing. See the [privacy policy](PRIVACY.md). For help, see [SUPPORT.md](SUPPORT.md).
