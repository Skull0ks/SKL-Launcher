@echo off
cd /d "%~dp0"
echo === Building SKL Launcher (Rust) ===
cargo build --release
if errorlevel 1 (
  echo ERROR: cargo build failed.
  pause
  exit /b 1
)

set "ISCC="
if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if exist "%LocalAppData%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LocalAppData%\Programs\Inno Setup 6\ISCC.exe"
if not defined ISCC (
  echo Inno Setup 6 not found. Portable exe: target\release\skl-launcher.exe
  pause
  exit /b 0
)

"%ISCC%" installer.iss
if errorlevel 1 (
  echo ERROR: installer build failed.
  pause
  exit /b 1
)
echo DONE: installer\SKL-Launcher-Setup.exe
