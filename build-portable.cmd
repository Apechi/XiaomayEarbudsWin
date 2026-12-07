@echo off
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
call npm.cmd run tauri build -- --no-bundle
if errorlevel 1 exit /b 1

set OUT=dist-portable\XiaomiEarbuds
if not exist "%OUT%\resources\ir" mkdir "%OUT%\resources\ir"
if not exist "%OUT%\resources\models" mkdir "%OUT%\resources\models"
copy /y "src-tauri\target\release\app.exe" "%OUT%\XiaomiEarbuds.exe" >nul
copy /y "src-tauri\resources\ir\*.wav" "%OUT%\resources\ir\" >nul
if exist "src-tauri\resources\models\*.*" copy /y "src-tauri\resources\models\*.*" "%OUT%\resources\models\" >nul
echo.
echo Portable build ready at: %CD%\%OUT%\XiaomiEarbuds.exe
