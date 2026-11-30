# Builds as you, then runs the administrator checks with one Windows permission
# prompt. They use their own test service and registry entries and remove them.
# A Mote window appears briefly while Ctrl+Shift+Esc is checked.
#   powershell -ExecutionPolicy Bypass -File tests\admin.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
if (Get-Process mote -ErrorAction SilentlyContinue) { throw 'Close Mote first.' }

cargo build --release
if ($LASTEXITCODE) { throw 'build failed' }
cargo build --release --example test_service
if ($LASTEXITCODE) { throw 'build failed' }
# cmd does the redirect: PowerShell 5.1 treats redirected stderr as a failure.
$built = cmd /c 'cargo test --release --test admin --no-run --message-format=json 2>nul' |
    ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'admin' -and $_.executable }
$test = $built.executable
if (-not $test) { throw 'could not build the admin tests' }

$log = "$root\target\admin.log"
$line = "/c `"`"$test`" --ignored --test-threads=1 --nocapture > `"$log`" 2>&1`""
$run = Start-Process cmd.exe -ArgumentList $line -Verb RunAs -Wait -PassThru -WindowStyle Hidden
Get-Content $log
if ($run.ExitCode) { "ADMIN TESTS FAILED" } else { "admin tests passed" }
