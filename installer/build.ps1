# Builds dist\Dockit-setup-<version>.exe. Needs Rust, Node.js, NSIS and the Android platform tools.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
function Find-Tool($name, $places) {
    $found = @((Get-Command $name -ErrorAction SilentlyContinue).Source) + $places | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $found) { throw "$name was not found" }
    $found
}
$nsis = Find-Tool 'makensis.exe' @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:LOCALAPPDATA\tauri\NSIS-3.13\makensis.exe")
$adb = Split-Path (Find-Tool 'adb.exe' @("$env:ANDROID_HOME\platform-tools\adb.exe", "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe"))
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value

# The window first, because the program carries it inside.
npm --prefix web ci
if ($LASTEXITCODE) { throw 'The window packages could not be installed' }
npm --prefix web run build
if ($LASTEXITCODE) { throw 'The window could not be built' }

# Puts the C runtime inside the program, because a fresh Windows does not have it.
# The second flag keeps your user name out of the paths that Rust writes into the program.
# The project folder itself still shows, so build a public release through a drive letter (subst).
$env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=~") -join [char]0x1f
cargo build --release --locked --target x86_64-pc-windows-msvc
if ($LASTEXITCODE) { throw 'The build failed' }
$null = New-Item -ItemType Directory -Force dist
$out = "$PWD\dist\Dockit-setup-$version.exe"
& $nsis /V2 /WX "/DVERSION=$version" "/DOUT=$out" "/DEXE=$PWD\target\x86_64-pc-windows-msvc\release\dockit.exe" "/DADB=$adb" installer\dockit.nsi
if ($LASTEXITCODE) { throw 'The installer could not be made' }
$out
