# Drives the release build with keyboard messages against throwaway processes.
#   powershell -ExecutionPolicy Bypass -File tests\e2e.ps1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\window.ps1"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class E {
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
}
'@
$exe = "$PSScriptRoot\..\target\release\mote.exe"
$work = Join-Path $env:TEMP 'mote-e2e'
New-Item -ItemType Directory -Force $work | Out-Null
$victimExe = "$work\motevictim.exe"; $treeExe = "$work\motetree.exe"
Copy-Item "$env:SystemRoot\System32\PING.EXE" $victimExe -Force
Copy-Item "$env:SystemRoot\System32\cmd.exe" $treeExe -Force
$failed = 0
function Check($label, $ok) { "{0,-26}{1}" -f $label, $(if ($ok) { 'ok' } else { 'FAILED' }); if (-not $ok) { $script:failed++ } }
function Key($vk) { [E]::PostMessage($script:h, 0x100, [IntPtr]$vk, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 60 }
function Search($text) {
    Key 0x1B
    foreach ($c in $text.ToCharArray()) { [E]::PostMessage($script:h, 0x102, [IntPtr][int]$c, [IntPtr]::Zero) | Out-Null }
    Start-Sleep -Milliseconds 500
}
# Menu: End task, End process tree, Suspend, Resume, Efficiency on, Efficiency off, Priority, Affinity
function Menu($item) {
    Key 0x5D; Start-Sleep -Milliseconds 400
    for ($i = 0; $i -lt $item; $i++) { Key 0x28 }
    Key 0x0D; Start-Sleep -Milliseconds 900
}
function Suspended($p) { $p.Refresh(); -not ($p.Threads | Where-Object { $_.ThreadState -ne 'Wait' -or $_.WaitReason -ne 'Suspended' }) }

$victim = Start-Process $victimExe -ArgumentList '-t', '127.0.0.1' -WindowStyle Hidden -PassThru
$parent = Start-Process $treeExe -ArgumentList '/c', "`"$victimExe`" -t 127.0.0.2" -WindowStyle Hidden -PassThru
$mote = Start-Process $exe -ArgumentList '--page=5', '--theme=dark' -PassThru
try {
    Start-Sleep -Seconds 2
    $script:h = [MoteWindow]::Of($mote.Id)
    $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($parent.Id) AND Name='motevictim.exe'"

    Search 'motetree'
    Key 0x2E; Start-Sleep -Milliseconds 700
    $parent.Refresh(); Check 'Delete needs a selection' (-not $parent.HasExited)
    Key 0x28
    Menu 3; Check 'Suspend' (Suspended $parent)
    Menu 4; Check 'Resume' (-not (Suspended $parent))
    Menu 5; $parent.Refresh(); Check 'Efficiency mode on' ($parent.PriorityClass -eq 'Idle')
    Menu 6; $parent.Refresh(); Check 'Efficiency mode off' ($parent.PriorityClass -eq 'Normal')

    # Set priority > Below normal
    Key 0x5D; Start-Sleep -Milliseconds 400
    for ($i = 0; $i -lt 7; $i++) { Key 0x28 }
    Key 0x27; for ($i = 0; $i -lt 4; $i++) { Key 0x28 }
    Key 0x0D; Start-Sleep -Milliseconds 900
    $parent.Refresh(); Check 'Set priority' ($parent.PriorityClass -eq 'BelowNormal')

    Menu 2
    $box = [E]::FindWindow('#32770', 'Mote')
    Check 'Tree asks first' ($box -ne [IntPtr]::Zero)
    [E]::PostMessage($box, 0x111, [IntPtr]6, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Seconds 1
    $parent.Refresh()
    Check 'End tree: parent' $parent.HasExited
    Check 'End tree: child' (-not (Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue))

    Search 'motevictim'
    Key 0x28; Key 0x2E; Start-Sleep -Seconds 1
    $victim.Refresh(); Check 'Delete ends the task' $victim.HasExited
    $mote.Refresh(); Check 'Mote still running' (-not $mote.HasExited)
}
finally {
    if (-not $mote.HasExited) { [MoteWindow]::Close($mote.Id) | Out-Null; if (-not $mote.WaitForExit(3000)) { $mote.Kill(); 'had to kill Mote' } }
    Get-Process motevictim, motetree -ErrorAction SilentlyContinue | Stop-Process -Force -Confirm:$false
}

# ---- startup entry: disable and enable from the menu (a throwaway entry) ----
[E]::SetProcessDPIAware() | Out-Null
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
$name = 'MoteE2EStartup'
function FirstByte { $v = (Get-ItemProperty $approved -ErrorAction SilentlyContinue).$name; if ($v) { $v[0] } else { -1 } }
Set-ItemProperty $run $name 'cmd.exe /c exit'
$mote = Start-Process $exe -ArgumentList '--page=3', '--theme=dark' -PassThru
try {
    Start-Sleep -Seconds 2
    $script:h = [MoteWindow]::Of($mote.Id)
    Search $name
    Key 0x28
    Key 0x2E; Start-Sleep -Milliseconds 700
    Check 'Delete leaves startup be' ((FirstByte) -eq -1)
    Menu 1; Check 'Startup disable' ((FirstByte) -eq 3)
    Menu 1; Check 'Startup enable' ((FirstByte) -eq 2)
}
finally {
    if (-not $mote.HasExited) { [MoteWindow]::Close($mote.Id) | Out-Null; if (-not $mote.WaitForExit(3000)) { $mote.Kill() } }
    Remove-ItemProperty $run $name -ErrorAction SilentlyContinue
    Remove-ItemProperty $approved $name -ErrorAction SilentlyContinue
}

# ---- options menu: Show GPU column ----------------------------------------
$shots = "$PSScriptRoot\..\target\shots"
New-Item -ItemType Directory -Force $shots | Out-Null
$mote = Start-Process $exe -ArgumentList '--page=1', '--theme=dark' -PassThru
try {
    Start-Sleep -Seconds 2
    $script:h = [MoteWindow]::Of($mote.Id)
    $client = New-Object E+RECT; [E]::GetClientRect($h, [ref]$client) | Out-Null
    $scale = [E]::GetDpiForWindow($h) / 96
    $point = [IntPtr](([int](30 * $scale) -shl 16) -bor [int]($client.R - 34 * $scale))
    [E]::PostMessage($h, 0x200, [IntPtr]::Zero, $point) | Out-Null; Start-Sleep -Milliseconds 300
    [E]::PostMessage($h, 0x201, [IntPtr]1, $point) | Out-Null
    [E]::PostMessage($h, 0x202, [IntPtr]::Zero, $point) | Out-Null
    Start-Sleep -Milliseconds 600
    Menu 6                       # Refresh, Speed, Theme, Live icon, On top, GPU column
    Start-Sleep -Seconds 3
    $r = New-Object E+RECT; [E]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
    [E]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
    $bmp.Save("$shots\e2e-gpu-menu.png"); $g.Dispose(); $bmp.Dispose()
    $mote.Refresh(); Check 'GPU menu: still running' (-not $mote.HasExited)
}
finally {
    if (-not $mote.HasExited) { [MoteWindow]::Close($mote.Id) | Out-Null; if (-not $mote.WaitForExit(3000)) { $mote.Kill() } }
}
"$failed check(s) failed"
exit $failed
