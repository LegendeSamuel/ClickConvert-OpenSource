# Installs %TEMP%\clickconvert-msix\ClickConvert.msix (from build-msix.ps1). Unsigned packages with executables
# must be installed for all users, so this needs an administrator PowerShell. Undo: uninstall.ps1 (admin).
$ErrorActionPreference = 'Stop'
# Role enum, not the group name: on German Windows the group is "Administratoren".
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) { throw 'Bitte in einer PowerShell "Als Administrator ausführen" starten.' }

$msix = Join-Path $env:TEMP 'clickconvert-msix\ClickConvert.msix'
if (-not (Test-Path $msix)) { throw "Nicht gefunden: $msix (erst build-msix.ps1 ausführen)" }

# Older packages (spike, pre-rename "RingConvert") would add a second "Konvertieren…"; a dev build would hold the pipe.
foreach ($old in 'RingConvert.MenuSpike', 'RingConvert') {
    Get-AppxPackage -AllUsers -Name $old | Remove-AppxPackage -AllUsers
}
Get-Process clickconvert, ringconvert -ErrorAction SilentlyContinue | Stop-Process -Force

Add-AppxPackage -Path $msix -AllowUnsigned -ForceTargetApplicationShutdown
$pkg = Get-AppxPackage -Name 'ClickConvert'
$pkg | Select-Object Name, Version, Status, InstallLocation | Format-List
# Start the tray app now; afterwards the package's startup task starts it at sign-in.
Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!ClickConvert"
