$ErrorActionPreference = "Stop"

$ReleaseCompanionDll = $null
if ($env:JUNIMO_REQUIRE_FRESH_COMPANION -eq "1") {
    if (!$env:JUNIMO_COMPANION_ARTIFACT_DIR -or !$env:JUNIMO_COMPANION_EXPECTED_COMMIT) {
        throw "Missing source-built Companion artifact directory or source commit."
    }
    & python (Join-Path $PSScriptRoot "release_companion.py") verify $env:JUNIMO_COMPANION_ARTIFACT_DIR $env:JUNIMO_COMPANION_EXPECTED_COMMIT
    if ($LASTEXITCODE -ne 0) { throw "Source-built Companion artifact verification failed." }
    $ReleaseCompanionDll = Join-Path $env:JUNIMO_COMPANION_ARTIFACT_DIR "JunimoBox.Companion.dll"
}

Write-Host "Building JunimoBOX Single-File Executable for Windows (opt-level=3, thin LTO, PE hardened)..." -ForegroundColor Green
$Target = "x86_64-pc-windows-msvc"
cargo build --release --locked --target $Target
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$DistRoot = Join-Path $PSScriptRoot "..\dist"
if (!(Test-Path $DistRoot)) { New-Item -ItemType Directory -Path $DistRoot | Out-Null }

$SingleExe = Join-Path $DistRoot "JunimoBox.exe"
Copy-Item (Join-Path $PSScriptRoot "..\target\$Target\release\junimobox.exe") $SingleExe -Force
& python (Join-Path $PSScriptRoot "check_windows_runtime.py") $SingleExe
if ($LASTEXITCODE -ne 0) { throw "Windows executable is not portable without the Visual C++ runtime." }
if ($ReleaseCompanionDll) {
    & python (Join-Path $PSScriptRoot "check_embedded_companion.py") $SingleExe $env:JUNIMO_COMPANION_ARTIFACT_DIR
    if ($LASTEXITCODE -ne 0) { throw "The executable lacks the source-built Companion." }
}

# Ship buildable sources, but do not install a known-incompatible prebuilt DLL.
$CompSource = Join-Path $PSScriptRoot "..\companion_mod"
$CompStage = Join-Path $DistRoot "Companion"
if (Test-Path $CompStage) { Remove-Item $CompStage -Recurse -Force }
$CompStageSrc = Join-Path $CompStage "src"
New-Item -ItemType Directory -Path $CompStageSrc -Force | Out-Null
foreach ($File in @("JunimoBox.Companion.csproj", "ModEntry.cs", "IGenericModConfigMenuApi.cs", "manifest.json", "THIRD_PARTY_NOTICES.md")) {
    Copy-Item (Join-Path $CompSource $File) $CompStageSrc -Force
}
$CompManifest = Join-Path $CompSource "manifest.json"
$Prebuilt = Join-Path $CompSource "prebuilt\JunimoBox.Companion.dll"
$PrebuiltManifest = Join-Path $CompSource "prebuilt\manifest.json"
Copy-Item (Join-Path $CompSource "THIRD_PARTY_NOTICES.md") $CompStage -Force
$CompCandidates = @()
if ($ReleaseCompanionDll) {
    $CompCandidates += $ReleaseCompanionDll
} elseif (Get-Command dotnet -ErrorAction SilentlyContinue) {
    $CompArgs = @("build", (Join-Path $CompSource "JunimoBox.Companion.csproj"), "-c", "Release")
    if ($env:STARDEW_GAME_PATH) { $CompArgs += "-p:GamePath=$env:STARDEW_GAME_PATH" }
    & dotnet @CompArgs
    if ($LASTEXITCODE -eq 0) {
        $CompCandidates += (Join-Path $CompSource "bin\Release\net6.0\JunimoBox.Companion.dll")
    }
}
if (!$ReleaseCompanionDll -and (Test-Path $PrebuiltManifest -PathType Leaf)) { $CompCandidates += $Prebuilt }
$CompBundled = $false
if (Get-Command python -ErrorAction SilentlyContinue) {
    foreach ($Candidate in $CompCandidates) {
        if (!(Test-Path $Candidate -PathType Leaf)) { continue }
        & python (Join-Path $PSScriptRoot "check_companion_dll.py") $Candidate
        if ($LASTEXITCODE -eq 0) {
            Copy-Item $Candidate (Join-Path $CompStage "JunimoBox.Companion.dll") -Force
            if ($Candidate -eq $Prebuilt) { $CompManifest = $PrebuiltManifest }
            $CompBundled = $true
            break
        }
    }
}
if (!$CompBundled) {
    if ($ReleaseCompanionDll -or $env:REQUIRE_COMPANION -eq "1") { throw "Required compatible Companion DLL not found." }
    Write-Warning "Companion source included, but no compatible DLL (bundled file was rejected or unavailable)."
}

Copy-Item $CompManifest (Join-Path $CompStage "manifest.json") -Force

$ZipPath = Join-Path $DistRoot "JunimoBox-Windows-x64.zip"
if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
$ZipItems = @($SingleExe, $CompStage, (Join-Path $PSScriptRoot "..\LICENSE"), (Join-Path $PSScriptRoot "..\THIRD_PARTY_NOTICES.md"))
$FFmpegBuild = Join-Path $PSScriptRoot "..\target\ffmpeg-bundle"
$FFmpegStage = Join-Path $DistRoot "FFmpeg"
if (Test-Path $FFmpegStage) { Remove-Item $FFmpegStage -Recurse -Force }
if ($env:JUNIMO_REQUIRE_BUNDLED_FFMPEG -eq "1" -or (Test-Path -LiteralPath $FFmpegBuild)) {
    & python (Join-Path $PSScriptRoot "check_live_photo_ffmpeg.py") $FFmpegBuild
    if ($LASTEXITCODE -ne 0) { throw "Missing or invalid bundled FFmpeg." }
    Copy-Item -LiteralPath $FFmpegBuild -Destination $FFmpegStage -Recurse
    $ZipItems += $FFmpegStage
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
