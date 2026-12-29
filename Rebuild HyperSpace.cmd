@echo off
rem Builds HyperSpace from the code in this folder and puts it in place: double-click this after changing the
rem code. It builds only what changed. To fetch the newest finished one instead: "Update HyperSpace.cmd".
rem   "Rebuild HyperSpace.cmd" -Small    also the small player, for programs you give away (much slower)
title Rebuild HyperSpace
rem Started from a newer PowerShell, Windows' own would look for its commands in the wrong place.
set "PSModulePath="
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\update.ps1" -Build %*
if errorlevel 1 pause
