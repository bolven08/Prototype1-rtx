@echo off
setlocal
cd /d "%~dp0"

set "CARGO_BIN="
where cargo >nul 2>&1
if "%errorlevel%"=="0" (
    set "CARGO_BIN=cargo"
) else if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "CARGO_BIN=%USERPROFILE%\.cargo\bin\cargo.exe"
)
if not defined CARGO_BIN (
    echo ERROR: cargo.exe not found. Install Rust with i686-pc-windows-msvc and x86_64-pc-windows-msvc targets.
    exit /b 1
)

set "MANIFEST=%~dp0Cargo.toml"
set "CARGO_FLAGS=--locked"
if defined RTX_CARGO_OFFLINE set "CARGO_FLAGS=--offline --locked"

echo [1/5] Building 32-bit prototype_rtx.asi (i686-pc-windows-msvc, release)...
"%CARGO_BIN%" build %CARGO_FLAGS% --release --manifest-path "%MANIFEST%" --package prototype_rtx --target i686-pc-windows-msvc
if not "%errorlevel%"=="0" exit /b 1

echo [2/5] Running 32-bit unit tests...
"%CARGO_BIN%" test %CARGO_FLAGS% --manifest-path "%MANIFEST%" --package prototype_rtx --target i686-pc-windows-msvc --test unit_tests
if not "%errorlevel%"=="0" exit /b 1

if /i not "%~1"=="--skip-device-tests" (
    echo [3/5] Running 32-bit D3D9 hardware device tests...
    "%CARGO_BIN%" test %CARGO_FLAGS% --manifest-path "%MANIFEST%" --package prototype_rtx --target i686-pc-windows-msvc --test device_tests -- --test-threads=1
    if errorlevel 1 exit /b 1
) else (
    echo [3/5] Skipping D3D9 device tests ^(--skip-device-tests^).
)

echo [4/5] Building and testing 64-bit prototype_sky_reader.exe (x86_64-pc-windows-msvc, static CRT)...
"%CARGO_BIN%" build %CARGO_FLAGS% --release --manifest-path "%MANIFEST%" --package prototype_sky_reader --target x86_64-pc-windows-msvc
if not "%errorlevel%"=="0" exit /b 1
"%CARGO_BIN%" test %CARGO_FLAGS% --manifest-path "%MANIFEST%" --package prototype_sky_reader --target x86_64-pc-windows-msvc
if not "%errorlevel%"=="0" exit /b 1

echo [5/5] Staging build outputs to build-x86\ and build-x64\...
if not exist "%~dp0build-x86" mkdir "%~dp0build-x86"
if not exist "%~dp0build-x64" mkdir "%~dp0build-x64"
copy /y "%~dp0target\i686-pc-windows-msvc\release\prototype_rtx.dll" "%~dp0build-x86\prototype_rtx.asi" >nul
if not "%errorlevel%"=="0" exit /b 1
if exist "%~dp0target\i686-pc-windows-msvc\release\prototype_rtx.pdb" (
    copy /y "%~dp0target\i686-pc-windows-msvc\release\prototype_rtx.pdb" "%~dp0build-x86\prototype_rtx.pdb" >nul
    if not "%errorlevel%"=="0" exit /b 1
) else if exist "%~dp0build-x86\prototype_rtx.pdb" (
    del /q "%~dp0build-x86\prototype_rtx.pdb" >nul 2>&1
)
copy /y "%~dp0target\x86_64-pc-windows-msvc\release\prototype_sky_reader.exe" "%~dp0build-x64\prototype_sky_reader.exe" >nul
if not "%errorlevel%"=="0" exit /b 1

echo Build succeeded:
echo   %~dp0build-x86\prototype_rtx.asi
if exist "%~dp0build-x86\prototype_rtx.pdb" echo   %~dp0build-x86\prototype_rtx.pdb
echo   %~dp0build-x64\prototype_sky_reader.exe
exit /b 0
