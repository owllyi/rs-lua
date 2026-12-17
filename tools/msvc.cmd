@echo off
setlocal
cd /d "%~dp0.." || exit /b 1
for /f "tokens=*" %%i in ('"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath') do set "VSROOT=%%i"
if not defined VSROOT exit /b 1
call "%VSROOT%\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
if /i "%~1"=="compare" goto compare
call :mode rust || exit /b 1
call :mode c --no-default-features --features c-api || exit /b 1
call :mode full --features full || exit /b 1
exit /b 0

:compare
if not exist "%LUA_SRC%\lua.lib" (
    echo Set LUA_SRC to the official Lua 5.5.1 src directory with lua.lib and luac.exe
    exit /b 1
)
set "OUT=target\msvc"
cl /nologo /MD /O2 /c /I"%LUA_SRC%" tools\msvc_host.c /Fo%OUT%\host.obj || exit /b 1
link /nologo %OUT%\host.obj "%LUA_SRC%\lua.lib" /out:%OUT%\official.exe || exit /b 1
for %%m in (c full) do (
    link /nologo %OUT%\host.obj %OUT%\%%m\release\rs_lua.lib legacy_stdio_definitions.lib kernel32.lib userenv.lib ntdll.lib ws2_32.lib bcrypt.lib advapi32.lib dbghelp.lib synchronization.lib /out:%OUT%\%%m.exe || exit /b 1
)
rustc --edition=2024 -O -C panic=abort -C lto=thin --extern rs_lua=%OUT%\rust\release\librs_lua.rlib tools\msvc_host.rs -o %OUT%\rust.exe || exit /b 1
python tools\msvc_compare.py
exit /b %errorlevel%

:mode
set "CARGO_TARGET_DIR=%CD%\target\msvc\%1"
cargo build --release --locked %2 %3 %4 || exit /b 1
cargo test --locked --workspace --quiet %2 %3 %4 || exit /b 1
if not "%1"=="c" if defined LUA_SRC (
    cargo test --locked %2 %3 %4 --test native_bytecode official_binary_exchange -- --ignored || exit /b 1
)
if not "%1"=="rust" "%CARGO_TARGET_DIR%\release\lua.exe" -E -e "assert(load('return 21*2')()==42); print(_VERSION)" || exit /b 1
exit /b 0
