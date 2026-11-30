# Run new task and Properties (safe on a hidden desktop), and with -Visible also
# Open file location and Search online, which show a window on your screen.
#   powershell -ExecutionPolicy Bypass -File tests\hidden.ps1 shell.ps1
#   powershell -ExecutionPolicy Bypass -File tests\shell.ps1 -Visible
param([switch]$Visible)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\window.ps1"
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class S {
  delegate bool Proc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Proc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // Visible windows as "handle|pid|class|title"
  public static string[] All() {
    var list = new System.Collections.Generic.List<string>();
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true;
      uint p; GetWindowThreadProcessId(h, out p);
      var c = new StringBuilder(128); GetClassName(h, c, 128);
      var t = new StringBuilder(512); GetWindowText(h, t, 512);
      list.Add(h + "|" + p + "|" + c + "|" + t);
      return true;
    }, IntPtr.Zero);
    return list.ToArray();
  }
}
'@
$exe = "$PSScriptRoot\..\target\release\mote.exe"
$work = Join-Path $env:TEMP 'mote-e2e'
New-Item -ItemType Directory -Force $work | Out-Null
$victimExe = "$work\motevictim.exe"
Copy-Item "$env:SystemRoot\System32\PING.EXE" $victimExe -Force
$script:failed = 0
function Check($label, $ok) { "{0,-30}{1}" -f $label, $(if ($ok) { 'ok' } else { 'FAILED' }); if (-not $ok) { $script:failed++ } }
function Key($vk) { [S]::PostMessage($script:h, 0x100, [IntPtr]$vk, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 60 }
function Search($text) {
    Key 0x1B
    foreach ($c in $text.ToCharArray()) { [S]::PostMessage($script:h, 0x102, [IntPtr][int]$c, [IntPtr]::Zero) | Out-Null }
    Start-Sleep -Milliseconds 500
}
# Menu: End, Tree, Suspend, Resume, Eff on, Eff off, Priority, Affinity, Location, Search, Properties
function Menu($item) {
    Key 0x5D; Start-Sleep -Milliseconds 500
    for ($i = 0; $i -lt $item; $i++) { Key 0x28 }
    Key 0x0D
}
function Wait-Window([scriptblock]$match, $seconds = 8) {
    for ($i = 0; $i -lt $seconds * 4; $i++) {
        $found = [S]::All() | Where-Object $match | Select-Object -First 1
        if ($found) { return $found }
        Start-Sleep -Milliseconds 250
    }
}
function Close-Window($line) { [S]::PostMessage([IntPtr][long]($line.Split('|')[0]), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }

$victim = Start-Process $victimExe -ArgumentList '-t', '127.0.0.1' -WindowStyle Hidden -PassThru
$mote = Start-Process $exe -ArgumentList '--page=5', '--theme=dark' -PassThru
try {
    Start-Sleep -Seconds 2
    $script:h = [MoteWindow]::Of($mote.Id)
    Search 'motevictim'; Key 0x28

    if (-not $Visible) {
        Menu 11
        $box = Wait-Window { $_ -match '\|#32770\|motevictim.*Properties' }
        Check 'Properties dialog opens' ([bool]$box)
        if ($box) { Close-Window $box }
        Start-Sleep -Seconds 1

        # F5 first proves keys reach the window; Ctrl needs real key state, so use the button
        $r = Add-Type -PassThru -Name Rc -Namespace T -MemberDefinition '[StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; } [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r); [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
        [T.Rc]::SetProcessDPIAware() | Out-Null
        $client = New-Object 'T.Rc+RECT'; [T.Rc]::GetClientRect($script:h, [ref]$client) | Out-Null
        $scale = [T.Rc]::GetDpiForWindow($script:h) / 96
        # "Run new task" sits just left of the menu button
        $point = [IntPtr](([int](30 * $scale) -shl 16) -bor [int]($client.R - 118 * $scale))
        [S]::PostMessage($script:h, 0x200, [IntPtr]::Zero, $point) | Out-Null; Start-Sleep -Milliseconds 300
        [S]::PostMessage($script:h, 0x201, [IntPtr]1, $point) | Out-Null
        [S]::PostMessage($script:h, 0x202, [IntPtr]::Zero, $point) | Out-Null
        $run = Wait-Window { $_ -match "\|$($mote.Id)\|#32770\|" }
        Check 'Run new task dialog opens' ([bool]$run)
        if ($run) { [S]::PostMessage([IntPtr][long]($run.Split('|')[0]), 0x111, [IntPtr]2, [IntPtr]::Zero) | Out-Null }
        Start-Sleep -Seconds 1
    }
    else {
        $shell = New-Object -ComObject Shell.Application
        Menu 9
        $folder = $null
        for ($i = 0; -not $folder -and $i -lt 32; $i++) {
            Start-Sleep -Milliseconds 250
            $folder = $shell.Windows() | Where-Object { $_.LocationURL -like '*mote-e2e*' } | Select-Object -First 1
        }
        Check 'Open file location' ([bool]$folder)
        if ($folder) {
            Start-Sleep -Seconds 1
            $selected = @($folder.Document.SelectedItems() | ForEach-Object { $_.Name })
            Check 'The program is selected' (($selected -join ' ') -like '*motevictim*')
            $folder.Quit()
        }
        $script:h = [MoteWindow]::Of($mote.Id)
        Menu 10
        $tab = Wait-Window { $_ -match 'motevictim\.exe.*(Search|Bing)' } 15
        Check 'Search online opens browser' ([bool]$tab)
    }
    Check 'Mote still running' (-not $mote.HasExited)
}
finally {
    if (-not $mote.HasExited) { [MoteWindow]::Close($mote.Id) | Out-Null; if (-not $mote.WaitForExit(3000)) { $mote.Kill(); 'had to kill Mote' } }
    if (-not $victim.HasExited) { $victim.Kill() }
}
"$script:failed check(s) failed"
