@echo off
setlocal
if exist "%~dp0target\release\scpulse.exe" (
    "%~dp0target\release\scpulse.exe" %*
    exit /b %ERRORLEVEL%
)
if exist "%~dp0target\debug\scpulse.exe" (
    "%~dp0target\debug\scpulse.exe" %*
    exit /b %ERRORLEVEL%
)
echo Binary not found. Run: cargo build --release -p scpulse-app
exit /b 1
