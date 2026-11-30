@echo off
setlocal
if "%~1"=="" goto usage
if /I "%~1"=="local" goto local
if /I "%~1"=="help" goto usage

set "TAG=%~1"
if /I not "%TAG:~0,1%"=="v" set "TAG=v%TAG%"

git rev-parse --is-inside-work-tree >nul 2>nul
if errorlevel 1 (
  echo This folder is not a git repository. Run the setup steps in RELEASING.md first.
  exit /b 1
)

for /f "delims=" %%i in ('git status --porcelain') do (
  echo Working tree is not clean. Commit or stash changes before tagging.
  exit /b 1
)

git tag -a "%TAG%" -m "roulette-gif %TAG%"
if errorlevel 1 exit /b 1

echo Pushing %TAG% to origin...
git push origin "%TAG%"
if errorlevel 1 (
  echo Tag created locally but push failed. Fix the remote, then run: git push origin %TAG%
  exit /b 1
)

echo.
echo Pushed %TAG%. GitHub Actions will build Linux, Windows and macOS binaries.
echo Open the repository's Releases page when the workflow finishes.
goto :eof

:local
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\build-release.ps1"
exit /b %errorlevel%

:usage
echo Usage:
echo   release.bat local          Build the Windows release in dist\
echo   release.bat v0.1.0         Tag and push; GitHub Actions builds every platform
echo.
echo For macOS/Linux local builds, run: bash scripts/build-release.sh
exit /b 1
