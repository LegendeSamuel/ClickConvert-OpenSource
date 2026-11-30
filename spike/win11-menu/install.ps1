# Builds the spike, packs a full MSIX (DLL inside) and registers it unsigned.
# No certificate, no Developer Mode - but an unsigned package with executable content must be installed
# for all users, so this needs admin (one UAC prompt). Undo: .\uninstall.ps1
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$log = Join-Path $env:TEMP 'rc-menu-spike-install.log'
# Role enum, not the group name: on German Windows the group is "Administratoren", which made the old check
# always false and the script relaunch itself forever.
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    if ($args -contains '-elevated') { throw 'Still not admin after elevation - aborting instead of looping.' }
    $p = Start-Process powershell -Verb RunAs -Wait -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-elevated'
    Get-Content $log -ErrorAction SilentlyContinue
    exit $p.ExitCode
}
Start-Transcript -Path $log -Force | Out-Null
$target = Join-Path (Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets') 'menu-spike'
# Build dir under %TEMP%: the deployment service failed with 0x80070003 for the same msix under %LOCALAPPDATA%\RingConvertSpike.
$out = Join-Path $env:TEMP 'rc-menu-spike'
$work = Join-Path $out 'pkg'
$msix = Join-Path $out 'menu-spike.msix'
$makeappx = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter makeappx.exe |
    Where-Object FullName -match '\\x64\\' | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName

$env:CARGO_TARGET_DIR = $target
cargo build --release --manifest-path (Join-Path $here 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

# Explorer keeps the old DLL loaded in a dllhost surrogate; release it before re-registering.
Get-AppxPackage -Name 'RingConvert.MenuSpike' | Remove-AppxPackage
Get-Process dllhost -ErrorAction SilentlyContinue | Where-Object { $_.Modules.ModuleName -contains 'ringconvert_menu.dll' } | Stop-Process -Force

Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
Copy-Item "$target/release/ringconvert_menu.dll", "$target/release/spike_host.exe" $work
Copy-Item (Join-Path $here 'package\AppxManifest.xml') $work
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap 150, 150
$g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::FromArgb(0, 120, 212)); $g.Dispose()
$bmp.Save((Join-Path $work 'logo.png'), [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()

& $makeappx pack /d $work /p $msix /nv /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'makeappx failed' }

try {
    Add-AppxPackage -Path $msix -AllowUnsigned -ForceTargetApplicationShutdown
    Get-AppxPackage -Name 'RingConvert.MenuSpike' | Select-Object Name, Version, InstallLocation, Status | Format-List
} catch {
    Write-Output "INSTALL FAILED: $($_.Exception.Message)"
    Stop-Transcript | Out-Null
    exit 1
}
Stop-Transcript | Out-Null
