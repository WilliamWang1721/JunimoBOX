# Building the Companion mod

A recent .NET SDK and a local compatible Stardew Valley + SMAPI installation
are required to compile the companion. For a build without deployment:

```sh
export STARDEW_GAME_PATH=/path/to/game-folder
dotnet build companion_mod/JunimoBox.Companion.csproj -c Release \
  "-p:GamePath=$STARDEW_GAME_PATH"
python3 scripts/check_companion_dll.py \
  companion_mod/bin/Release/net6.0/JunimoBox.Companion.dll
```

The package scripts include the buildable Companion source. They will not stage
a DLL that lacks the required routes. When a release is expected to include a
compatible DLL, set `REQUIRE_COMPANION=1` so packaging fails rather than
producing a source-only Companion. A marker check is only a compatibility
preflight: run the normal handshake with the real game before certifying a
release's Companion features.

## GMCM live controls and real-game validation

This patch does **not** replace the bundled 3.9.0 DLL or bump the manifest.
Reinstalling the old DLL will not enable the new bridge. Use a separate test
profile with a compatible game, SMAPI, GMCM, and several mods which register
settings. Tractor Mod is one fixture, not a special-case adapter. Close the
game before replacing files and back up the test profile's configuration.
See [Release-time Companion build](../docs/RELEASE_COMPANION.md) for the release
workflow, which requires a freshly built DLL and never ships the fallback.

1. Run `python3 scripts/test_gmcm_bridge.py` with the .NET 8 SDK. This offline
   fixture compiles only the bridge, against synthetic contracts; it cannot
   validate Harmony, game loading, or the installed version of a real mod.
2. Run the Release build and marker check above against **your game install**.
   On macOS use the game directory containing the managed assemblies. For
   Windows PowerShell, pass `"-p:GamePath=$env:STARDEW_GAME_PATH"`.
   Do not substitute `companion_mod/prebuilt/` or an old build on failure.
3. Use the new `bin/Release/net6.0/JunimoBox.Companion.dll` as the **desktop's
   bundled Companion** for your test build. Copying it only into Mods can be
   undone by automatic sync. Select sync mode and restart SMAPI. Confirm that
   `GET http://127.0.0.1:24649/v1/handshake` shows `configMode: sync` and
   capability `gmcm_live_callbacks`. A version string alone is not enough.
4. With the in-game settings editor closed, open mod details in JunimoBOX.
   Use at least two different installed mods in addition to Tractor. Verify
   numeric inputs, toggles, text, choices, keybinds, and later pages across
   the set. In a disposable save verify the real effect and persisted values,
   then test editing in the in-game menu and reading back in JunimoBOX. No
   restart or manual config.json edit should be needed for these controls.
   Confirm title-only fields remain locked in a save, custom-only menus aren't
   presented as editable, and an open in-game editor blocks desktop writes.
   Exercise reset, interrupted connection and explicit local config editing.
5. Before shipping: build and validate against real game references, update
   the Companion version in source and manifest together, use the source-built
   DLL via the release workflow, and repeat the handshake and in-game tests for the
   intended platforms. Do not release this source paired with the old DLL.

Upstream contracts: [GMCM standard controls](https://github.com/spacechase0/StardewValleyMods/blob/develop/framework/GenericModConfigMenu/Framework/ModOption/SimpleModOption.cs),
[GMCM config](https://github.com/spacechase0/StardewValleyMods/blob/develop/framework/GenericModConfigMenu/Framework/ModConfig.cs),
[Tractor registration](https://github.com/Pathoschild/StardewMods/blob/develop/TractorMod/Framework/GenericModConfigMenuIntegrationForTractor.cs).

### Live Photo capture verification

In an isolated SMAPI profile, record one clip with the game HUD hidden and one
with it shown. Use an asymmetric view (for example, a character with visible
text at the left) so a vertical flip and a 180° rotation cannot be confused.
Check both the exported still and the first video frames, before and after
adding a border, and repeat on the platforms targeted by the release. On
DesktopGL, a bound offscreen colour texture and the window backbuffer use
different readback paths; a blanket OS-based image flip is not a valid fix.
