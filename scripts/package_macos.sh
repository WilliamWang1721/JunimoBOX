#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

RELEASE_COMPANION_DLL=""
if [ "${JUNIMO_REQUIRE_FRESH_COMPANION:-0}" = "1" ]; then
  : "${JUNIMO_COMPANION_ARTIFACT_DIR:?Missing source-built Companion artifact directory}"
  : "${JUNIMO_COMPANION_EXPECTED_COMMIT:?Missing Companion source commit}"
  python3 scripts/release_companion.py verify "$JUNIMO_COMPANION_ARTIFACT_DIR" "$JUNIMO_COMPANION_EXPECTED_COMMIT"
  RELEASE_COMPANION_DLL="$JUNIMO_COMPANION_ARTIFACT_DIR/JunimoBox.Companion.dll"
fi

APP_NAME="JunimoBOX"
BIN_NAME="junimobox"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/$APP_NAME.app"
HELPER_APP="$APP_BUNDLE/Contents/Helpers/JunimoBoxNxmHandler.app"
DMG_STAGING="$DIST_DIR/dmg_staging"
ARCH="$(uname -m)"
DMG_RW="$DIST_DIR/${APP_NAME}-${ARCH}-rw.dmg"
DMG_PATH="$DIST_DIR/${APP_NAME}-${ARCH}.dmg"

cargo build --release --locked
if [ -n "$RELEASE_COMPANION_DLL" ]; then
  python3 scripts/check_embedded_companion.py "target/release/$BIN_NAME" "$JUNIMO_COMPANION_ARTIFACT_DIR"
fi

rm -rf "$APP_BUNDLE" "$DMG_STAGING" "$DMG_RW" "$DMG_PATH"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources" "$APP_BUNDLE/Contents/Helpers"

cp "target/release/$BIN_NAME" "$APP_BUNDLE/Contents/MacOS/$BIN_NAME"
cp "assets/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
cp -R "assets/macos/zh-Hans.lproj" "$APP_BUNDLE/Contents/Resources/"
cp LICENSE THIRD_PARTY_NOTICES.md "$APP_BUNDLE/Contents/Resources/"
if [ "${JUNIMO_REQUIRE_BUNDLED_FFMPEG:-0}" = "1" ] || [ -d target/ffmpeg-bundle ]; then
  python3 scripts/check_live_photo_ffmpeg.py target/ffmpeg-bundle
  cp -R target/ffmpeg-bundle "$APP_BUNDLE/Contents/Resources/FFmpeg"
fi

APP_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
# macOS bundle versions must be plain dotted numbers, so drop a -preview.N style suffix here
PLIST_VERSION="${APP_VERSION%%-*}"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $PLIST_VERSION" "$APP_BUNDLE/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $PLIST_VERSION" "$APP_BUNDLE/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName $APP_NAME" "$APP_BUNDLE/Contents/Info.plist" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Set :CFBundleName $APP_NAME" "$APP_BUNDLE/Contents/Info.plist" 2>/dev/null || true

if [ -f "assets/AppIcon.png" ] && command -v sips >/dev/null && command -v iconutil >/dev/null; then
  ICONSET="$DIST_DIR/AppIcon.iconset"
  rm -rf "$ICONSET"
  mkdir -p "$ICONSET"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "assets/AppIcon.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "assets/AppIcon.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
  rm -rf "$ICONSET"
fi

# Build dedicated native macOS AppleEvent nxm:// URL scheme handler
# Writes to space-free ~/.junimobox_nxm_queue.txt (works in BOTH Portable & Native mode!)
if command -v osacompile >/dev/null; then
  TMP_SCPT="$DIST_DIR/nxm_handler.applescript"
  cat > "$TMP_SCPT" << 'APPLESCRIPT'
on open location this_URL
    do shell script "printf '%s\n' " & quoted form of this_URL & " >> \"$HOME/.junimobox_nxm_queue.txt\""
    try
        do shell script "open -a JunimoBOX"
    end try
