# Removes the spike package and its build/log folders. Selected files are never touched.
Get-AppxPackage -AllUsers -Name 'RingConvert.MenuSpike' | Remove-AppxPackage -AllUsers   # needs admin (installed for all users)
Get-Process dllhost -ErrorAction SilentlyContinue | Where-Object { $_.Modules.ModuleName -contains 'ringconvert_menu.dll' } | Stop-Process -Force
Remove-Item (Join-Path $env:TEMP 'rc-menu-spike'), (Join-Path $env:LOCALAPPDATA 'RingConvertSpike') -Recurse -Force -ErrorAction SilentlyContinue
