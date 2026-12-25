@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0package.ps1"
if errorlevel 1 (
    echo Packaging failed.
    pause
    exit /b 1
)
echo Done.
pause