end open location
APPLESCRIPT
  osacompile -o "$HELPER_APP" "$TMP_SCPT"
  rm -f "$TMP_SCPT"

  /usr/libexec/PlistBuddy -c "Add :LSBackgroundOnly bool true" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleDisplayName string JunimoBOX" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleIdentifier string com.junimobox.nxmhandler" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || /usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier com.junimobox.nxmhandler" "$HELPER_APP/Contents/Info.plist"
  /usr/libexec/PlistBuddy -c "Add :CFBundleURLTypes array" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleURLTypes:0 dict" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleURLTypes:0:CFBundleURLName string Nexus Mods Link" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleURLTypes:0:CFBundleURLSchemes array" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleURLTypes:0:CFBundleURLSchemes:0 string nxm" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  if [ -f "$APP_BUNDLE/Contents/Resources/AppIcon.icns" ]; then
    mkdir -p "$HELPER_APP/Contents/Resources"
    cp "$APP_BUNDLE/Contents/Resources/AppIcon.icns" "$HELPER_APP/Contents/Resources/AppIcon.icns"
    /usr/libexec/PlistBuddy -c "Add :CFBundleIconFile string AppIcon.icns" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || /usr/libexec/PlistBuddy -c "Set :CFBundleIconFile AppIcon.icns" "$HELPER_APP/Contents/Info.plist"
  fi
  codesign --force --deep --sign - "$HELPER_APP"
fi

# Build & bundle unified JunimoBox.Companion SMAPI mod (with prebuilt fallback for CI runners without Stardew Valley)
DOTNET_BIN="$(command -v dotnet || true)"
if [ -z "$DOTNET_BIN" ] && [ -x "/opt/homebrew/bin/dotnet" ]; then DOTNET_BIN="/opt/homebrew/bin/dotnet"; fi
if [ -z "$DOTNET_BIN" ] && [ -x "/usr/local/share/dotnet/dotnet" ]; then DOTNET_BIN="/usr/local/share/dotnet/dotnet"; fi

COMPANION_DLL_SRC="$RELEASE_COMPANION_DLL"
COMPANION_MANIFEST_SRC="companion_mod/manifest.json"
GAME_PATH_ARG="" # Also used by DebugMode below, including strict release mode.
if [ -z "$COMPANION_DLL_SRC" ] && [ -n "$DOTNET_BIN" ] && [ -f "companion_mod/JunimoBox.Companion.csproj" ]; then
  for candidate_game in     "${STARDEW_GAME_PATH:-}"     "$HOME/Library/Application Support/Steam/steamapps/common/Stardew Valley/Contents/MacOS"     "/Applications/Stardew Valley.app/Contents/MacOS" \
    /Volumes/*/SteamLibrary/steamapps/common/"Stardew Valley"/Contents/MacOS \
    /Volumes/*/Steam/steamapps/common/"Stardew Valley"/Contents/MacOS; do
    if [ -n "$candidate_game" ] && [ -f "$candidate_game/Stardew Valley.dll" ]; then
      GAME_PATH_ARG="-p:GamePath=$candidate_game"
      break
    fi
  done
  echo "Building unified JunimoBox.Companion..."
  if "$DOTNET_BIN" build companion_mod/JunimoBox.Companion.csproj -c Release ${GAME_PATH_ARG:+"$GAME_PATH_ARG"}; then
    candidate=companion_mod/bin/Release/net6.0/JunimoBox.Companion.dll
    if python3 scripts/check_companion_dll.py "$candidate"; then COMPANION_DLL_SRC="$candidate"; fi
  else
    echo "Warning: live dotnet build of JunimoBox.Companion failed (Stardew Valley not found on build host); checking prebuilt DLL..."
  fi
