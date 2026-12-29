@echo off
rem Starts the HyperSpace editor. Double-click it, or drag a .stack file onto it to open that stack.
rem The first start after the code changed rebuilds the editor first (a few minutes);
rem after that it opens in seconds. This window stays open while the editor runs.
cd /d "%~dp0"
echo Starting HyperSpace (building first if the code changed)...
cargo run -q -p hyperspace-desktop -- %*
if errorlevel 1 (
  echo.
  echo HyperSpace stopped with an error; the message is above.
  pause
)
