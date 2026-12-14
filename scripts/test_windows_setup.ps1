# Run in a disposable Windows test account (such as the CI hosted runner).
# -VerifyLaunch also starts the actual app. Use a VM without a game installation:
# the real first-run discovery can find games outside the test profile.
param([switch]$VerifyLaunch)
$ErrorActionPreference = "Stop"
if ($VerifyLaunch) {
    . (Join-Path $PSScriptRoot "windows_launch_probe.ps1")
    $script:Dx12Count = 0
    Write-GraphicsEvidence
}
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
$PortableFailure = $null
try {
    Expand-Archive -LiteralPath $Archive -DestinationPath $Expected
    if ($VerifyLaunch) {
        Write-Host "Windows Setup launch check (silent Setup, not an interactive wizard test)."
        foreach ($File in @($Setup, $Archive, (Join-Path $Expected "JunimoBox.exe"))) {
            Write-Host "$(Split-Path -Leaf $File) SHA-256: $((Get-FileHash -LiteralPath $File).Hash)"
        }
    }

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
    if ($VerifyLaunch) {
        try {
            Invoke-JunimoLaunchProbe -Location $Portable -ProfileDir (Join-Path $Scratch "portable-profile") -Portable
        } catch {
            # Diagnose the other mode too, but never continue with a running
            # process, and never convert the first failure to a pass.
            if (Get-Process -Name JunimoBox -ErrorAction SilentlyContinue) { throw }
            $PortableFailure = $_.Exception.Message
            Write-Warning "Portable launch failed: $PortableFailure"
        }
        if ((Get-Content -LiteralPath $PortableSentinel) -ne "existing portable data") {
            throw "Portable launch did not preserve existing data."
        }
    }

    Invoke-TestSetup $Setup ($BaseArguments + @("/LANG=english", "/DIR=`"$Normal`""))
    Assert-SamePayload $Expected $Normal
    if (!(Test-Path -LiteralPath $Uninstaller) -or !(Test-Path -LiteralPath $Shortcut) -or
        (Get-ItemPropertyValue -LiteralPath $Registry -Name "InstallDir") -ne $Normal -or
        (Test-Path -LiteralPath (Join-Path $Normal "JunimoBoxData"))) {
        throw "Normal setup did not register the per-user application correctly."
    }
    if ($VerifyLaunch) {
        Invoke-JunimoLaunchProbe -Location $Normal -ProfileDir (Join-Path $Scratch "installed-profile")
    }
    $Extra = Join-Path $Normal "local-user-file.txt"
    Set-Content -LiteralPath $Extra "do not remove"
    Invoke-TestSetup $Uninstaller @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
    $Uninstalled = $true
    if (!(Test-Path -LiteralPath $Extra) -or (Test-Path -LiteralPath $Registry) -or
        (Test-Path -LiteralPath $Shortcut)) {
        throw "Uninstall did not preserve user files and remove app registration."
    }
    if ($PortableFailure) { throw "Portable launch failed: $PortableFailure" }
    if ($VerifyLaunch -and $script:Dx12Count -ne 4) {
        throw "App opened but DX12 fallback was verified in only $script:Dx12Count of 4 launches."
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
