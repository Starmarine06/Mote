# Launches Mote, screenshots both tabs, ends a throwaway process through the UI,
# and reports memory and CPU use. Run after build.cmd.
param([string]$Out = "$PSScriptRoot\..\build\shots")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint a, bool i, int pid);
  [DllImport("kernel32.dll")] public static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr a, IntPtr n, uint t, uint pr);
  [DllImport("kernel32.dll")] public static extern bool VirtualFreeEx(IntPtr p, IntPtr a, IntPtr n, uint t);
  [DllImport("kernel32.dll")] public static extern bool WriteProcessMemory(IntPtr p, IntPtr a, byte[] b, int n, IntPtr w);
  [DllImport("kernel32.dll")] public static extern bool ReadProcessMemory(IntPtr p, IntPtr a, byte[] b, int n, IntPtr r);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
}
'@
[W]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force $Out | Out-Null

function Save-Shot($h, $name) {
    $r = New-Object W+RECT
    [W]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc(); [W]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
    $bmp.Save((Join-Path $Out $name)); $g.Dispose(); $bmp.Dispose()
}
# List view messages take pointers, so the LVITEM has to live inside Mote
function Invoke-ListItem($list, $procId, [scriptblock]$body) {
    $p = [W]::OpenProcess(0x38, $false, $procId)
    $mem = [W]::VirtualAllocEx($p, [IntPtr]::Zero, [IntPtr]4096, 0x3000, 4)
    try { & $body $p $mem }
    finally { [W]::VirtualFreeEx($p, $mem, [IntPtr]::Zero, 0x8000) | Out-Null; [W]::CloseHandle($p) | Out-Null }
}
function Find-Row($list, $procId, $name) {
    Invoke-ListItem $list $procId {
        param($p, $mem)
        $item = New-Object byte[] 88
        [BitConverter]::GetBytes([long]($mem.ToInt64() + 512)).CopyTo($item, 24)   # pszText
        [BitConverter]::GetBytes([int]260).CopyTo($item, 32)                       # cchTextMax
        [W]::WriteProcessMemory($p, $mem, $item, 88, [IntPtr]::Zero) | Out-Null
        $count = [int][W]::SendMessage($list, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero)
        for ($i = 0; $i -lt $count; $i++) {
            $len = [int][W]::SendMessage($list, 0x1073, [IntPtr]$i, $mem)
            $buf = New-Object byte[] ($len * 2)
            [W]::ReadProcessMemory($p, [IntPtr]($mem.ToInt64() + 512), $buf, $buf.Length, [IntPtr]::Zero) | Out-Null
            if ([Text.Encoding]::Unicode.GetString($buf) -eq $name) { return $i }
        }
        return -1
    }
}
function Select-Row($list, $procId, $row) {
    Invoke-ListItem $list $procId {
        param($p, $mem)
        $item = New-Object byte[] 88
        [BitConverter]::GetBytes([int]3).CopyTo($item, 12)      # state: focused | selected
        [BitConverter]::GetBytes([int]3).CopyTo($item, 16)      # stateMask
        [W]::WriteProcessMemory($p, $mem, $item, 88, [IntPtr]::Zero) | Out-Null
        [W]::SendMessage($list, 0x102B, [IntPtr]$row, $mem) | Out-Null
        [W]::SendMessage($list, 0x1013, [IntPtr]$row, [IntPtr]::Zero) | Out-Null
    }
}
# Opens the right-click menu from the keyboard and picks the Nth item
function Invoke-Menu($h, $list, $downs) {
    [W]::PostMessage($h, 0x7B, $list, [IntPtr](-1)) | Out-Null
    Start-Sleep -Milliseconds 400
    for ($i = 0; $i -lt $downs; $i++) { [W]::PostMessage($h, 0x100, [IntPtr]0x28, [IntPtr]::Zero) | Out-Null }
    [W]::PostMessage($h, 0x100, [IntPtr]0x0D, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Milliseconds 800
}
function Test-Suspended($proc) {
    $proc.Refresh()
    -not ($proc.Threads | Where-Object { $_.ThreadState -ne 'Wait' -or $_.WaitReason -ne 'Suspended' })
}
function Send-Command($h, $id) { [W]::PostMessage($h, 0x111, [IntPtr]$id, [IntPtr]::Zero) | Out-Null }

$victimExe = Join-Path $env:TEMP 'motevictim.exe'
Copy-Item "$env:SystemRoot\System32\PING.EXE" $victimExe -Force
$victim = Start-Process $victimExe -ArgumentList '-t', '127.0.0.1' -WindowStyle Hidden -PassThru
$mote = Start-Process "$PSScriptRoot\..\build\Mote.exe" -PassThru
try {
    Start-Sleep -Seconds 3
    $mote.Refresh()
    if ($mote.HasExited) { throw "Mote exited with code $($mote.ExitCode)" }
    $h = $mote.MainWindowHandle
    if ($h -eq [IntPtr]::Zero) { throw 'No main window' }
    $list = [W]::FindWindowEx($h, [IntPtr]::Zero, 'SysListView32', [NullString]::Value)
    "rows on Processes tab: " + [W]::SendMessage($list, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero)
    Save-Shot $h 'processes.png'

    Send-Command $h 102
    Start-Sleep -Seconds 2
    "rows on Details tab:   " + [W]::SendMessage($list, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero)
    Save-Shot $h 'details.png'

    # select the throwaway process and press End task
    $row = Find-Row $list $mote.Id 'motevictim.exe'
    if ($row -lt 0) { throw 'Test process not found in the list' }
    Select-Row $list $mote.Id $row
    Start-Sleep -Milliseconds 1500          # selection must survive a refresh
    Save-Shot $h 'selected.png'
    Send-Command $h 104
    Start-Sleep -Seconds 1
    $victim.Refresh()
    "End task worked:       $($victim.HasExited)"

    # right-click actions on a parent with a child
    $treeExe = Join-Path $env:TEMP 'motetree.exe'
    Copy-Item "$env:SystemRoot\System32\cmd.exe" $treeExe -Force
    $parent = Start-Process $treeExe -ArgumentList '/c', "`"$victimExe`" -t 127.0.0.1" -WindowStyle Hidden -PassThru
    Start-Sleep -Seconds 2
    $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($parent.Id) AND Name='motevictim.exe'"
    if (-not $child) { throw 'Test child process did not start' }
    $row = Find-Row $list $mote.Id 'motetree.exe'
    Select-Row $list $mote.Id $row
    Invoke-Menu $h $list 3
    "Suspend worked:        $(Test-Suspended $parent)"
    Invoke-Menu $h $list 4
    "Resume worked:         $(-not (Test-Suspended $parent))"
    Invoke-Menu $h $list 2
    $box = [W]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, '#32770', 'Mote')
    if ($box -eq [IntPtr]::Zero) { throw 'No confirmation before ending a tree' }
    [W]::PostMessage($box, 0x111, [IntPtr]6, [IntPtr]::Zero) | Out-Null    # Yes
    Start-Sleep -Seconds 1
    $parent.Refresh()
    "End tree, parent:      $($parent.HasExited)"
    "End tree, child:       $(-not (Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue))"

    Send-Command $h 331
    Start-Sleep -Seconds 1
    Save-Shot $h 'light.png'
    Send-Command $h 331

    # idle cost over 20 seconds, back on the Processes tab
    Send-Command $h 101
    Start-Sleep -Seconds 2
    $mote.Refresh(); $before = $mote.TotalProcessorTime
    Start-Sleep -Seconds 20
    $mote.Refresh()
    $cpu = ($mote.TotalProcessorTime - $before).TotalSeconds / 20 / [Environment]::ProcessorCount * 100
    $private = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($mote.Id)").WorkingSetPrivate
    "private working set:   {0:N1} MB" -f ($private / 1MB)
    "total working set:     {0:N1} MB" -f ($mote.WorkingSet64 / 1MB)
    "average CPU:           {0:N2} %" -f $cpu
    "handles:               $($mote.HandleCount)"
}
finally {
    if (-not $mote.HasExited) { $mote.CloseMainWindow() | Out-Null; if (-not $mote.WaitForExit(3000)) { $mote.Kill() } }
    if (-not $victim.HasExited) { $victim.Kill() }
    "Mote closed with code: $($mote.ExitCode)"
}
