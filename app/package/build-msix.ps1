# Builds ClickConvert.msix (app + menu DLL + ffmpeg). No admin needed. Install with install.ps1 (admin).
#   powershell -NoProfile -ExecutionPolicy Bypass -File app\package\build-msix.ps1 [-SkipBuild]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$app = Split-Path $PSScriptRoot -Parent
$cacheRoot = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets'
$appTarget = Join-Path $cacheRoot 'app'
$menuTarget = Join-Path $cacheRoot 'menu'
$out = Join-Path $env:TEMP 'clickconvert-msix'                    # %TEMP%: the deployment service could not read it from %LOCALAPPDATA%\<app>
$work = Join-Path $out 'pkg'
$msix = Join-Path $out 'ClickConvert.msix'

if (-not $SkipBuild) {
    Push-Location $app
    try {
        $env:CARGO_TARGET_DIR = $appTarget
        npx tauri build --no-bundle
        if ($LASTEXITCODE -ne 0) { throw 'tauri build failed' }
        $env:CARGO_TARGET_DIR = $menuTarget
        cargo build --release --manifest-path (Join-Path $app 'menu\Cargo.toml')
        if ($LASTEXITCODE -ne 0) { throw 'menu dll build failed' }
    } finally { Pop-Location }
}

$ffmpeg = (Get-Command ffmpeg -ErrorAction Stop).Source   # Packaging copies this external binary; see THIRD_PARTY_NOTICES.md.
$makeappx = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter makeappx.exe |
    Where-Object FullName -match '\\x64\\' | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName

Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $work 'Assets') | Out-Null
Copy-Item "$appTarget/release/clickconvert.exe", "$menuTarget/release/clickconvert_menu.dll", $ffmpeg $work
Copy-Item (Join-Path $PSScriptRoot 'AppxManifest.xml') $work
$icons = Join-Path $app 'src-tauri\icons'
Copy-Item "$icons\StoreLogo.png", "$icons\Square150x150Logo.png", "$icons\Square44x44Logo.png" (Join-Path $work 'Assets')

& $makeappx pack /d $work /p $msix /nv /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'makeappx failed' }
Get-Item $msix | Select-Object FullName, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } }
