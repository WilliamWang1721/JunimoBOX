# Windows Setup acceptance

Use disposable Windows accounts **without a game installation**. The app can
discover games outside its profile. Never remove runtimes from a working PC.

## Automated (PowerShell 7)

Put the matching `JunimoBOX-Setup.exe` and `JunimoBox-Windows-x64.zip` in `dist/`.
From the repository root run:

```powershell
pwsh -NoProfile -File scripts/test_windows_setup.ps1 -VerifyLaunch
```

Both silent Setup modes must reproduce the ZIP payload. Each installed executable
must show a stable, responsive JunimoBOX window, exit normally and create its
library in the correct location. A second launch must read a different library
path seeded in that temporary profile. The script checks portable user data and
normal uninstall as well. Without the switch it only tests Setup, not app startup.

This requires a working graphical desktop. A hosted pass does **not** verify the
wizard visually or demonstrate operation without an installed VC++ runtime.

## Clean-machine check before release

1. Record the package SHA-256, Windows build, OS architecture, graphics driver
   and whether the x64 VC++ 14 runtime is installed. Use a fresh, standard-user
   Windows x64 VM without that redistributable or system copies of its DLLs.
   Do not install developer tools or prerequisites to turn a failure into a pass.
2. Open Setup interactively in Chinese, accept the default install, launch from
   the finish screen, interact with the welcome page, close and reopen from
   Start. Record the result and any missing DLL name or error code. Uninstall.
3. On a fresh snapshot, select Portable in English. Repeat startup and reopen
   from the chosen folder, verify settings survive under `JunimoBoxData` and
   that no Start shortcut or uninstall entry appeared.
4. Record Windows on ARM (x64 emulation, e.g. Parallels) separately if available.
   Neither a hosted runner nor native x64 alone covers that environment.
