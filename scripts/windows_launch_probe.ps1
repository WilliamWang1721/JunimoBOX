# Test branch only: report the default Windows rendering context independently
# of the app. A basic Hyper-V display is not proof of the actual GL version.
function Write-GraphicsEvidence {
    try {
        Add-Type -AssemblyName System.Windows.Forms
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class DesktopGL {
    [StructLayout(LayoutKind.Explicit, Size=40)]
    struct PixelFormat {
        [FieldOffset(0)] public ushort size;
        [FieldOffset(2)] public ushort version;
        [FieldOffset(4)] public uint flags;
        [FieldOffset(9)] public byte colorBits;
    }
    [DllImport("user32")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32")] static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32")] static extern int ChoosePixelFormat(IntPtr dc, ref PixelFormat pfd);
    [DllImport("gdi32")] static extern bool SetPixelFormat(IntPtr dc, int id, ref PixelFormat pfd);
    [DllImport("opengl32")] static extern IntPtr wglCreateContext(IntPtr dc);
    [DllImport("opengl32")] static extern bool wglMakeCurrent(IntPtr dc, IntPtr context);
    [DllImport("opengl32")] static extern bool wglDeleteContext(IntPtr context);
    [DllImport("opengl32")] static extern IntPtr glGetString(uint property);
    public static string Describe(IntPtr window) {
        IntPtr dc = GetDC(window), context = IntPtr.Zero;
        if (dc == IntPtr.Zero) return "GetDC failed";
        try {
            // PFD_DOUBLEBUFFER | PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL.
            var p = new PixelFormat { size = 40, version = 1, flags = 0x25, colorBits = 24 };
            int id = ChoosePixelFormat(dc, ref p);
            if (id == 0 || !SetPixelFormat(dc, id, ref p)) return "pixel format unavailable";
            context = wglCreateContext(dc);
            if (context == IntPtr.Zero || !wglMakeCurrent(dc, context)) return "WGL context unavailable";
            return "vendor=" + Marshal.PtrToStringAnsi(glGetString(0x1F00))
                + ", renderer=" + Marshal.PtrToStringAnsi(glGetString(0x1F01))
                + ", version=" + Marshal.PtrToStringAnsi(glGetString(0x1F02));
        } finally {
            if (context != IntPtr.Zero) {
                wglMakeCurrent(IntPtr.Zero, IntPtr.Zero);
                wglDeleteContext(context);
            }
            ReleaseDC(window, dc);
        }
    }
}
'@
        $Form = [Windows.Forms.Form]::new()
        try { Write-Host "Default OpenGL context: $([DesktopGL]::Describe($Form.Handle))" }
        finally { $Form.Dispose() }
    } catch {
        Write-Warning "Independent OpenGL query unavailable: $($_.Exception.GetType().Name)"
    }
}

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
        if ($Child.MainWindowTitle -like "JunimoBOX · *") {
            throw "Native startup warning shown instead of app window."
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
        $Timer = [Diagnostics.Stopwatch]::StartNew()
        $Child = [Diagnostics.Process]::Start($Start)
        try {
            $Diagnostic = $Child.StandardError.ReadToEndAsync()
            Wait-JunimoWindow $Child
            Write-Host "$Mode $Pass stable-window time (includes 1.5s dwell): $($Timer.ElapsedMilliseconds) ms; peak working set: $($Child.PeakWorkingSet64) bytes; CPU: $($Child.TotalProcessorTime.TotalMilliseconds) ms"
            if (!$Child.CloseMainWindow() -or !$Child.WaitForExit(10000) -or $Child.ExitCode -ne 0) {
                throw "$Mode $Pass did not close cleanly."
            }
            if ($Diagnostic.Wait(1000) -and $Diagnostic.Result -match "(?m)^Windows graphics fallback: (Cpu|VirtualGpu|DiscreteGpu|IntegratedGpu|Other)\r?$") {
                Write-Host "$Mode $Pass selected DX12 adapter type: $($Matches[1])"
                $script:Dx12Count++
            }
        } catch {
            # No raw stderr, escape sequences, commands, multiline or unlimited output.
            if ($Child.HasExited -and $Diagnostic -and $Diagnostic.Wait(1000)) {
                $Lines = $Diagnostic.Result -split "\r?\n" | Where-Object { $_ -match "OpenGL|Glutin|WGL|GL context" } | Select-Object -First 2
                foreach ($Line in $Lines) {
                    $Safe = $Line.Substring(0, [Math]::Min(512, $Line.Length)) -replace "[^A-Za-z0-9 .,=()_/+-]", " "
                    Write-Warning "App graphics diagnostic: $Safe"
                }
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
