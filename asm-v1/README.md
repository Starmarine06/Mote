# Mote

A small Windows task manager written in x64 assembly (MASM). The program is about 24 KB and talks straight to the Windows API, with no runtime library.

## Build and test

Needs Visual Studio Build Tools with the C++ x64 tools and a Windows SDK.

    build.cmd
    powershell -ExecutionPolicy Bypass -File tests\smoke.ps1

The program lands in `build\Mote.exe`.

## What works (stage 1)

- Processes tab: apps, background and system groups with CPU, memory, I/O and PID
- Details tab: PID, status, user, CPU, memory, threads, handles
- End task, End process tree, Suspend, Resume, Set priority
- Open file location, Search online, Properties, Go to details
- Run new task, update speed, always on top, light and dark mode, restart as administrator
- Delete ends the selected task, F5 refreshes, minimising stops all polling

## Not there yet

Compared with Windows Task Manager:

- Performance, Startup apps, Services, Users and App history pages
- Grouping several processes of one app under a single expandable row
- Friendly app names and icons
- Per-process GPU and network use. The I/O column counts all reads and writes, not just disk
- CPU affinity, efficiency mode, dump files, extra selectable columns
- Type-to-jump in the list, saved settings, replacing Ctrl+Shift+Esc

## Plan

1. Processes and Details (done)
2. Performance graphs
3. Startup apps, Services, Users
4. App history and the remaining gaps

## Layout

| File | Contents |
|---|---|
| `src/main.asm` | window, layout, list, menus, commands |
| `src/snapshot.asm` | process collection, CPU and I/O rates, sorting |
| `src/actions.asm` | everything done to a process |
| `src/theme.asm` | light and dark drawing |
| `inc/mote.inc` | shared macros and the process record |
