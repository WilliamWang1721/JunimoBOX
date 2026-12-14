param([string]$Probe, [string]$Installed)
$ErrorActionPreference = 'Stop'
. $Probe
$Copies = @(Get-Process -Name JunimoBox -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $Installed })
if ($Copies.Count -ne 1) { throw 'Expected exactly one replacement from the test install.' }
$Child = $Copies[0]
try {
    Wait-JunimoWindow -Child $Child
} finally {
    if (!$Child.HasExited -and $Child.Path -ieq $Installed) {
        [void]$Child.CloseMainWindow()
        if (!$Child.WaitForExit(6000)) { $Child.Kill(); $Child.WaitForExit() }
    }
}
