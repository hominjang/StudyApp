@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Window\scripts\release.ps1" %*
set "STUDYAPP_RELEASE_EXIT=%ERRORLEVEL%"
if not "%STUDYAPP_RELEASE_EXIT%"=="0" echo Release failed. Read the message above.
pause
exit /b %STUDYAPP_RELEASE_EXIT%
