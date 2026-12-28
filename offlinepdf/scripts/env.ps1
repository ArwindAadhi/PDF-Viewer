# Dot-source this in PowerShell: . .\scripts\env.ps1
# Keeps caches, builds and temp files on D: for this process only.
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$env:CARGO_HOME = "$root\.dev\cargo"; $env:CARGO_TARGET_DIR = "$root\.dev\target"
$env:npm_config_cache = "$root\.dev\npm-cache"; $env:TMP = "$root\.dev\tmp"; $env:TEMP = $env:TMP
$env:PDFIUM_DLL = "$root\offlinepdf\src-tauri\native\pdfium.dll"
New-Item -ItemType Directory -Force $env:CARGO_HOME, $env:TMP | Out-Null
