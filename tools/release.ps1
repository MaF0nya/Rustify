# Выпускает новую версию: проверяет, собирает и ставит её рядом с исходниками. С -Notes ещё и выкладывает на GitHub, и все установленные копии предложат обновиться.
# pwsh -File tools\release.ps1 [-Version 1.2.3] [-Notes "что нового"]     без номера берётся следующий
param([string]$Version, [string]$Notes)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
if (git status --porcelain) { throw 'Есть незаписанные правки: сначала git commit' }
if ($Notes) {
    if ((git branch --show-current) -ne 'main') { throw 'На GitHub уходит только ветка main' }
    # сверху невидимый на странице короткий список для окна обновления, ниже всё подробно
    if ($Notes -notmatch '(?s)^\s*<!--\s*en\s*\n- .+?\nru\s*\n- .+?-->\s*\S') { throw 'В -Notes сверху нужен короткий список: <!--, en, строки «- …», ru, строки «- …», -->, и после него полный' }
    gh auth status *> $null; if ($LASTEXITCODE) { throw 'Нет входа в GitHub: gh auth login' }
}
$toml = [IO.File]::ReadAllText("$PWD\Cargo.toml")
# хотфикс 1.2.3.1 в Cargo.toml пишется как 1.2.3+1
$now = [version][regex]::Match($toml, '(?m)^version = "(.+?)"').Groups[1].Value.Replace('+', '.')
# после 1.0.9 идёт 1.1.0, после 1.9.9 идёт 2.0.0
if (-not $Version) { $n = $now.Major * 100 + $now.Minor * 10 + [Math]::Min($now.Build, 9) + 1; $Version = "$([Math]::Floor($n / 100)).$([Math]::Floor($n / 10) % 10).$($n % 10)" }
if ([version]$Version -le $now) { throw "Версия $Version не новее нынешней $now" }
[IO.File]::WriteAllText("$PWD\Cargo.toml", ([regex]'(?m)^version = ".+?"').Replace($toml, "version = `"$($Version -replace '^(\d+\.\d+\.\d+)\.', '$1+')`"", 1))
$done = $false
try {
    cargo test --profile quick; if ($LASTEXITCODE) { throw 'Тесты не прошли' }
    cargo build --release; if ($LASTEXITCODE) { throw 'Не собралось' }
    $program = Get-Item target\release\rustify.exe
    if ($program.VersionInfo.ProductVersion -notlike "$Version*") { throw "В программе другая версия: $($program.VersionInfo.ProductVersion)" }
    $done = $true
} finally { if (-not $done) { [IO.File]::WriteAllText("$PWD\Cargo.toml", $toml); cargo metadata --format-version 1 --offline *> $null } }
git commit -qam "Версия $Version" -m 'Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>'
# работающую программу можно только переименовать, новая откроется при следующем запуске
Remove-Item Rustify.old.exe -ErrorAction SilentlyContinue
if (Test-Path Rustify.exe) { Rename-Item Rustify.exe Rustify.old.exe }
Copy-Item $program Rustify.exe
if (-not $Notes) { "Версия $Version стоит у тебя, на GitHub её нет"; return }
Copy-Item $program target\Rustify-Setup.exe -Force
git push -q origin main; if ($LASTEXITCODE) { throw 'Исходники не отправились' }
gh release create "v$Version" target\Rustify-Setup.exe --target (git rev-parse HEAD) --title "Rustify $Version" --notes $Notes; if ($LASTEXITCODE) { throw 'Версия не выложилась' }
"Версия $Version выложена"
