@echo off
setlocal EnableExtensions
cd /d "%~dp0"
title FinStruct - install or update
set "APP=%~dp0"
set "APP=%APP:~0,-1%"
set "DATA=%APP%\data"
set "PYEXE="
set "FALLBACK="
set "PYURL=https://www.python.org/ftp/python/3.12.8/python-3.12.8-amd64.exe"
set "PYTMP=%TEMP%\finstruct_python_installer.exe"
set "P312=%LOCALAPPDATA%\Programs\Python\Python312\python.exe"
echo.
echo  FinStruct - Financial Statement Builder: install or update in this folder (no administrator rights needed)
echo  --------------------------------------------------------------------------------------------------------
echo  Folder : %APP%
echo  Data   : %DATA%   (kept on update and on uninstall)
echo  Put this folder on the drive you want (e.g. D:\FinStruct) before running install.bat: FinStruct stays here.
echo.

rem FinStruct must be closed: files of a running copy cannot be replaced.
set "FSDIR=%APP%"
powershell -NoProfile -Command "if (Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'python*' -and $_.CommandLine -like ('*' + $env:FSDIR + '*') }) { exit 1 }"
if errorlevel 1 ( echo  [X] FinStruct is open. Close the FinStruct window, then run install.bat again. & pause & exit /b 1 )

rem ---- Python: any installed Python 3.10 or newer is used. If there is none, Python 3.12 is installed for this Windows user.
call :findpy
if not defined PYEXE (
  echo  [i] Python is not installed on this PC. Installing Python 3.12 for this Windows user ^(about 25 MB, internet needed^)...
  call :installpy
  call :findpy
)
if not defined PYEXE goto :nopython
for /f "delims=" %%v in ('"%PYEXE%" -c "import platform; print(platform.python_version())"') do echo  Using Python %%v

rem ---- 1. private Python environment in .venv (rebuilt when its Python was removed or is too old; it holds no client data)
:venv
echo  [1/5] Python environment...
if exist ".venv\Scripts\python.exe" (
  ".venv\Scripts\python.exe" -c "import sys; sys.exit(0 if sys.version_info[:2]>=(3,10) else 1)" >nul 2>nul
  if errorlevel 1 rmdir /s /q ".venv"
)
if not exist ".venv\Scripts\python.exe" "%PYEXE%" -m venv ".venv" >nul 2>nul
if not exist ".venv\Scripts\python.exe" (
  if not defined FALLBACK goto :usefallback
  echo  [X] Could not create the Python environment.
  pause
  exit /b 1
)
set "VPY=%APP%\.venv\Scripts\python.exe"

rem ---- 2. packages: pinned versions, prebuilt wheels only (one tiny pure-Python helper of the window library has no wheel)
echo  [2/5] Packages (first time 1-3 minutes)...
fc /b "requirements.txt" ".venv\finstruct_requirements.ok" >nul 2>nul
if errorlevel 1 (
  "%VPY%" -m pip install --disable-pip-version-check -q --upgrade pip
  "%VPY%" -m pip install --disable-pip-version-check -q --no-deps proxy_tools==0.1.0
  "%VPY%" -m pip install --disable-pip-version-check --only-binary=:all: -r requirements.txt
  if errorlevel 1 goto :pipfailed
  copy /y "requirements.txt" ".venv\finstruct_requirements.ok" >nul
)

rem ---- 3. data folder (inside this folder)
echo  [3/5] Data folder...
if not exist "%DATA%" mkdir "%DATA%"
icacls "%DATA%" /inheritance:r /grant:r "%USERNAME%":(OI)(CI)F /grant:r *S-1-5-32-544:(OI)(CI)F /grant:r *S-1-5-18:(OI)(CI)F >nul 2>nul

rem ---- 4. check: the app loads, and the window engine (Microsoft Edge WebView2) is present
echo  [4/5] Checking...
"%VPY%" -c "import backend.main, webview" 2>nul
if errorlevel 1 goto :loadfailed
set "WV="
reg query "HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" /v pv >nul 2>nul && set "WV=1"
reg query "HKCU\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" /v pv >nul 2>nul && set "WV=1"
if not defined WV echo  [!] Microsoft Edge WebView2 not found: install it from https://go.microsoft.com/fwlink/p/?LinkId=2124703 or use "FinStruct (browser mode)".

