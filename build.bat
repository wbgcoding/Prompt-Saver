@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

rem Product identity. Keep in step with src-tauri/src/brand.rs.
set "APP_NAME=Prompt Saver"
set "APP_SLUG=prompt-saver"

title %APP_NAME% - Build

rem A double-clicked run (cmd /c, no automation flag) gets a small window that
rem stays open on an error and closes itself shortly after a success.
set "INTERACTIVE="
if not defined PS_NONINTERACTIVE if not defined NOPAUSE (
    set "CMDLINE_SEEN=!CMDCMDLINE!"
    if /i not "!CMDLINE_SEEN:/c=!"=="!CMDLINE_SEEN!" set "INTERACTIVE=1"
)
if defined INTERACTIVE mode con cols=100 lines=25

echo ============================================
echo  %APP_NAME% - Build (installer + portable)
echo ============================================
echo.

rem Make sure cargo (Rust) is on PATH for this session.
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

rem The resource compiler step reads RC as the path to rc.exe. A calling script that uses RC
rem for its own exit code would break the build, so a value that is no file is dropped.
if defined RC if not exist "%RC%" set "RC="

rem A previous build may have left a deferred swap behind (see the dist\ copy
rem step below) because %APP_NAME%.exe was running at the time. Try the swap
rem again now, before spending time on a new build; if it is still running,
rem this is a silent no-op and the leftover file waits for the next attempt.
if exist "%~dp0dist\%APP_NAME%.new.exe" (
    move /y "%~dp0dist\%APP_NAME%.new.exe" "%~dp0dist\%APP_NAME%.exe" >nul 2>nul
)

rem === build freshness: check ===
set "BS=%~dp0tools\build-stamp.ps1"
set "BSKEY=exe"
set "BSEXTRA="
set "BSFRESH="
set "BSFORCE="
if "%FORCE%"=="1" set "BSFORCE=1"
for %%A in (%*) do if /i "%%~A"=="--force" set "BSFORCE=1"
if defined BSFORCE goto :bs_start
if not exist "%BS%" goto :bs_start
for /f "usebackq delims=" %%A in (`powershell -NoProfile -ExecutionPolicy RemoteSigned -File "%BS%" -Check -Project "%~dp0." -Key "%BSKEY%" -Extra "%BSEXTRA%"`) do if not defined BSFRESH set "BSFRESH=%%A"
if defined BSFRESH goto :bs_uptodate
:bs_start

rem A dev instance launched straight from this repo's own target\release locks
rem that exact exe file. Cargo can usually relink a running exe, but the NSIS
rem bundler copying that same file a moment later sometimes cannot (os error 32),
rem and by then the build has already burned its ~90 s compile time. Measured
rem 05.09.: an instance running from dist\ or from an installed copy does NOT
rem reproduce this (a full build completed with one of those running); only a
rem process executing from inside this repo's own target\release can, so that
rem is the one case worth catching early.
for /f "delims=" %%P in ('powershell -NoProfile -Command "(Get-Process -Name '%APP_SLUG%' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith(([Environment]::CurrentDirectory + '\src-tauri\target\release\'), 'OrdinalIgnoreCase') } | Select-Object -First 1 -ExpandProperty Path)"') do set "DEV_INSTANCE=%%P"
if defined DEV_INSTANCE (
    echo [ERROR] %APP_NAME% is running straight from this repo's own build output:
    echo [ERROR]   !DEV_INSTANCE!
    echo [ERROR] Close it first, then build again - a build cannot replace an exe
    echo [ERROR] while it is executing from that exact path.
    goto :fail
)

where npm >nul 2>nul
if errorlevel 1 (
    echo [ERROR] npm not found. Install Node.js first: https://nodejs.org
    goto :fail
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERROR] cargo not found. Install Rust first: https://rustup.rs
    goto :fail
)

