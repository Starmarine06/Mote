# Store listing

## Name
Mote Task Manager

## Links
- Privacy: https://github.com/Starmarine06/Mote/blob/main/PRIVACY.md
- Support: https://github.com/Starmarine06/Mote/blob/main/SUPPORT.md
- Website: https://github.com/Starmarine06/Mote

## Short description
A task manager that stays out of the way. About 3 MB of private memory.

## Description
Your PC is crawling and you want to know why. Opening something heavy to find out is the last thing it needs.

Mote shows what's eating your processor, memory, disk, network and graphics card, and lets you stop it. In my own test it used 3.4 MB of private memory where the built-in Task Manager used 95.7 MB.

What's in it:

- Processes grouped by app, with icons and plain names
- Live graphs for CPU, memory, disk, network and each GPU
- Optional per-app GPU and network columns
- Startup apps, including Store apps. Add your own app or script with one button or by dropping the file on the window
- Services, signed-in users and a detailed process table
- End a task or a whole process tree, suspend it, change its priority or switch on efficiency mode
- A taskbar icon that fills up as your CPU and memory do
- Light and dark, in your Windows accent colour

Some actions need administrator rights. Mote asks Windows for them only when you choose to.

It doesn't collect anything, has no ads and no account.

## What's new
First release.

## Search terms
task manager, process manager, system monitor, startup apps, cpu monitor, gpu monitor, lightweight

## Category
Utilities & tools

## Screenshots
The files in `screenshots`, drawn from made-up data.

## Logo
`Assets\StoreListing300.png`

## Justification for restricted capabilities (Partner Center asks for this)

runFullTrust: Mote is a native Win32 desktop program. It lists and controls processes and services.

unvirtualizedResources: Mote is a task manager. Turning startup apps on and off, and adding or removing them, means writing the current user's real Run and StartupApproved registry values and the startup state of Store apps. With registry virtualization on, those writes go to a private copy, so the switch appears to work and does nothing.
