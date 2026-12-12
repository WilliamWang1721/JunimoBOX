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
