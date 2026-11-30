# Runs another test script on a separate, never-shown desktop, so its windows
# cannot appear over or take focus from whatever you are doing.
#   powershell -ExecutionPolicy Bypass -File tests\hidden.ps1 e2e.ps1
param([Parameter(Mandatory)][string]$Script, [int]$TimeoutSeconds = 150)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct STARTUPINFO {
    public int cb; public string reserved, desktop, title;
    public int x, y, xs, ys, xc, yc, fill, flags; public short show, cb2; public IntPtr r2, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] public struct PROCESS_INFORMATION { public IntPtr process, thread; public int pid, tid; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  public static extern IntPtr CreateDesktopW(string name, IntPtr d, IntPtr m, uint flags, uint access, IntPtr sa);
  [DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr h);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  public static extern bool CreateProcessW(string app, System.Text.StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit,
    uint flags, IntPtr env, string dir, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
  [DllImport("kernel32.dll")] public static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
}
'@
$desktop = [D]::CreateDesktopW('MoteTests', [IntPtr]::Zero, [IntPtr]::Zero, 0, 0x10000000, [IntPtr]::Zero)
if ($desktop -eq [IntPtr]::Zero) { throw 'Could not create the test desktop' }
try {
    $log = "$PSScriptRoot\..\target\hidden.log"
    New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
    $line = "cmd.exe /c powershell -NoProfile -ExecutionPolicy Bypass -File `"$PSScriptRoot\$Script`" > `"$log`" 2>&1"
    $si = New-Object D+STARTUPINFO
    $si.cb = [Runtime.InteropServices.Marshal]::SizeOf([type][D+STARTUPINFO])
    $si.desktop = 'winsta0\MoteTests'
    $pi = New-Object D+PROCESS_INFORMATION
    $cmd = New-Object System.Text.StringBuilder $line
    if (-not [D]::CreateProcessW([NullString]::Value, $cmd, [IntPtr]::Zero, [IntPtr]::Zero, $false, 0x08000000, [IntPtr]::Zero, [NullString]::Value, [ref]$si, [ref]$pi)) {
        throw 'Could not start the test on the hidden desktop'
    }
    if ([D]::WaitForSingleObject($pi.process, $TimeoutSeconds * 1000) -ne 0) {
        taskkill /pid $pi.pid /t /f | Out-Null
        "TIMED OUT after $TimeoutSeconds s"
    }
    [D]::CloseHandle($pi.process) | Out-Null; [D]::CloseHandle($pi.thread) | Out-Null
    Get-Content $log
}
finally { [D]::CloseDesktop($desktop) | Out-Null }
