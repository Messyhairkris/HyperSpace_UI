@echo off
rem Brings HyperSpace up to date and opens it: double-click this. It fetches the newest build from GitHub, keeps
rem the version before, and puts HyperSpace in the Start menu.
rem   "Update HyperSpace.cmd" -Back     go back to the version before
rem To build from the code in this folder instead: "Rebuild HyperSpace.cmd".
title Update HyperSpace
rem Started from a newer PowerShell, Windows' own would look for its commands in the wrong place.
set "PSModulePath="
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\update.ps1" %*
if errorlevel 1 pause
