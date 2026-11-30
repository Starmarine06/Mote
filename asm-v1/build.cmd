@echo off
rem Builds build\Mote.exe with MASM from the Visual Studio Build Tools.
setlocal
cd /d "%~dp0"

set "PATH=%PATH%;%ProgramFiles(x86)%\Microsoft Visual Studio\Installer"
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS=%%i"
if not defined VS (echo Visual Studio Build Tools with C++ x64 tools not found & exit /b 1)
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1

if not exist build mkdir build
for %%f in (main snapshot actions theme) do (
    ml64 /nologo /c /W3 /WX /I inc /Fo build\%%f.obj src\%%f.asm || exit /b 1
)
rc /nologo /I res /fo build\mote.res res\mote.rc || exit /b 1
link /nologo /subsystem:windows /entry:Start /nodefaultlib /manifest:no /opt:ref /opt:icf /merge:.rdata=.text /out:build\Mote.exe ^
    build\main.obj build\snapshot.obj build\actions.obj build\theme.obj build\mote.res ^
    kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib advapi32.lib dwmapi.lib uxtheme.lib ntdll.lib || exit /b 1

for %%f in (build\Mote.exe) do echo Built %%f (%%~zf bytes)
