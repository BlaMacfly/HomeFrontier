@echo off
setlocal
set "SCRIPT_DIR=%~dp0"
set "PYTHON=%SCRIPT_DIR%..\traduire-quetes\.venv\Scripts\python.exe"
if not exist "%PYTHON%" (
  echo Environnement Python absent. Lancez d'abord Tools\traduire-quetes\Installer.cmd.
  exit /b 1
)
"%PYTHON%" "%SCRIPT_DIR%traduire_client.py" %*
exit /b %errorlevel%
