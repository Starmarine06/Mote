# Minimises Mote, adds CPU load, and checks the taskbar icon follows it.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class I {
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr p, int f);
}
'@
$out = "$PSScriptRoot\..\target\shots"
New-Item -ItemType Directory -Force $out | Out-Null
function Grab($h) {
    $icon = [I]::SendMessage($h, 0x7F, [IntPtr]1, [IntPtr]::Zero)
    if ($icon -eq [IntPtr]::Zero) { throw 'Window has no live icon' }
    [System.Drawing.Icon]::FromHandle($icon).ToBitmap()
}
function BarPixels($bmp) {
    $n = 0
    for ($x = 0; $x -lt $bmp.Width / 2; $x++) {
        for ($y = 0; $y -lt $bmp.Height; $y++) {
            $c = $bmp.GetPixel($x, $y)
            # lit CPU bar: blue, amber or red, never the grey track or tile
            if ($c.A -gt 200 -and ([Math]::Max($c.R, $c.B) -gt 180)) { $n++ }
        }
    }
    $n
}
$p = Start-Process "$PSScriptRoot\..\target\release\mote.exe" -ArgumentList '--page=1', '--theme=dark' -PassThru
$jobs = @()
try {
    Start-Sleep 3
    $p.Refresh(); $h = $p.MainWindowHandle
    [I]::ShowWindow($h, 6) | Out-Null
    Start-Sleep 6
    $idle = Grab $h; $idleCount = BarPixels $idle
    $jobs = 1..[Environment]::ProcessorCount | ForEach-Object {
        Start-Process powershell -ArgumentList '-NoProfile', '-Command', '$e=(Get-Date).AddSeconds(12); while((Get-Date) -lt $e){}' -WindowStyle Hidden -PassThru
    }
    Start-Sleep 7
    $busy = Grab $h; $busyCount = BarPixels $busy
    $big = New-Object System.Drawing.Bitmap 384, 192
    $g = [System.Drawing.Graphics]::FromImage($big)
    $g.InterpolationMode = 'NearestNeighbor'; $g.PixelOffsetMode = 'Half'
    $g.Clear([System.Drawing.Color]::Gray)
    $g.DrawImage($idle, 16, 16, 160, 160); $g.DrawImage($busy, 208, 16, 160, 160)
    $big.Save("$out\icon.png"); $g.Dispose()
    "CPU bar pixels idle={0} busy={1}" -f $idleCount, $busyCount
    Start-Sleep 10                                   # load finishes
    $p.Refresh(); $cpu0 = $p.TotalProcessorTime.TotalMilliseconds; $gdi0 = [I]::GetGuiResources($p.Handle, 0); $user0 = [I]::GetGuiResources($p.Handle, 1)
    Start-Sleep 30
    $p.Refresh()
    "minimised cost: {0:N0} ms CPU in 30 s" -f ($p.TotalProcessorTime.TotalMilliseconds - $cpu0)
    "GDI objects {0} -> {1}, USER objects {2} -> {3}" -f $gdi0, [I]::GetGuiResources($p.Handle, 0), $user0, [I]::GetGuiResources($p.Handle, 1)
}
finally {
    $jobs | Where-Object { -not $_.HasExited } | Stop-Process -Force -Confirm:$false
    $p.CloseMainWindow() | Out-Null; if (-not $p.WaitForExit(3000)) { $p.Kill(); 'had to kill Mote' }
}
