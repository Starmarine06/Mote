# UI checks that need no popup menu, so they work on a hidden desktop:
#   powershell -ExecutionPolicy Bypass -File tests\hidden.ps1 background.ps1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\window.ps1"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class B {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
}
'@
[B]::SetProcessDPIAware() | Out-Null
$exe = "$PSScriptRoot\..\target\release\mote.exe"
$work = Join-Path $env:TEMP 'mote-e2e'
New-Item -ItemType Directory -Force $work | Out-Null
$victimExe = "$work\motevictim.exe"
Copy-Item "$env:SystemRoot\System32\PING.EXE" $victimExe -Force
$script:failed = 0
function Check($label, $ok) { "{0,-34}{1}" -f $label, $(if ($ok) { 'ok' } else { 'FAILED' }); if (-not $ok) { $script:failed++ } }
function Send($msg, $w, $l) { [B]::PostMessage($script:h, $msg, [IntPtr]$w, [IntPtr]$l) | Out-Null; Start-Sleep -Milliseconds 60 }
function Key($vk) { Send 0x100 $vk 0 }
function Search($text) { Key 0x1B; foreach ($c in $text.ToCharArray()) { Send 0x102 ([int]$c) 0 }; Start-Sleep -Milliseconds 500 }
# Position in 96 DPI units; negative x counts from the right edge
function Click([int]$x, [int]$y) {
    $r = New-Object B+RECT; [B]::GetClientRect($script:h, [ref]$r) | Out-Null
    $s = [B]::GetDpiForWindow($script:h) / 96
    $px = if ($x -lt 0) { [int]($r.R + $x * $s) } else { [int]($x * $s) }
    $l = ([int]($y * $s) -shl 16) -bor $px
    Send 0x200 0 $l; Start-Sleep -Milliseconds 200
    # Down and up together: the real pointer is elsewhere, so any pause lets
    # Windows report that it left, which rightly cancels a click.
    [B]::PostMessage($script:h, 0x201, [IntPtr]1, [IntPtr]$l) | Out-Null
    [B]::PostMessage($script:h, 0x202, [IntPtr]::Zero, [IntPtr]$l) | Out-Null
    Start-Sleep -Milliseconds 700
}
function Open-Mote($page) {
    $script:mote = Start-Process $exe -ArgumentList "--page=$page", '--theme=dark' -PassThru
    Start-Sleep -Seconds 2
    $script:h = [MoteWindow]::Of($script:mote.Id)
    if ($script:h -eq [IntPtr]::Zero) { throw "no window for page $page" }
}
function Close-Mote {
    if (-not $script:mote.HasExited) {
        [MoteWindow]::Close($script:mote.Id) | Out-Null
        if (-not $script:mote.WaitForExit(3000)) { $script:mote.Kill(); Check 'Mote closes cleanly' $false }
    }
}
function Start-Victim { Start-Process $victimExe -ArgumentList '-t', '127.0.0.1' -WindowStyle Hidden -PassThru }

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
$name = 'MoteE2EStartup'
function FirstByte { $v = (Get-ItemProperty $approved -ErrorAction SilentlyContinue).$name; if ($v) { $v[0] } else { -1 } }

try {
    # Details: Delete key and the End task button
    $victim = Start-Victim; Open-Mote 5
    Search 'motevictim'
    Key 0x2E; Start-Sleep -Milliseconds 700
    $victim.Refresh(); Check 'Delete needs a chosen row' (-not $victim.HasExited)
    Key 0x28; Key 0x2E; Start-Sleep -Seconds 1
    $victim.Refresh(); Check 'Delete ends the chosen task' $victim.HasExited
    $victim = Start-Victim; Start-Sleep -Seconds 2
    Search 'motevictim'; Key 0x28; Start-Sleep -Milliseconds 400
    Click -230 30            # End task: left of "Run new task" and the menu button
    $victim.Refresh(); Check 'End task button' $victim.HasExited
    Close-Mote

    # Startup apps: the header button, on a throwaway entry
    Set-ItemProperty $run $name 'cmd.exe /c exit'
    Open-Mote 3
    Search $name; Key 0x28; Start-Sleep -Milliseconds 400
    Key 0x2E; Start-Sleep -Milliseconds 700
    Check 'Delete leaves startup alone' ((FirstByte) -eq -1)
    Click -250 30; Check 'Startup Disable button' ((FirstByte) -eq 3)
    Click -250 30; Check 'Startup Enable button' ((FirstByte) -eq 2)
    Close-Mote

    # Every page opens, survives a few refreshes and closes
    foreach ($page in 1..6) {
        Open-Mote $page
        Start-Sleep -Seconds 2
        $script:mote.Refresh(); Check "Page $page stays up" (-not $script:mote.HasExited)
        Close-Mote
    }
}
finally {
    Get-Process motevictim -ErrorAction SilentlyContinue | Stop-Process -Force -Confirm:$false
    Remove-ItemProperty $run $name -ErrorAction SilentlyContinue
    Remove-ItemProperty $approved $name -ErrorAction SilentlyContinue
}
"$script:failed check(s) failed"
