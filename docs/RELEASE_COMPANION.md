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

## Which version to use

Maintain the Companion version in both `companion_mod/manifest.json` and
`ModEntry.ModVersion`. The hosted preflight compares the tracked Companion
source and shipping metadata with the previous published release on this
history, ignoring documentation, prebuilt files, and version-only edits.
When the Companion changed, both declarations must equal the desktop version.
When it did not, preserve the previous Companion version. Stable releases
compare against the previous stable release rather than a preview. The
Companion is still compiled from source for every formal package.

For example: the initial desktop and Companion can both be 4.3.2; an unchanged
Companion remains 4.3.2 in desktop 4.3.5; after a Companion change in desktop
5.0.0, both declarations must be 5.0.0. Preflight rejects stale declarations,
a mismatched tag, or an already-published tag before allocating the licensed
runner. An existing published 4.3.2 release is not overwritten. The next real
release must choose a new desktop tag/version; if it contains the Companion
changes, use that new desktop version for the Companion declarations.

## Upgrade verification

Formal desktop executables embed the exact verified source-built DLL and its
matching manifest. A full installer still includes the same Companion sidecar,
and release packaging checks both. On opening the upgraded desktop with the
game closed, when the Companion is enabled, embedded content takes priority
over cached and executable-adjacent copies. The managed launch checks again
before building the profile's SMAPI mod path. A running SMAPI process must be
closed and restarted to use a different DLL. Existing supported Companion
settings are kept and the bridge mode is set for the profile.

Before certifying release, upgrade a disposable install of published v4.3.2
Linux tar with the real candidate: that old updater replaces only the desktop
executable; the new executable must recover using its embedded payload. Check
both the selected DLL hash and game handshake. Separately verify fresh install,
Linux tar-to-tar, AppImage-to-AppImage, Windows ZIP and macOS application bundle
upgrade, including failure/rollback with an existing old Companion. Returning
to an older official desktop build selects that build's own embedded payload,
not an incompatible DLL left by the newer application.
