$ErrorActionPreference = "Stop"

Write-Host "Building JunimoBOX Single-File Executable for Windows (opt-level=3, thin LTO, PE hardened)..." -ForegroundColor Green
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$DistRoot = Join-Path $PSScriptRoot "..\dist"
if (!(Test-Path $DistRoot)) { New-Item -ItemType Directory -Path $DistRoot | Out-Null }

$SingleExe = Join-Path $DistRoot "JunimoBox.exe"
Copy-Item (Join-Path $PSScriptRoot "..\target\release\junimobox.exe") $SingleExe -Force

# Build unified Companion Mod DLL if .NET SDK is available (placed in companion_mod/bin/Release/net6.0 for auto-install into Stardew Valley Mods/)
$CompBuildOk = $false
if (Get-Command dotnet -ErrorAction SilentlyContinue) {
    $CompProj = Join-Path $PSScriptRoot "..\companion_mod\JunimoBox.Companion.csproj"
    if (Test-Path $CompProj) {
        Write-Host "Building unified JunimoBox.Companion.dll..." -ForegroundColor Cyan
        dotnet build $CompProj -c Release
        if ($LASTEXITCODE -eq 0) {
            $CompBuildOk = $true
        } else {
            Write-Warning "Companion mod build skipped (Stardew Valley game folder not found); checking prebuilt DLL..."
        }
    }
}

$ZipPath = Join-Path $DistRoot "JunimoBox-Windows-x64.zip"
if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
$ZipItems = @($SingleExe)
$CompStage = Join-Path $DistRoot "Companion"
if (Test-Path $CompStage) { Remove-Item $CompStage -Recurse -Force }
$CompDll = Join-Path $PSScriptRoot "..\companion_mod\bin\Release\net6.0\JunimoBox.Companion.dll"
$PrebuiltDll = Join-Path $PSScriptRoot "..\companion_mod\prebuilt\JunimoBox.Companion.dll"
if ($CompBuildOk -and (Test-Path $CompDll)) {
    New-Item -ItemType Directory -Path $CompStage -Force | Out-Null
    Copy-Item (Join-Path $PSScriptRoot "..\companion_mod\bin\Release\net6.0\*") $CompStage -Recurse -Force
    $ZipItems += $CompStage
} elseif (Test-Path $PrebuiltDll) {
    Write-Host "Using checked-in prebuilt JunimoBox.Companion.dll" -ForegroundColor Cyan
    New-Item -ItemType Directory -Path $CompStage -Force | Out-Null
    Copy-Item $PrebuiltDll (Join-Path $CompStage "JunimoBox.Companion.dll") -Force
    Copy-Item (Join-Path $PSScriptRoot "..\companion_mod\manifest.json") $CompStage -Force
    Copy-Item (Join-Path $PSScriptRoot "..\companion_mod\THIRD_PARTY_NOTICES.md") $CompStage -Force
    $ZipItems += $CompStage
}
$ThemeDist = Join-Path $PSScriptRoot "..\themes\minimal-shadcn\dist"
if (Test-Path $ThemeDist) {
    $ThemeStage = Join-Path $DistRoot "themes\minimal-shadcn"
    if (Test-Path $ThemeStage) { Remove-Item $ThemeStage -Recurse -Force }
    New-Item -ItemType Directory -Path $ThemeStage -Force | Out-Null
    Copy-Item $ThemeDist $ThemeStage -Recurse -Force
    Copy-Item (Join-Path $PSScriptRoot "..\themes\minimal-shadcn\theme.json") $ThemeStage -Force
    $ZipItems += (Join-Path $DistRoot "themes")
}
Compress-Archive -Path $ZipItems -DestinationPath $ZipPath -Force

Write-Host "Done! Clean single-file Windows executable ready at: $SingleExe" -ForegroundColor Green
Write-Host "Release archive: $ZipPath" -ForegroundColor Green
exit 0