fi
if [ -z "$COMPANION_DLL_SRC" ]; then
  candidate=companion_mod/prebuilt/JunimoBox.Companion.dll
  if [ -f "$candidate" ] && [ -f "companion_mod/prebuilt/manifest.json" ] && python3 scripts/check_companion_dll.py "$candidate"; then
    COMPANION_DLL_SRC="$candidate"
    COMPANION_MANIFEST_SRC="companion_mod/prebuilt/manifest.json"
  fi
fi
mkdir -p "$APP_BUNDLE/Contents/Resources/Companion/src"
cp companion_mod/JunimoBox.Companion.csproj companion_mod/ModEntry.cs companion_mod/IGenericModConfigMenuApi.cs companion_mod/manifest.json companion_mod/THIRD_PARTY_NOTICES.md "$APP_BUNDLE/Contents/Resources/Companion/src/" 2>/dev/null || true
cp "$COMPANION_MANIFEST_SRC" "$APP_BUNDLE/Contents/Resources/Companion/manifest.json"
cp companion_mod/THIRD_PARTY_NOTICES.md "$APP_BUNDLE/Contents/Resources/Companion/"
if [ -n "$COMPANION_DLL_SRC" ]; then
  cp "$COMPANION_DLL_SRC" "$APP_BUNDLE/Contents/Resources/Companion/JunimoBox.Companion.dll"
elif [ "${REQUIRE_COMPANION:-0}" = "1" ]; then
  echo "error: required compatible Companion DLL not found (set STARDEW_GAME_PATH for source build)" >&2
  exit 1
else
  echo "Warning: Companion source included, but no compatible DLL (bundled file was rejected or unavailable)." >&2
fi

