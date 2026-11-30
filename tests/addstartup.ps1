# Add button -> file box -> confirm -> entry exists -> remove it again.
#   powershell -ExecutionPolicy Bypass -File tests\hidden.ps1 addstartup.ps1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\window.ps1"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class A {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  delegate bool Proc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Proc p, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Proc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  static string Class(IntPtr h) { var s = new StringBuilder(128); GetClassName(h, s, 128); return s.ToString(); }
  public static IntPtr Dialog(int process, string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      var t = new StringBuilder(256); GetWindowText(h, t, 256);
      if (p == process && Class(h) == "#32770" && t.ToString() == title) found = h;
      return true;
    }, IntPtr.Zero);
    return found;
  }
  // The file name box is the Edit inside a combo box.
  public static IntPtr NameBox(IntPtr dialog) {
    IntPtr found = IntPtr.Zero;
    EnumChildWindows(dialog, (h, l) => {
      if (found == IntPtr.Zero && Class(h) == "Edit" && Class(GetParent(h)) == "ComboBox") found = h;
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
'@
[A]::SetProcessDPIAware() | Out-Null
$exe = "$PSScriptRoot\..\target\release\mote.exe"
$shots = "$PSScriptRoot\..\target\shots"
New-Item -ItemType Directory -Force $shots | Out-Null
$work = Join-Path $env:TEMP 'mote-e2e'
New-Item -ItemType Directory -Force $work | Out-Null
$file = Join-Path $work 'MoteUiStartup.cmd'
Set-Content $file '@exit'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$script:failed = 0
function Check($label, $ok) { "{0,-34}{1}" -f $label, $(if ($ok) { 'ok' } else { 'FAILED' }); if (-not $ok) { $script:failed++ } }
function Value { (Get-ItemProperty $run -ErrorAction SilentlyContinue).MoteUiStartup }
function Send($msg, $w, $l) { [A]::PostMessage($script:h, $msg, [IntPtr]$w, [IntPtr]$l) | Out-Null; Start-Sleep -Milliseconds 60 }
function Wait-Dialog($title) {
    for ($i = 0; $i -lt 40; $i++) {
        $d = [A]::Dialog($mote.Id, $title)
        if ($d -ne [IntPtr]::Zero) { return $d }
        Start-Sleep -Milliseconds 200
    }
    [IntPtr]::Zero
}

$mote = Start-Process $exe -ArgumentList '--page=3', '--theme=dark' -PassThru
try {
    Start-Sleep -Seconds 2
    $script:h = [MoteWindow]::Of($mote.Id)
    $r = New-Object A+RECT; [A]::GetClientRect($script:h, [ref]$r) | Out-Null
    $scale = [A]::GetDpiForWindow($script:h) / 96
    $point = ([int](30 * $scale) -shl 16) -bor [int]($r.R - 130 * $scale)
    Send 0x200 0 $point; Start-Sleep -Milliseconds 300
    [A]::PostMessage($script:h, 0x201, [IntPtr]1, [IntPtr]$point) | Out-Null
    [A]::PostMessage($script:h, 0x202, [IntPtr]::Zero, [IntPtr]$point) | Out-Null

    $open = Wait-Dialog 'Add to startup'
    Check 'Add button opens the file box' ($open -ne [IntPtr]::Zero)
    Start-Sleep -Seconds 1
    $box = [A]::NameBox($open)
    [A]::SendMessage($box, 0x0C, [IntPtr]::Zero, $file) | Out-Null       # WM_SETTEXT
    [A]::PostMessage($open, 0x111, [IntPtr]1, [IntPtr]::Zero) | Out-Null # OK

    $confirm = Wait-Dialog 'Mote'
    Check 'It asks before adding' ($confirm -ne [IntPtr]::Zero)
    Check 'Nothing written before Yes' ($null -eq (Value))
    [A]::PostMessage($confirm, 0x111, [IntPtr]6, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Seconds 1
    Check 'Entry added' ((Value) -like '*MoteUiStartup.cmd*')

    $w = New-Object A+RECT; [A]::GetWindowRect($script:h, [ref]$w) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ($w.R - $w.L), ($w.B - $w.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
    [A]::PrintWindow($script:h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
    $bmp.Save("$shots\added.png"); $g.Dispose(); $bmp.Dispose()

    # the new entry is already selected: menu, second item is "Remove from startup"
    Send 0x100 0x5D 0; Start-Sleep -Milliseconds 500
    Send 0x100 0x28 0; Send 0x100 0x28 0; Send 0x100 0x0D 0
    $confirm = Wait-Dialog 'Mote'
    Check 'It asks before removing' ($confirm -ne [IntPtr]::Zero)
    [A]::PostMessage($confirm, 0x111, [IntPtr]6, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Seconds 1
    Check 'Entry removed' ($null -eq (Value))
    Check 'The file itself is untouched' (Test-Path $file)
}
finally {
    if (-not $mote.HasExited) { [MoteWindow]::Close($mote.Id) | Out-Null; if (-not $mote.WaitForExit(3000)) { $mote.Kill() } }
    Remove-ItemProperty $run MoteUiStartup -ErrorAction SilentlyContinue
}
"$script:failed check(s) failed"