rem The speech engine's bindings are built with libclang. LIBCLANG_PATH names the folder holding
rem libclang.dll; when it is unset, a copy in the project's own .tools folder is used if it is there.
if not defined LIBCLANG_PATH if exist "%~dp0.tools\libclang\bin\libclang.dll" set "LIBCLANG_PATH=%~dp0.tools\libclang\bin"
if not defined LIBCLANG_PATH (
    echo [ERROR] LIBCLANG_PATH is not set. Point it at the folder containing libclang.dll
    echo [ERROR] ^(an LLVM bin folder or a libclang wheel's native folder^) and build again.
    goto :fail
)
if not exist "%LIBCLANG_PATH%\libclang.dll" (
    echo [ERROR] LIBCLANG_PATH is set to "%LIBCLANG_PATH%" but libclang.dll is not there.
    goto :fail
)

rem The default speech engine build also compiles the Vulkan backend: it needs the Vulkan SDK
rem (VULKAN_SDK set to its root) with the glslc shader compiler in its Bin folder.
if not defined VULKAN_SDK (
    echo [ERROR] VULKAN_SDK is not set. Install the Vulkan SDK and set VULKAN_SDK to its root;
    echo [ERROR] see docs\building.md.
    goto :fail
)
if not exist "%VULKAN_SDK%\Bin\glslc.exe" (
    echo [ERROR] VULKAN_SDK is set to "!VULKAN_SDK!" but Bin\glslc.exe is not there;
    echo [ERROR] see docs\building.md.
    goto :fail
)

if not exist "node_modules\" (
    echo [INFO] node_modules missing - running npm install...
    call npm install
    if errorlevel 1 goto :fail
)

echo [INFO] Regenerating app icons from ui\assets\icon.svg...
rem NOTE: "--" is required, otherwise npm swallows the path argument and
rem tauri icon silently falls back to ./app-icon.png (old exe icon kept).
call npm run tauri -- icon ui/assets/icon.svg >nul 2>nul
if errorlevel 1 echo [WARN] Icon generation failed - exe keeps the previous icon.
if not exist "src-tauri\icons\icon.ico" echo [WARN] icons\icon.ico missing!
rem Windows-only project: drop generated mobile/macOS/Store icon sets right away.
if exist "src-tauri\icons\android" rmdir /s /q "src-tauri\icons\android"
if exist "src-tauri\icons\ios" rmdir /s /q "src-tauri\icons\ios"
if exist "src-tauri\icons\icon.icns" del /q "src-tauri\icons\icon.icns"
del /q "src-tauri\icons\Square*.png" 2>nul
del /q "src-tauri\icons\128x128?2x.png" 2>nul
del /q "src-tauri\icons\StoreLogo.png" 2>nul
del /q "src-tauri\icons\64x64.png" 2>nul

rem Installer icon = app logo + a small "install" badge (icons\installer-icon.ico).
echo [INFO] Regenerating installer icon...
call npm run tauri -- icon ui/assets/installer-icon.svg -o "%TEMP%\ps-instico" >nul 2>nul
if exist "%TEMP%\ps-instico\icon.ico" copy /y "%TEMP%\ps-instico\icon.ico" "src-tauri\icons\installer-icon.ico" >nul
if exist "%TEMP%\ps-instico" rmdir /s /q "%TEMP%\ps-instico"

