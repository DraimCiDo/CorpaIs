# Сборка релиза: подписанный установщик и latest.json для автообновления.
#
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Notes "Что нового"
#   ... с -Publish: ещё и создать релиз на GitHub (нужен gh).
#
# Ключ подписи берётся из %USERPROFILE%\.tauri\corpais.key и в репозиторий не попадает.
param(
    [Parameter(Mandatory)][string]$Notes,
    [switch]$Publish,
    [string]$Repo = "DraimCiDo/CorpaIs",
    [string]$Key = "$env:USERPROFILE\.tauri\corpais.key"
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

if (-not (Test-Path $Key)) { throw "Нет ключа подписи: $Key" }
$config = Get-Content "src-tauri\tauri.conf.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$version = $config.version
$tag = "v$version"

if ($Publish) {
    if (git status --porcelain) { throw "Есть незакоммиченные изменения" }
    git fetch -q origin
    if ((git rev-parse HEAD) -ne (git rev-parse origin/main)) { throw "HEAD не совпадает с origin/main: сначала git push" }
}

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
# Чтобы в файл не попали пути с именем учётной записи Windows.
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=. --remap-path-prefix=$root=."
$env:CFLAGS = "/d1trimfile:$env:USERPROFILE\"
$env:CXXFLAGS = $env:CFLAGS
$env:CARGO_TARGET_DIR = "$root\src-tauri\target\publish"
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $Key -Raw).Trim()
if ($null -eq $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "" }

# Сборка пишет ход работы в stderr; при перенаправлении вывода это не должно считаться ошибкой.
$ErrorActionPreference = "Continue"
npm run tauri -- build --config src-tauri/tauri.release.conf.json
$built = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($built -ne 0) { throw "Сборка не удалась" }

$release = "$env:CARGO_TARGET_DIR\release"
$bytes = [IO.File]::ReadAllBytes("$release\$($config.productName.ToLower()).exe")
$name = [regex]::Escape((Split-Path $env:USERPROFILE -Leaf))
foreach ($text in [Text.Encoding]::GetEncoding(28591).GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes)) {
    if ($text -match "(?i)Users[\\/]$name") { throw "В exe остались личные пути, релиз остановлен" }
}

$setup = "$release\bundle\nsis\$($config.productName)_${version}_x64-setup.exe"
$signature = (Get-Content "$setup.sig" -Raw).Trim()
$latest = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
        "windows-x86_64" = [ordered]@{
            signature = $signature
            url       = "https://github.com/$Repo/releases/download/$tag/$(Split-Path $setup -Leaf)"
        }
    }
}
$json = "$release\bundle\nsis\latest.json"
[IO.File]::WriteAllText($json, ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
Write-Host "Готово: $setup"
Write-Host "SHA-256: $hash"

if ($Publish) {
    $body = "$env:TEMP\corpais-release-notes.md"
    [IO.File]::WriteAllText($body, "$Notes`n`nSHA-256 установщика: ``$hash```n", (New-Object Text.UTF8Encoding $false))
    gh release create $tag $setup "$setup.sig" $json --repo $Repo --target (git rev-parse HEAD) --title "CorpaIs $version" --notes-file $body
    if ($LASTEXITCODE -ne 0) { throw "Не удалось создать релиз" }
} else {
    Write-Host "Релиз не создавался (нет -Publish)."
}
