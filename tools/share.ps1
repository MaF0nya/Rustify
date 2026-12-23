# Включает раздачу обновлений на этом компьютере: сейчас и вместе с Windows. Запускать из своего терминала, не из приложения Claude.
# pwsh -File tools\share.ps1 [-Off]
param([switch]$Off)
$folder = "$(Split-Path $PSScriptRoot)\share"
$program = "$folder\rustify-share.exe"
$ErrorActionPreference = 'Stop'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
Get-Process rustify-share -ErrorAction SilentlyContinue | Where-Object Path -eq $program | Stop-Process -Force -PassThru | Wait-Process
Remove-ItemProperty $run 'Rustify share' -ErrorAction SilentlyContinue
if ($Off) { 'Раздача выключена'; return }
New-Item -ItemType Directory -Force $folder | Out-Null
$built = "$(Split-Path $PSScriptRoot)\target\release\rustify.exe"
if (Test-Path $built) { Copy-Item $built $program -Force }
Set-ItemProperty $run 'Rustify share' "`"$program`" --share"
# через WMI, чтобы раздача не закрылась вместе с терминалом
$start = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$program`" --share"; CurrentDirectory = $folder }
if ($start.ReturnValue) { throw "Раздача не запустилась: $($start.ReturnValue)" }
'Раздача включена'