echo [INFO] Building release exe + installer ^(this can take a few minutes^)...
echo.
rem Panic locations from the dependencies survive "strip" as string literals, which
rem would put the build machine's account name (%%USERPROFILE%%\.cargo\registry\...)
rem into a public download. Remap them to a neutral prefix. Changing RUSTFLAGS
rem invalidates the dependency cache, so the first build after this is a full one.
rem rustc splits RUSTFLAGS on spaces, so a raw profile path containing one breaks the
rem flag outright. Resolve the short (8.3) form first - it never contains a space -
rem and point CARGO_HOME at that same short alias (the identical on-disk folder, just
rem a different name for it) so the paths cargo/rustc actually embed match what
rem RUSTFLAGS remaps, instead of the remap silently not matching anything while the
rem long, space-containing path still ends up in the public exe.
for %%I in ("%USERPROFILE%") do set "USERPROFILE_SHORT=%%~sI"
set "CARGO_REG=%USERPROFILE_SHORT%\.cargo\registry"
echo %CARGO_REG%| "%SystemRoot%\System32\find.exe" " " >nul
if not errorlevel 1 (
    echo [ERROR] Build machine user path still contains a space even in short ^(8.3^) form.
    echo [ERROR] Refusing to build a public release that would embed it - move the build
    echo [ERROR] environment to a path without spaces, or enable 8.3 name generation
    echo [ERROR] ^(fsutil 8dot3name^) for this volume.
    goto :fail
)
set "CARGO_HOME=%USERPROFILE_SHORT%\.cargo"
rem The C++ runtime is linked in statically (Rust, the C code and whisper.cpp alike), so the exe
rem starts on a Windows without the Visual C++ redistributable: no MSVCP140.dll, VCRUNTIME140.dll
rem or UCRT imports. whisper.cpp is built by CMake, which takes the runtime from the variable.
set "RUSTFLAGS=--remap-path-prefix=%CARGO_REG%=cargo -C target-feature=+crt-static"
set "CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded"
rem The C/C++ code compiled in (whisper.cpp) bakes its source paths into assert messages,
rem and the remap above never reaches the MSVC compiler. /d1trimfile cuts the folder above
rem the project from those paths. The flags are split on spaces, so it is skipped when
rem that folder has one.
for %%I in ("%~dp0..") do set "BUILD_PARENT=%%~fI\"
echo %BUILD_PARENT%| "%SystemRoot%\System32\find.exe" " " >nul
if errorlevel 1 (
    set "CFLAGS=/d1trimfile:%BUILD_PARENT%"
    set "CXXFLAGS=/d1trimfile:%BUILD_PARENT%"
) else (
    echo [WARN] The folder above the project has a space; C/C++ source paths stay in the exe.
)
rem Full bundle: produces BOTH the portable exe (target\release\<slug>.exe)
rem AND the NSIS installer (target\release\bundle\nsis). Never pass --no-bundle
rem here or the installer is skipped (that was the "no installer created" bug).
rem Taken before the compile, so an edit made while it runs does not count as built.
set "BSPRINT="
if exist "%BS%" for /f "usebackq delims=" %%A in (`powershell -NoProfile -ExecutionPolicy RemoteSigned -File "%BS%" -Fingerprint -Project "%~dp0." -Key "%BSKEY%" -Extra "%BSEXTRA%"`) do set "BSPRINT=%%A"
call npm run build
if errorlevel 1 (
    rem Measured 05.09.: neither a running instance nor the single-instance
    rem guard reproduces the historical "os error 32" bundling failure - a
    rem full build completed with the app running throughout. The remaining
    rem candidate is a transient lock on the NSIS staging folder (antivirus or
    rem an indexer scanning the freshly linked exe), which clears itself
    rem within seconds. One retry after wiping that staging folder covers it
    rem without silently swallowing a real, repeatable failure.
    echo [WARN] Build failed - clearing the NSIS staging folder and retrying once, in case a background scanner briefly locked a file in it...
    if exist "%~dp0src-tauri\target\release\bundle\nsis" rmdir /s /q "%~dp0src-tauri\target\release\bundle\nsis"
    call npm run build
    if errorlevel 1 goto :fail
)

set "EXE=%~dp0src-tauri\target\release\%APP_SLUG%.exe"
if not exist "%EXE%" (
    echo [ERROR] Build finished but exe not found: !EXE!
    goto :fail
)

rem Locate the freshly built NSIS installer (newest *-setup.exe).
set "INSTALLER="
for /f "delims=" %%F in ('dir /b /a-d /o-d "%~dp0src-tauri\target\release\bundle\nsis\*-setup.exe" 2^>nul') do (
    if not defined INSTALLER set "INSTALLER=%~dp0src-tauri\target\release\bundle\nsis\%%F"
)

