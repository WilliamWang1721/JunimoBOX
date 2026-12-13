# Release-time Companion build

Start **Release JunimoBOX (macOS + Windows + Linux)** from the default branch,
or push a protected `v*` tag. Editing an existing GitHub Release's text does not
rebuild its binaries. The workflow builds the Companion once from the exact
release commit, then serves that DLL to all three desktop packaging jobs.

## One-time runner setup

- Use a dedicated, isolated Linux x64 build VM with an authorized Stardew
  Valley installation, compatible SMAPI, Python 3, and the .NET 8 SDK. It
  needs a local game directory containing `Stardew Valley.dll` and
  `StardewModdingAPI.dll`. Set the `JUNIMO_STARDEW_GAME_PATH` Actions variable
  in the `companion-release-build` environment, or export `STARDEW_GAME_PATH`
  in the runner service environment.
- Register the VM as a self-hosted runner labeled `junimobox-companion` with
  GitHub's default `Linux` and `X64` labels. Prefer short-lived isolated VMs.
  Restrict the runner to reviewed release workflows (use a restricted runner
  group where available), protect the default branch and `v*` tags, and limit
  the deployment environment to trusted release refs and maintainers.
  Do not use a personal machine, let pull-request jobs target the runner, or
  leave Steam credentials, unrelated secrets or private files accessible to
  the runner. If the public repository cannot safely restrict access, do not
  register a persistent runner directly; use an isolated, controlled release
  runner before enabling the workflow.
- The game, SMAPI and credentials are not uploaded. The job shares only
  `JunimoBox.Companion.dll` and `build.json` (source commit, declared version,
  and DLL SHA-256). The release packaging jobs verify those values and require
  the validated DLL and compare the DLL inside each final package byte-for-byte before attesting.
  Missing, stale, or altered inputs stop the release.
- Keep the source version and `companion_mod/manifest.json` version in sync.
  A fresh build contains the code in its release commit; it does not automatically
  bump the version number or prove in-game compatibility.

Local and candidate-only packaging retain their current behavior unless the
strict release flag, `JUNIMO_REQUIRE_FRESH_COMPANION=1`, is set. Never
substitute a fallback DLL when preparing an official release.
