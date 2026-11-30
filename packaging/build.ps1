# Builds target\msix\layout and packs it into an .msix for Partner Center.
# The Store signs the package, so it is left unsigned here.
#   powershell -ExecutionPolicy Bypass -File packaging\build.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
cargo build --release
if ($LASTEXITCODE) { throw 'build failed' }
python packaging\make_assets.py
if ($LASTEXITCODE) { throw 'could not draw the logos' }

$layout = "$root\target\msix\layout"
if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
New-Item -ItemType Directory -Force "$layout\Assets" | Out-Null
Copy-Item target\release\mote.exe, packaging\AppxManifest.xml, THIRD-PARTY-NOTICES.md $layout
Copy-Item packaging\Assets\Square*.png, packaging\Assets\StoreLogo.png "$layout\Assets"

$tool = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe' | Sort-Object FullName | Select-Object -Last 1
$version = ([xml](Get-Content packaging\AppxManifest.xml)).Package.Identity.Version
$msix = "$root\target\msix\Mote_${version}_x64.msix"
& $tool.FullName pack /o /d $layout /p $msix | Out-Null
if ($LASTEXITCODE) { throw 'makeappx failed' }
"$msix  ({0:N0} KB)" -f ((Get-Item $msix).Length / 1KB)