if [ -n "$DOTNET_BIN" ] && [ -f "embedded_mods/Profiler/Profiler.csproj" ]; then
  echo "Building embedded MIT Profiler..."
  if "$DOTNET_BIN" build embedded_mods/Profiler/Profiler.csproj -c Release; then
    mkdir -p "$APP_BUNDLE/Contents/Resources/Profiler"
    cp -R embedded_mods/Profiler/bin/Release/net6.0/* "$APP_BUNDLE/Contents/Resources/Profiler/" 2>/dev/null || true
    cp embedded_mods/Profiler/manifest.json "$APP_BUNDLE/Contents/Resources/Profiler/"
  fi
fi

# DebugMode depends on upstream Common source; use only the matching revision.
if [ -n "$DOTNET_BIN" ] && [ -n "${STARDEW_MODS_SOURCE:-}" ]; then
  DEBUG_UPSTREAM_REV="b2d750f944dff2c0a540a02dd2af653b09e378c4"
  if [ "$(git -C "$STARDEW_MODS_SOURCE" rev-parse HEAD 2>/dev/null)" != "$DEBUG_UPSTREAM_REV" ] ||      [ -n "$(git -C "$STARDEW_MODS_SOURCE" status --porcelain -- Common)" ]; then
    echo "Warning: wanted a clean Pathoschild/StardewMods $DEBUG_UPSTREAM_REV checkout for DebugMode; skipped." >&2
  elif "$DOTNET_BIN" build embedded_mods/DebugMode/DebugMode.csproj -c Release ${GAME_PATH_ARG:+"$GAME_PATH_ARG"} &&        [ -f "embedded_mods/DebugMode/bin/Release/net6.0/DebugMode.dll" ]; then
    mkdir -p "$APP_BUNDLE/Contents/Resources/DebugMode"
    cp -R embedded_mods/DebugMode/bin/Release/net6.0/. "$APP_BUNDLE/Contents/Resources/DebugMode/"
    cp -R embedded_mods/DebugMode/{manifest.json,assets,i18n} "$APP_BUNDLE/Contents/Resources/DebugMode/"
    cp "$STARDEW_MODS_SOURCE/LICENSE" "$APP_BUNDLE/Contents/Resources/DebugMode/LICENSE"
  else
    echo "Warning: DebugMode build failed; see embedded_mods/DebugMode/BUILDING.md." >&2
  fi
fi

if [ "${INCLUDE_EXPERIMENTAL_TSNET:-0}" = "1" ] && [[ "$(go env GOVERSION 2>/dev/null || true)" == go1.* ]]; then
  echo "Building optional embedded Tailscale tsnet sidecar..."
  if ! (cd tsnet_helper && CGO_ENABLED=0 go build -mod=readonly -trimpath -ldflags="-s -w" -o "$APP_BUNDLE/Contents/MacOS/junimobox-tsnet" .); then
    echo "Warning: optional tsnet helper did not build; system Tailscale remains available." >&2
  fi
fi

if [ -d "themes/minimal-shadcn/dist" ]; then
  mkdir -p "$APP_BUNDLE/Contents/Resources/themes/minimal-shadcn"
  cp -R themes/minimal-shadcn/dist "$APP_BUNDLE/Contents/Resources/themes/minimal-shadcn/"
  cp themes/minimal-shadcn/theme.json "$APP_BUNDLE/Contents/Resources/themes/minimal-shadcn/"
fi

if [ -x "$APP_BUNDLE/Contents/Resources/FFmpeg/ffmpeg" ]; then
  codesign --force --sign - "$APP_BUNDLE/Contents/Resources/FFmpeg/ffmpeg"
fi
touch "$APP_BUNDLE"
codesign --force --deep --sign - "$APP_BUNDLE"

# Unregister any stale main-app nxm claim and register the dedicated AppleEvent helper
LSREG="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [ -x "$LSREG" ]; then
  "$LSREG" -f "$APP_BUNDLE" || true
  if [ -d "$HELPER_APP" ]; then
    "$LSREG" -f "$HELPER_APP" || true
  fi
fi

# ==============================================================================
# Beautified macOS DMG packaging:
#   - /Applications alias
#   - Stardew pixel-art guide background (.background/dmg_background.png)
#   - Custom volume icon (.VolumeIcon.icns + custom icon attribute)
#   - Auto-positioned Finder icon layout (works locally & on GitHub Actions)
# ==============================================================================
mkdir -p "$DMG_STAGING/.background"
cp -R "$APP_BUNDLE" "$DMG_STAGING/"
ln -s /Applications "$DMG_STAGING/Applications"

if command -v python3 >/dev/null && [ -f "scripts/generate_dmg_bg.py" ]; then
  python3 scripts/generate_dmg_bg.py "$DMG_STAGING/.background/dmg_background.png"
fi

if [ -f "$APP_BUNDLE/Contents/Resources/AppIcon.icns" ]; then
  cp "$APP_BUNDLE/Contents/Resources/AppIcon.icns" "$DMG_STAGING/.VolumeIcon.icns"
fi

# Compute generous writable image size (app size + 40 MB headroom)
STAGING_KB="$(du -sk "$DMG_STAGING" | awk '{print $1}')"
DMG_SIZE_MB="$(( (STAGING_KB / 1024) + 40 ))"

# DiskImages on hosted macOS can briefly report a busy resource while
# building the writable image. Retry only that error, from a clean output
# path; a permanent error still fails this job and no checks are skipped.
create_writable_dmg() {
  local attempt log status
  for attempt in 1 2 3; do
    if log="$(LC_ALL=C hdiutil create \
      -volname "$APP_NAME" \
      -srcfolder "$DMG_STAGING" \
      -fs HFS+ \
      -fsargs "-c c=64,a=16,e=16" \
      -format UDRW \
      -size "${DMG_SIZE_MB}m" \
      "$DMG_RW" 2>&1)"; then
      return 0
    else
      status=$?
    fi
    printf '%s\n' "$log" >&2
    if [ "$attempt" -eq 3 ] || [[ "$log" != *"Resource busy"* ]]; then
      return "$status"
    fi
    rm -f -- "$DMG_RW" || return "$status"
    sleep "$((attempt * 3))"
  done
}
create_writable_dmg

MOUNT_DEV=""
MOUNT_DIR=""
cleanup_dmg_mount() {
  if [ -n "$MOUNT_DEV" ]; then
    hdiutil detach "$MOUNT_DEV" -quiet 2>/dev/null || hdiutil detach "$MOUNT_DEV" -force -quiet 2>/dev/null || true
  elif [ -n "$MOUNT_DIR" ] && [ -d "$MOUNT_DIR" ]; then
    hdiutil detach "$MOUNT_DIR" -quiet 2>/dev/null || hdiutil detach "$MOUNT_DIR" -force -quiet 2>/dev/null || true
  fi
}
trap cleanup_dmg_mount EXIT

ATTACH_OUT="$(hdiutil attach -readwrite -noverify -noautoopen "$DMG_RW")"
MOUNT_DEV="$(echo "$ATTACH_OUT" | awk '/Apple_HFS/ {print $1; exit}')"
MOUNT_DIR="$(echo "$ATTACH_OUT" | awk -F'\t' '/\/Volumes\// {print $NF; exit}')"

if [ -n "$MOUNT_DIR" ] && [ -d "$MOUNT_DIR" ]; then
  # Enable custom volume icon bit when SetFile (Xcode CLT) is present
  if [ -f "$MOUNT_DIR/.VolumeIcon.icns" ]; then
    if command -v SetFile >/dev/null; then
      SetFile -a C "$MOUNT_DIR" || true
      SetFile -a V "$MOUNT_DIR/.VolumeIcon.icns" || true
    elif [ -x "/usr/bin/SetFile" ]; then
      /usr/bin/SetFile -a C "$MOUNT_DIR" || true
      /usr/bin/SetFile -a V "$MOUNT_DIR/.VolumeIcon.icns" || true
    fi
  fi

  # Configure Finder window geometry, pixel-art background, and icon positions
  VOL_NAME="$(basename "$MOUNT_DIR")"
  if command -v osascript >/dev/null; then
    osascript <<APPLESCRIPT || true
tell application "Finder"
  tell disk "$VOL_NAME"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {200, 120, 840, 520}
    set viewOptions to the icon view options of container window
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to 112
    set text size of viewOptions to 13
    try
      set background picture of viewOptions to file ".background:dmg_background.png"
    end try
    set position of item "${APP_NAME}.app" of container window to {170, 168}
    set position of item "Applications" of container window to {470, 168}
    close
    open
    update without registering applications
    delay 2
    close
  end tell
end tell
APPLESCRIPT
  fi

  sync
  sleep 1
  if [ -n "$MOUNT_DEV" ]; then
    hdiutil detach "$MOUNT_DEV" -quiet || hdiutil detach "$MOUNT_DEV" -force -quiet || true
  else
    hdiutil detach "$MOUNT_DIR" -quiet || hdiutil detach "$MOUNT_DIR" -force -quiet || true
  fi
fi

# A just-detached image can remain briefly locked by DiskImages/Finder.
# Retry only a transient lock, rebuilding the output; never skip conversion.
convert_release_dmg() {
  local attempt log status
  for attempt in 1 2 3; do
    if log="$(LC_ALL=C hdiutil convert "$DMG_RW" -format UDZO -imagekey zlib-level=9 -ov -o "$DMG_PATH" 2>&1)"; then
      return 0
    else
      status=$?
    fi
    printf '%s\n' "$log" >&2
    if [ "$attempt" -eq 3 ] || [[ "$log" != *"Resource temporarily unavailable"* && "$log" != *"Resource busy"* ]]; then
      return "$status"
    fi
    rm -f -- "$DMG_PATH" || return "$status"
    sleep "$((attempt * 3))"
  done
}
convert_release_dmg
rm -rf "$DMG_STAGING" "$DMG_RW"

echo "Built: $APP_BUNDLE"
echo "Built: $DMG_PATH"
