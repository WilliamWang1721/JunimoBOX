# Run in a disposable Windows test account (such as the CI hosted runner).
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$Archive = Join-Path $Root "dist/JunimoBox-Windows-x64.zip"
$Setup = Join-Path $Root "dist/JunimoBOX-Setup.exe"
$Registry = "HKCU:\Software\JunimoBOX\Installer"
$Shortcut = Join-Path ([Environment]::GetFolderPath("Programs")) "JunimoBOX.lnk"
if (!(Test-Path -LiteralPath $Setup -PathType Leaf)) { throw "Missing JunimoBOX-Setup.exe." }
if ((Test-Path -LiteralPath $Registry) -or (Test-Path -LiteralPath $Shortcut)) {
    throw "Use a disposable Windows test account; JunimoBOX is already registered."
}

function Invoke-TestSetup($Executable, $Arguments) {
    $Child = Start-Process -FilePath $Executable -ArgumentList $Arguments -PassThru
    if (!$Child.WaitForExit(120000)) {
        Stop-Process -Id $Child.Id -Force
        throw "Windows Setup test timed out: $Executable"
    }
    if ($Child.ExitCode -ne 0) { throw "Windows Setup exited $($Child.ExitCode): $Executable" }
}

function Assert-SamePayload($Expected, $Installed) {
    foreach ($File in Get-ChildItem -LiteralPath $Expected -File -Recurse -Force) {
        $Relative = [System.IO.Path]::GetRelativePath($Expected, $File.FullName)
        $Actual = Join-Path $Installed $Relative
        if (!(Test-Path -LiteralPath $Actual -PathType Leaf) -or
            (Get-FileHash -LiteralPath $Actual).Hash -ne (Get-FileHash -LiteralPath $File.FullName).Hash) {
            throw "Setup payload differs from portable ZIP: $Relative"
        }
    }
}

$Scratch = Join-Path ([System.IO.Path]::GetTempPath()) ("junimobox-setup-test-" + [guid]::NewGuid().ToString("N"))
$Expected = Join-Path $Scratch "expected"
$Normal = Join-Path $Scratch "JunimoBOX installed"
$Portable = Join-Path $Scratch "JunimoBOX portable"
$Uninstaller = Join-Path $Normal "unins000.exe"
$BaseArguments = @("/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
$Uninstalled = $false
try {
    Expand-Archive -LiteralPath $Archive -DestinationPath $Expected

    # Existing portable data must survive package extraction.
    $PortableData = Join-Path $Portable "JunimoBoxData"
    New-Item -ItemType Directory -Path $PortableData | Out-Null
    $PortableSentinel = Join-Path $PortableData "keep.txt"
    Set-Content -LiteralPath $PortableSentinel "existing portable data"
    Invoke-TestSetup $Setup ($BaseArguments + @("/PORTABLE=1", "/LANG=simplifiedchinese", "/DIR=`"$Portable`""))
    Assert-SamePayload $Expected $Portable
    if ((Get-Content -LiteralPath $PortableSentinel) -ne "existing portable data") {
        throw "Portable setup replaced user data."
    }
    if ((Test-Path -LiteralPath $Registry) -or (Test-Path -LiteralPath $Shortcut) -or
        (Test-Path -LiteralPath (Join-Path $Portable "unins000.exe"))) {
        throw "Portable setup must not register an uninstall entry or shortcut."
    }

    Invoke-TestSetup $Setup ($BaseArguments + @("/LANG=english", "/DIR=`"$Normal`""))
    Assert-SamePayload $Expected $Normal
    if (!(Test-Path -LiteralPath $Uninstaller) -or !(Test-Path -LiteralPath $Shortcut) -or
        (Get-ItemPropertyValue -LiteralPath $Registry -Name "InstallDir") -ne $Normal -or
        (Test-Path -LiteralPath (Join-Path $Normal "JunimoBoxData"))) {
        throw "Normal setup did not register the per-user application correctly."
    }
    $Extra = Join-Path $Normal "local-user-file.txt"
    Set-Content -LiteralPath $Extra "do not remove"
    Invoke-TestSetup $Uninstaller @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
    $Uninstalled = $true
    if (!(Test-Path -LiteralPath $Extra) -or (Test-Path -LiteralPath $Registry) -or
        (Test-Path -LiteralPath $Shortcut)) {
        throw "Uninstall did not preserve user files and remove app registration."
    }
    Write-Host "Windows Setup passed: matched ZIP bytes, bilingual install, portable data, and uninstall."
} finally {
    # Inno Setup removes its own executable asynchronously after a successful
    # uninstall. Its temporary presence does not mean we should execute it again.
    if (!$Uninstalled -and (Test-Path -LiteralPath $Uninstaller) -and
        (Test-Path -LiteralPath $Registry)) {
        Invoke-TestSetup $Uninstaller @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
    }
    for ($Attempt = 1; $Attempt -le 20; $Attempt++) {
        if (!(Test-Path -LiteralPath $Scratch)) { break }
        try {
            Remove-Item -LiteralPath $Scratch -Recurse -Force
            break
        } catch {
            if ($Attempt -eq 20) { throw }
            Start-Sleep -Milliseconds 250
        }
    }
}
