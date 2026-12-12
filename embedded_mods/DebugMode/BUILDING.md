# Building the optional DebugMode component

This source is Pathoschild's MIT-licensed Debug Mode 1.17.4. It imports shared
code from the matching upstream revision instead of referencing an absent
`../Common` directory. Keep the upstream license and this component's own
notices when distributing it.

Prerequisites: a .NET 9 or 10 SDK (SDK 9 uses the pinned C# 14 compiler), and a
local Stardew Valley installation with compatible SMAPI. No proprietary game
files are vendored or redistributed by this build.

From the JunimoBOX root, with a fresh (nonexistent) destination for the upstream
checkout:

```sh
git clone --depth 1 --branch debug-mode/1.17.4 \
  https://github.com/Pathoschild/StardewMods.git ../StardewMods-debugmode
test "$(git -C ../StardewMods-debugmode rev-parse HEAD)" = \
  b2d750f944dff2c0a540a02dd2af653b09e378c4
export STARDEW_MODS_SOURCE="$(cd ../StardewMods-debugmode && pwd)"
# Set this to the folder containing Stardew Valley.dll and the SMAPI files.
export STARDEW_GAME_PATH=/path/to/StardewValley
dotnet build embedded_mods/DebugMode/DebugMode.csproj -c Release \
  "-p:GamePath=$STARDEW_GAME_PATH"
```

The project does not deploy into the game or create a mod ZIP automatically.
The macOS packaging script can stage the output when both prerequisites are
present. A package built without them does not include DebugMode.
