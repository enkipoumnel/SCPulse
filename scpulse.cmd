@echo off
setlocal
if exist "%~dp0dist\SCPulse.exe" (
    start "" "%~dp0dist\SCPulse.exe" %*
    exit /b 0
)
if exist "%~dp0target\release\scpulse.exe" (
    start "" "%~dp0target\release\scpulse.exe" %*
    exit /b 0
)
if exist "%~dp0target\debug\scpulse.exe" (
    "%~dp0target\debug\scpulse.exe" %*
    exit /b %ERRORLEVEL%
)
echo Binary not found. Run: cargo build --release -p scpulse-app
exit /b 1
