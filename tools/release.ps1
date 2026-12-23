# Выпускает новую версию: проверяет, собирает и кладёт её в папку share. Оттуда её берёт раздача, и у друга появляется «Доступно обновление».
# pwsh -File tools\release.ps1 [-Version 1.2.3]     без номера последняя цифра растёт на единицу
param([string]$Version)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
if (git status --porcelain) { throw 'Есть незаписанные правки: сначала git commit' }
$toml = [IO.File]::ReadAllText("$PWD\Cargo.toml")
$now = [version][regex]::Match($toml, '(?m)^version = "(.+?)"').Groups[1].Value
if (-not $Version) { $Version = "$($now.Major).$($now.Minor).$($now.Build + 1)" }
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
Copy-Item $program share\part -Force
Copy-Item $program share\Rustify-Setup.exe -Force
Move-Item share\part "share\Rustify-$Version.exe"
Get-ChildItem share\Rustify-*.*.*.exe | Sort-Object { [version]($_.BaseName -replace 'Rustify-') } | Select-Object -SkipLast 3 | Remove-Item
if (git status --porcelain) { git commit -qam "Версия $Version" -m 'Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>' }
"Версия $Version выложена. Файл для друга: $PWD\share\Rustify-Setup.exe"
