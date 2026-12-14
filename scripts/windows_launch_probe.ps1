# Invoked after test_windows_setup.ps1 has verified the installed bytes.
# Process-only startup is not success: a loader dialog or an early crash can
# also leave a process running. Observe the launched PID, never a global title.
function Wait-JunimoWindow($Child, [int]$TimeoutMs = 45000, [int]$StableMs = 1500) {
    $Clock = [Diagnostics.Stopwatch]::StartNew()
    $Window = [IntPtr]::Zero
    $Since = 0
    while ($Clock.ElapsedMilliseconds -lt $TimeoutMs) {
        # Refresh discards the cached window handle, title and Responding flag.
        $Child.Refresh()
        if ($Child.HasExited) {
            throw ("Application exited before a stable window (0x{0:X8})." -f $Child.ExitCode)
        }
        $Handle = $Child.MainWindowHandle
        if ($Handle -ne [IntPtr]::Zero -and $Child.MainWindowTitle -ceq "JunimoBOX" -and $Child.Responding) {
            if ($Window -ne $Handle) {
                $Window = $Handle
                $Since = $Clock.ElapsedMilliseconds
            } elseif ($Clock.ElapsedMilliseconds - $Since -ge $StableMs) {
                return
            }
        } else {
            $Window = [IntPtr]::Zero
        }
        Start-Sleep -Milliseconds 200
    }
    throw "No stable, responsive JunimoBOX window within $TimeoutMs ms."
}

function Invoke-JunimoLaunchProbe([string]$Location, [string]$ProfileDir, [switch]$Portable) {
    $Mode = if ($Portable) { "Portable" } else { "Installed" }
    $Start = [Diagnostics.ProcessStartInfo]::new()
    $Start.FileName = Join-Path $Location "JunimoBox.exe"
    $Start.WorkingDirectory = $Location
    $Start.UseShellExecute = $false
    $Start.RedirectStandardError = $true
    # Never inherit build credentials or toolchain DLL search paths. Both
    # launches share a fresh home, distinct from the runner and the other mode.
    $Start.Environment.Clear()
    foreach ($Key in @("SystemRoot", "WINDIR", "SystemDrive")) {
        $Start.Environment[$Key] = [Environment]::GetEnvironmentVariable($Key)
    }
    $Start.Environment["PATH"] = "$env:SystemRoot\System32;$env:SystemRoot"
    $Start.Environment["USERPROFILE"] = $ProfileDir
    $Start.Environment["HOME"] = $ProfileDir
    $Start.Environment["APPDATA"] = Join-Path $ProfileDir "AppData/Roaming"
    $Start.Environment["LOCALAPPDATA"] = Join-Path $ProfileDir "AppData/Local"
    $Start.Environment["TEMP"] = Join-Path $ProfileDir "Temp"
    $Start.Environment["TMP"] = $Start.Environment["TEMP"]
    foreach ($Key in @("APPDATA", "LOCALAPPDATA", "TEMP")) {
        [void][IO.Directory]::CreateDirectory($Start.Environment[$Key])
    }
    $NativeRoot = Join-Path $Start.Environment["APPDATA"] "JunimoBox"
    $PortableRoot = Join-Path $Location "JunimoBoxData"
    $DataRoot = if ($Portable) { $PortableRoot } else { $NativeRoot }
    $UnexpectedRoot = if ($Portable) { $NativeRoot } else { $PortableRoot }
    $Library = Join-Path $DataRoot "library"
    $Config = Join-Path $DataRoot "config.json"
    if ((Test-Path -LiteralPath $Config) -or (Test-Path -LiteralPath $Library) -or (Test-Path -LiteralPath $UnexpectedRoot)) {
        throw "$Mode probe needs a fresh profile."
    }

    foreach ($Pass in @("first launch", "relaunch")) {
        if ($Pass -eq "relaunch") {
            # The first library already exists. Seed a distinct setting in this
            # disposable profile so a stale directory cannot pass the second run.
            $Library = Join-Path $DataRoot "relaunch-library"
            if (Test-Path -LiteralPath $Library) { throw "Relaunch probe needs a fresh library." }
            @{
                libraries = @(@{ id = "probe"; name = "Probe"; path = $Library })
                active_library_id = "probe"
            } | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $Config -Encoding utf8NoBOM
        }
        Write-Host "$Mode $Pass - starting the installed JunimoBox.exe"
        $Child = [Diagnostics.Process]::Start($Start)
        try {
            $Diagnostic = $Child.StandardError.ReadToEndAsync()
            Wait-JunimoWindow $Child
            if (!$Child.CloseMainWindow() -or !$Child.WaitForExit(10000) -or $Child.ExitCode -ne 0) {
                throw "$Mode $Pass did not close cleanly."
            }
        } catch {
            # Never write untrusted app output into the CI log.
            if ($Child.HasExited -and $Diagnostic -and $Diagnostic.Wait(1000) -and
                $Diagnostic.Result -match "OpenGL|Glutin|WGL|GL context") {
                Write-Warning "Graphics initialization mentioned in app diagnostics. Check the Windows graphics driver."
            }
            throw
        } finally {
            try {
                if (!$Child.HasExited) {
                    $Child.Kill()
                    if (!$Child.WaitForExit(5000)) { throw "Could not stop the smoke-test process." }
                }
            } finally {
                $Child.Dispose()
            }
        }
        # AppConfig creates the selected library under the active root.
        if (!(Test-Path -LiteralPath $Library -PathType Container) -or (Test-Path -LiteralPath $UnexpectedRoot)) {
            throw "$Mode $Pass did not use the expected data location."
        }
        Write-Host "$Mode $Pass passed: responsive window, clean close, expected data location."
    }
}