rem ---- 5. shortcuts: Desktop + Start menu, pointing at this folder
echo  [5/5] Shortcuts...
powershell -NoProfile -ExecutionPolicy Bypass -File "%APP%\tools\shortcuts.ps1" -App "%APP%" 2>nul
if errorlevel 1 echo  [!] Shortcuts not created; start FinStruct with FinStruct.bat in this folder.
echo.
echo  Done. Open FinStruct from the Desktop, the Start menu or FinStruct.bat in this folder.
echo  To update later: extract the new version over this folder and run install.bat again (data stays).
choice /c YN /m "  Open FinStruct now"
if not errorlevel 2 start "" "%APP%\.venv\Scripts\pythonw.exe" "%APP%\desktop.py"
endlocal
exit /b 0

:pipfailed
rem The packages have no prebuilt files for this Python (usually a very new one): fall back once to the tested Python 3.12.
if not defined FALLBACK goto :usefallback
echo  [X] Package install failed - see the messages above ^(internet / proxy?^).
pause
exit /b 1

:loadfailed
if not defined FALLBACK goto :usefallback
echo  [X] FinStruct does not load. Run: "%VPY%" -c "import backend.main, webview" in this folder to see why.
pause
exit /b 1

:usefallback
set "FALLBACK=1"
echo.
echo  [i] This Python does not work with FinStruct's packages. Switching to Python 3.12...
if exist ".venv" rmdir /s /q ".venv"
if not exist "%P312%" call :installpy
if not exist "%P312%" goto :nopython
set "PYEXE=%P312%"
goto :venv

:findpy
rem Sets PYEXE to the first usable Python (3.10 or newer, any newer version allowed); stays empty when there is none.
set "PYEXE="
for %%V in (3.12 3.13 3.11 3.14 3.10 3.15 3.16) do if not defined PYEXE call :probe py -%%V
if not defined PYEXE call :probe py -3
if not defined PYEXE call :probe python
if not defined PYEXE call :probe python3
for %%V in (312 313 311 314 310 315 316) do if not defined PYEXE if exist "%LOCALAPPDATA%\Programs\Python\Python%%V\python.exe" call :probe "%LOCALAPPDATA%\Programs\Python\Python%%V\python.exe"
for %%V in (312 313 311 314 310) do if not defined PYEXE if exist "%ProgramFiles%\Python%%V\python.exe" call :probe "%ProgramFiles%\Python%%V\python.exe"
exit /b 0

:probe
%* -c "import sys; sys.exit(0 if sys.version_info[:2]>=(3,10) else 1)" >nul 2>nul
if errorlevel 1 exit /b 0
%* -c "import sys; print(sys.executable)" > "%TEMP%\finstruct_py.txt" 2>nul
if errorlevel 1 exit /b 0
set /p PYEXE=<"%TEMP%\finstruct_py.txt"
if not exist "%PYEXE%" set "PYEXE="
exit /b 0

:installpy
rem Per-user Python 3.12 from python.org (no administrator rights; adds itself to this user's PATH). winget is the second way.
if exist "%PYTMP%" del /q "%PYTMP%" >nul 2>nul
powershell -NoProfile -ExecutionPolicy Bypass -Command "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; try { Invoke-WebRequest -UseBasicParsing -Uri '%PYURL%' -OutFile '%PYTMP%' } catch { exit 1 }" >nul 2>nul
if exist "%PYTMP%" goto :runinstaller
where winget >nul 2>nul
if errorlevel 1 exit /b 0
winget install -e --id Python.Python.3.12 --scope user --silent --accept-package-agreements --accept-source-agreements
exit /b 0
:runinstaller
echo  Installing Python 3.12 ^(a minute or two, please wait^)...
"%PYTMP%" /quiet InstallAllUsers=0 PrependPath=1 Include_launcher=0 Include_test=0 Include_doc=0 Shortcuts=0
del /q "%PYTMP%" >nul 2>nul
exit /b 0

:nopython
echo.
echo  [X] Python could not be installed automatically ^(no internet, or the download is blocked^).
echo      Install Python 3.12 from https://www.python.org/downloads/ ^(tick "Add python.exe to PATH"^), then run install.bat again.
pause
exit /b 1