rem Collect both artifacts in dist\ for convenience (clean, predictable names).
set "DIST=%~dp0dist"
if not exist "%DIST%" mkdir "%DIST%"
rem The portable exe in dist\ may itself be the copy that is running. Copying
rem straight onto a running exe can fail, so land the new build under a
rem temporary name first and only then try to swap it onto the final name -
rem a locked destination then leaves a clearly-named ".new.exe" behind instead
rem of failing the whole build.
set "STAGE_FAILED="
copy /y "%EXE%" "%DIST%\%APP_NAME%.new.exe" >nul
if errorlevel 1 (
    echo [WARN] Could not stage the portable exe in dist - disk or permissions problem, leaving the old one in place.
    set "STAGE_FAILED=1"
) else (
    move /y "%DIST%\%APP_NAME%.new.exe" "%DIST%\%APP_NAME%.exe" >nul 2>nul
    if errorlevel 1 (
        echo [INFO] %APP_NAME%.exe is running. The new build is next to it as %APP_NAME%.new.exe and will be swapped in on the next build.
    )
)
rem The installer is copied into dist\ first and both sidecars are made from that copy, so the
rem hash and signature always describe the exact file that gets uploaded. Sidecars left by an
rem earlier build of the same version are removed first: a failed step then leaves none behind
rem instead of an old one that no longer matches.
rem The dist name is "Prompt-Saver-Setup-<version>.exe" (no arch suffix); the version comes from package.json.
set "DIST_SETUP="
set "APP_VERSION="
for /f "usebackq delims=" %%V in (`node -p "require('./package.json').version"`) do set "APP_VERSION=%%V"
if defined INSTALLER if not defined APP_VERSION echo [WARN] Could not read the version from package.json - the installer is not copied into dist.
if defined INSTALLER if defined APP_VERSION set "DIST_SETUP=%DIST%\Prompt-Saver-Setup-!APP_VERSION!.exe"
if defined DIST_SETUP (
    del /q "!DIST_SETUP!.sha256" "!DIST_SETUP!.sig" 2>nul
    copy /y "%INSTALLER%" "!DIST_SETUP!" >nul
    if errorlevel 1 (
        echo [WARN] Could not copy the installer into dist. No hash or signature was made for it.
        set "DIST_SETUP="
    )
)
rem SHA-256 sidecar for the installer (the auto-updater verifies "<installer>.sha256"
rem before running the download). Upload it alongside the installer on the GitHub release.
if defined DIST_SETUP (
    powershell -NoProfile -Command "$h=(Get-FileHash -Algorithm SHA256 -LiteralPath $env:DIST_SETUP).Hash.ToLower(); [IO.File]::WriteAllText($env:DIST_SETUP + '.sha256', $h)"
    if errorlevel 1 echo [WARN] Checksum not written - the installer cannot be published as an update.
)
rem Signature sidecar: the updater also needs "<installer>.sig", made with the signing key
rem outside the repo (tools\sign_update.js). Without the key the build still finishes, but
rem that installer cannot be published as an update.
if defined DIST_SETUP (
    node "%~dp0tools\sign_update.js" sign "%DIST_SETUP%"
    if errorlevel 1 echo [WARN] Installer not signed - it cannot be published as an update.
)

rem === build freshness: save (skipped while the new exe is still waiting for its swap) ===
if exist "%DIST%\%APP_NAME%.new.exe" goto :bs_nosave
rem Nor after a failed copy: the older build left in dist would then count as current.
if defined STAGE_FAILED goto :bs_nosave
if not defined DIST_SETUP goto :bs_nosave
set "BSART=dist\%APP_NAME%.exe"
set "BSSETUP="
if defined DIST_SETUP for %%I in ("!DIST_SETUP!") do set "BSSETUP=dist\%%~nxI"
if defined BSSETUP set "BSART=!BSART!,!BSSETUP!"
rem No stamp while the installer lacks its hash or signature (for example the signing key was
rem missing), otherwise a later run with the key would report "up to date" and never sign it.
if defined BSSETUP if not exist "!DIST_SETUP!.sha256" goto :bs_nosave
if defined BSSETUP if not exist "!DIST_SETUP!.sig" goto :bs_nosave
if defined BSSETUP set "BSART=!BSART!,!BSSETUP!.sha256,!BSSETUP!.sig"
if exist "%BS%" powershell -NoProfile -ExecutionPolicy RemoteSigned -File "%BS%" -Save -Project "%~dp0." -Key "%BSKEY%" -Extra "%BSEXTRA%" -Expect "%BSPRINT%" -Artifact "!BSART!" >nul 2>&1
:bs_nosave

rem A copy that never reached dist fails the build: a caller would take the older file left there.
if defined STAGE_FAILED goto :fail
if defined INSTALLER if not defined DIST_SETUP goto :fail

echo.
echo ============================================
echo  DONE
echo  Portable : !DIST!\%APP_NAME%.exe
if defined DIST_SETUP (
    echo  Installer: !DIST_SETUP!
) else (
    echo  [WARN] Installer not found - the bundle step may have failed.
)
echo ============================================
echo.
rem Automation / piped runs set PS_NONINTERACTIVE=1 to skip every interactive wait
rem (choice/timeout hang when there is no console attached).
if not defined INTERACTIVE exit /b 0
rem Offer to open the output folder; with no answer the window closes after 10 s.
choice /c YN /t 10 /d N /m "Open output folder (closes automatically in 10 seconds)"
if errorlevel 2 exit /b 0
explorer "%DIST%"
exit /b 0

:fail
echo.
echo Build FAILED. Check the messages above.
if not defined INTERACTIVE exit /b 1
pause
exit /b 1

:bs_uptodate
for %%F in ("%BSFRESH%") do echo Build is up to date (last build %%~tF), nothing to do: %%~fF
if defined INTERACTIVE "%SystemRoot%\System32\timeout.exe" /t 10
exit /b 0
