@echo off
rem Opens FinStruct (desktop window). The first time, it runs install.bat to set up this folder.
cd /d "%~dp0"
if not exist ".venv\Scripts\pythonw.exe" ( call "%~dp0install.bat" & exit /b )
if not exist ".venv\finstruct_requirements.ok" ( call "%~dp0install.bat" & exit /b )
fc /b "requirements.txt" ".venv\finstruct_requirements.ok" >nul 2>nul || ( call "%~dp0install.bat" & exit /b )
start "" ".venv\Scripts\pythonw.exe" "%~dp0desktop.py"
