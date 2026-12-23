# Выпускает новую версию: проверяет, собирает и ставит её тебе. Другу она уходит только с -ForFriend: тогда у него появляется «Доступно обновление».
# pwsh -File tools\release.ps1 [-Version 1.2.3] [-ForFriend]     без номера берётся следующий
param([string]$Version, [switch]$ForFriend)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
if (git status --porcelain) { throw 'Есть незаписанные правки: сначала git commit' }
$toml = [IO.File]::ReadAllText("$PWD\Cargo.toml")
$now = [version][regex]::Match($toml, '(?m)^version = "(.+?)"').Groups[1].Value
# после 1.0.9 идёт 1.1.0, после 1.9.9 идёт 2.0.0
if (-not $Version) { $n = $now.Major * 100 + $now.Minor * 10 + [Math]::Min($now.Build, 9) + 1; $Version = "$([Math]::Floor($n / 100)).$([Math]::Floor($n / 10) % 10).$($n % 10)" }
$last = Get-ChildItem share\Rustify-*.*.*.exe -ErrorAction SilentlyContinue | ForEach-Object { [version]($_.BaseName -replace 'Rustify-') } | Sort-Object | Select-Object -Last 1
if ($last -and [version]$Version -le $last) { throw "Версия $Version не новее уже выложенной $last" }
[IO.File]::WriteAllText("$PWD\Cargo.toml", ([regex]'(?m)^version = ".+?"').Replace($toml, "version = `"$Version`"", 1))
$done = $false
try {
    cargo test --profile quick; if ($LASTEXITCODE) { throw 'Тесты не прошли' }
    cargo build --release; if ($LASTEXITCODE) { throw 'Не собралось' }
    $program = Get-Item target\release\rustify.exe
    if ($program.VersionInfo.ProductVersion -notlike "$Version*") { throw "В программе другая версия: $($program.VersionInfo.ProductVersion)" }
    $done = $true
} finally { if (-not $done) { [IO.File]::WriteAllText("$PWD\Cargo.toml", $toml); cargo metadata --format-version 1 --offline *> $null } }
New-Item -ItemType Directory -Force share | Out-Null
if (-not $ForFriend) { Set-Content share\hold 'Пока этот файл здесь, другу ничего не отдаётся. Снимает его: pwsh -File tools\release.ps1 -ForFriend' }
Copy-Item $program share\part -Force
Copy-Item $program share\Rustify-Setup.exe -Force
Move-Item share\part "share\Rustify-$Version.exe"
Get-ChildItem share\Rustify-*.*.*.exe | Sort-Object { [version]($_.BaseName -replace 'Rustify-') } | Select-Object -SkipLast 3 | Remove-Item
if (git status --porcelain) { git commit -qam "Версия $Version" -m 'Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>' }
# и свой клиент: работающую программу можно только переименовать, новая откроется при следующем запуске
Remove-Item Rustify.old.exe -ErrorAction SilentlyContinue
if (Test-Path Rustify.exe) { Rename-Item Rustify.exe Rustify.old.exe }
Copy-Item $program Rustify.exe
if ($ForFriend) { Remove-Item share\hold -ErrorAction SilentlyContinue; "Версия $Version выложена, друг получит её сам, пока у тебя открыт Rustify. Файл для установки: $PWD\share\Rustify-Setup.exe" }
else { "Версия $Version стоит у тебя, другу она не отправляется" }
