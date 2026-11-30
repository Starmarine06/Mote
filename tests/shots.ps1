# Screenshots pages of the release build into target\shots.
#   powershell -ExecutionPolicy Bypass -File tests\shots.ps1 -Pages 1,2 -Theme dark
param([int[]]$Pages = 1..6, [string]$Theme = 'dark', [int]$Wait = 4, [int]$Width = 0, [int]$Height = 0, [string]$Type = '')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class S {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int ht, uint f);
}
'@
[S]::SetProcessDPIAware() | Out-Null
$exe = "$PSScriptRoot\..\target\release\mote.exe"
$out = "$PSScriptRoot\..\target\shots"
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($page in $Pages) {
    $p = Start-Process $exe -ArgumentList "--page=$page", "--theme=$Theme" -PassThru
    try {
        Start-Sleep -Seconds 1
        $p.Refresh()
        if ($p.HasExited) { throw "mote exited with code $($p.ExitCode)" }
        $h = $p.MainWindowHandle
        if ($Width) { [S]::SetWindowPos($h, [IntPtr]::Zero, 40, 40, $Width, $Height, 4) | Out-Null }
        foreach ($c in $Type.ToCharArray()) { [S]::PostMessage($h, 0x102, [IntPtr][int]$c, [IntPtr]::Zero) | Out-Null }
        Start-Sleep -Seconds $Wait
        $r = New-Object S+RECT
        [S]::GetWindowRect($h, [ref]$r) | Out-Null
        $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $dc = $g.GetHdc(); [S]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
        $name = "$out\page$page-$Theme$(if ($Width) {"-$Width"}).png"
        $bmp.Save($name); $g.Dispose(); $bmp.Dispose()
        $p.Refresh()
        "$name  private={0:N1} MB" -f ((Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate / 1MB)
    }
    finally {
        if (-not $p.HasExited) { $p.CloseMainWindow() | Out-Null; if (-not $p.WaitForExit(3000)) { $p.Kill(); "had to kill page $page" } }
    }
}
