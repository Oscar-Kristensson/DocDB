@echo off
setlocal enabledelayedexpansion

:: Adds the folder this script is run from to the current user's PATH.
:: No admin rights required (only touches the User PATH, not the System PATH).

set "NEWDIR=%~dp0"
:: Strip trailing backslash, if any
if "%NEWDIR:~-1%"=="\" set "NEWDIR=%NEWDIR:~0,-1%"

:: Read the current user PATH from the registry (may be empty if never set)
for /f "usebackq tokens=2,*" %%A in (`reg query "HKCU\Environment" /v Path 2^>nul`) do set "USERPATH=%%B"

:: Check if it's already present (case-insensitive)
echo !USERPATH! | find /i "!NEWDIR!" >nul
if !errorlevel! equ 0 (
    echo "%NEWDIR%" is already in your PATH. Nothing to do.
    goto :end
)

if defined USERPATH (
    set "NEWPATH=!USERPATH!;!NEWDIR!"
) else (
    set "NEWPATH=!NEWDIR!"
)

setx PATH "!NEWPATH!" >nul
if !errorlevel! equ 0 (
    echo Added "%NEWDIR%" to your PATH.
    echo Open a NEW command prompt / PowerShell window for the change to take effect.
) else (
    echo Failed to update PATH. Try running this script again, or run it as Administrator.
)

:end
pause