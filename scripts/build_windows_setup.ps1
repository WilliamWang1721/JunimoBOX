# Build the offline Windows installer from the exact checked portable payload.
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$Dist = Join-Path $Root "dist"
$Zip = Join-Path $Dist "JunimoBox-Windows-x64.zip"
if (!(Test-Path -LiteralPath $Zip -PathType Leaf)) {
    throw "Build the Windows ZIP with scripts/package_windows.ps1 before building Setup."
}

# Inno Setup 6.7.4 and its corresponding Simplified Chinese translation.
# The official archives, never the outputs of an arbitrary installer on PATH,
# are used for both candidate and release builds.
$InnoUri = "https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe"
$InnoHash = "a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c"
$TranslationUri = "https://raw.githubusercontent.com/jrsoftware/issrc/is-6_7_4/Files/Languages/Unofficial/ChineseSimplified.isl"
$TranslationHash = "7d544b9bb1d142cfa11f2e5d3cc8abe2e55f8e066c5124e3772675aa236e1278"

function Get-VerifiedFile($Uri, $Path, $ExpectedHash) {
    Invoke-WebRequest -Uri $Uri -OutFile $Path -TimeoutSec 75
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $ExpectedHash) {
        throw "Unexpected SHA-256 for $Uri"
    }
}

$Version = [regex]::Match(
    (Get-Content -Raw (Join-Path $Root "Cargo.toml")),
    '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)"'
).Groups[1].Value
if (!$Version) { throw "Unable to read JunimoBOX version from Cargo.toml." }

$OldSetup = Join-Path $Dist "JunimoBOX-Setup.exe"
if (Test-Path -LiteralPath $OldSetup) { Remove-Item -LiteralPath $OldSetup -Force }
$Scratch = Join-Path ([System.IO.Path]::GetTempPath()) ("junimobox-setup-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $Scratch | Out-Null
try {
    $Payload = Join-Path $Scratch "payload"
    Expand-Archive -LiteralPath $Zip -DestinationPath $Payload
    foreach ($File in @("JunimoBox.exe", "LICENSE", "THIRD_PARTY_NOTICES.md",
        "Companion/JunimoBox.Companion.dll", "Companion/manifest.json",
        "FFmpeg/ffmpeg.exe", "themes/minimal-shadcn/dist/index.html")) {
        if (!(Test-Path -LiteralPath (Join-Path $Payload $File) -PathType Leaf)) {
            throw "Windows installer payload is incomplete: $File"
        }
    }
    # Explicit roots keep future user/config files out of the installer and its
    # uninstall log even if another build adds files to dist.
    $Expected = @("JunimoBox.exe", "LICENSE", "THIRD_PARTY_NOTICES.md", "Companion", "FFmpeg", "themes")
    $Unexpected = @(Get-ChildItem -LiteralPath $Payload -Force | Where-Object { $_.Name -notin $Expected })
    if ($Unexpected.Count) { throw "Unexpected Windows ZIP entries: $($Unexpected.Name -join ', ')" }
    & python (Join-Path $PSScriptRoot "check_windows_runtime.py") (Join-Path $Payload "JunimoBox.exe")
    if ($LASTEXITCODE -ne 0) { throw "The setup payload may not rely on preinstalled Visual C++ libraries." }

    $InnoInstaller = Join-Path $Scratch "innosetup-6.7.4.exe"
    $ChineseMessages = Join-Path $Scratch "ChineseSimplified.isl"
    Get-VerifiedFile $InnoUri $InnoInstaller $InnoHash
    Get-VerifiedFile $TranslationUri $ChineseMessages $TranslationHash
    $Signature = Get-AuthenticodeSignature -LiteralPath $InnoInstaller
    if ($Signature.Status -ne "Valid" -or
        $Signature.SignerCertificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) -ne "Pyrsys B.V.") {
        throw "The pinned Inno Setup installer does not have a valid Pyrsys B.V. signature."
    }

    $CompilerDir = Join-Path $Scratch "inno"
    $InstallCompiler = Start-Process -FilePath $InnoInstaller -ArgumentList @(
        "/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/DIR=`"$CompilerDir`""
    ) -Wait -PassThru
    if ($InstallCompiler.ExitCode -ne 0) { throw "Inno Setup compiler install failed: $($InstallCompiler.ExitCode)" }
    $Compiler = Join-Path $CompilerDir "ISCC.exe"
    if (!(Test-Path -LiteralPath $Compiler -PathType Leaf)) { throw "Pinned ISCC.exe was not installed." }
    $Recipe = Join-Path $Root "packaging/windows/JunimoBOX.iss"
    $AppIcon = Join-Path $Root "assets/AppIcon.ico"
    & $Compiler "/O$Dist" "/DAppVersion=$Version" "/DPayload=$Payload" "/DChineseMessages=$ChineseMessages" "/DAppIcon=$AppIcon" $Recipe
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $OldSetup -PathType Leaf)) {
        throw "Failed to build JunimoBOX-Setup.exe."
    }
    Get-FileHash -Algorithm SHA256 -LiteralPath $OldSetup
} finally {
    Remove-Item -LiteralPath $Scratch -Recurse -Force
}
