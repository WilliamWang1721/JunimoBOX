#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

APP_NAME="JunimoBox"
BIN_NAME="junimobox"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/$APP_NAME.app"
HELPER_APP="$APP_BUNDLE/Contents/Helpers/JunimoBoxNxmHandler.app"
DMG_STAGING="$DIST_DIR/dmg_staging"
ARCH="$(uname -m)"
DMG_PATH="$DIST_DIR/${APP_NAME}-${ARCH}.dmg"

cargo build --release

rm -rf "$APP_BUNDLE" "$DMG_STAGING" "$DMG_PATH"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources" "$APP_BUNDLE/Contents/Helpers"

cp "target/release/$BIN_NAME" "$APP_BUNDLE/Contents/MacOS/$BIN_NAME"
cp "assets/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
APP_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
# macOS bundle versions must be plain dotted numbers, so drop a -preview.N style suffix here
PLIST_VERSION="${APP_VERSION%%-*}"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $PLIST_VERSION" "$APP_BUNDLE/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $PLIST_VERSION" "$APP_BUNDLE/Contents/Info.plist"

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
        do shell script "open -a JunimoBox"
    end try
end open location
APPLESCRIPT
  osacompile -o "$HELPER_APP" "$TMP_SCPT"
  rm -f "$TMP_SCPT"

  /usr/libexec/PlistBuddy -c "Add :LSBackgroundOnly bool true" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleDisplayName string JunimoBox" "$HELPER_APP/Contents/Info.plist" 2>/dev/null || true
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


# Build & bundle unified JunimoBox.Companion SMAPI mod if dotnet SDK is available
if command -v dotnet >/dev/null && [ -f "companion_mod/JunimoBox.Companion.csproj" ]; then
  echo "Building unified JunimoBox.Companion..."
  if dotnet build companion_mod/JunimoBox.Companion.csproj -c Release; then
    mkdir -p "$APP_BUNDLE/Contents/Resources/Companion"
    cp companion_mod/bin/Release/net6.0/JunimoBox.Companion.dll "$APP_BUNDLE/Contents/Resources/Companion/" 2>/dev/null || true
    cp companion_mod/manifest.json "$APP_BUNDLE/Contents/Resources/Companion/"
    cp companion_mod/THIRD_PARTY_NOTICES.md "$APP_BUNDLE/Contents/Resources/Companion/"
  fi
fi

if command -v dotnet >/dev/null && [ -f "embedded_mods/Profiler/Profiler.csproj" ]; then
  echo "Building embedded MIT Profiler..."
  if dotnet build embedded_mods/Profiler/Profiler.csproj -c Release; then
    mkdir -p "$APP_BUNDLE/Contents/Resources/Profiler"
    cp -R embedded_mods/Profiler/bin/Release/net6.0/* "$APP_BUNDLE/Contents/Resources/Profiler/" 2>/dev/null || true
    cp embedded_mods/Profiler/manifest.json "$APP_BUNDLE/Contents/Resources/Profiler/"
  fi
fi

if command -v dotnet >/dev/null && [ -f "embedded_mods/DebugMode/DebugMode.csproj" ]; then
  echo "Building embedded MIT DebugMode..."
  if dotnet build embedded_mods/DebugMode/DebugMode.csproj -c Release; then
    mkdir -p "$APP_BUNDLE/Contents/Resources/DebugMode"
    cp -R embedded_mods/DebugMode/bin/Release/net6.0/* "$APP_BUNDLE/Contents/Resources/DebugMode/" 2>/dev/null || true
    cp embedded_mods/DebugMode/manifest.json "$APP_BUNDLE/Contents/Resources/DebugMode/"
  fi
fi


if command -v go >/dev/null && [ -f "tsnet_helper/main.go" ]; then
  echo "Building optional embedded Tailscale tsnet sidecar..."
  (cd tsnet_helper && go build -ldflags="-s -w" -o "$APP_BUNDLE/Contents/MacOS/junimobox-tsnet" .) || true
fi

if [ -d "themes/minimal-shadcn/dist" ]; then
  mkdir -p "$APP_BUNDLE/Contents/Resources/themes/minimal-shadcn"
  cp -R themes/minimal-shadcn/dist "$APP_BUNDLE/Contents/Resources/themes/minimal-shadcn/"
  cp themes/minimal-shadcn/theme.json "$APP_BUNDLE/Contents/Resources/themes/minimal-shadcn/"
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

mkdir -p "$DMG_STAGING"
cp -R "$APP_BUNDLE" "$DMG_STAGING/"
ln -s /Applications "$DMG_STAGING/Applications"

hdiutil create -volname "$APP_NAME" -srcfolder "$DMG_STAGING" -ov -format UDZO "$DMG_PATH" >/dev/null
rm -rf "$DMG_STAGING"

echo "Built: $APP_BUNDLE"
echo "Built: $DMG_PATH"
