# Removes ClickConvert (needs admin, it was installed for all users). Converted files are never touched.
Get-Process clickconvert -ErrorAction SilentlyContinue | Stop-Process -Force
Get-AppxPackage -AllUsers -Name 'ClickConvert' | Remove-AppxPackage -AllUsers
