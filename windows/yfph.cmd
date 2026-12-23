@echo off
rem yfph for a terminal. Alone it opens the app.
if "%~1"=="" (start "" "%~dp0..\yfph.exe") else ("%~dp0..\yfph-engine.exe" %*)
