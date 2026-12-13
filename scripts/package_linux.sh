#!/usr/bin/env bash
# Build Linux x86_64/aarch64 portable .tar.gz and SteamOS-compatible .AppImage.
#
# Environment toggles (optional):
#   SKIP_CARGO_BUILD=1   Reuse existing target/release/junimobox binary
#   REQUIRE_APPIMAGE=1   Fail if appimagetool is unavailable (used in CI)
#   REQUIRE_COMPANION=1  Fail if a compatible Companion DLL cannot be included
#   JUNIMO_REQUIRE_FRESH_COMPANION=1  Require the verified release artifact (no fallback)
#   INCLUDE_EXPERIMENTAL_TSNET=1  Bundle the login/status-only test sidecar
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
ARCH="$(uname -m)"
DIST_DIR="$ROOT_DIR/dist"
STAGE_DIR="$DIST_DIR/${APP_NAME}-Linux-${ARCH}"
TARBALL="$DIST_DIR/${APP_NAME}-Linux-${ARCH}.tar.gz"
APPDIR="$DIST_DIR/${APP_NAME}.AppDir"
APPIMAGE="$DIST_DIR/${APP_NAME}-${ARCH}.AppImage"

if [ "${SKIP_CARGO_BUILD:-0}" != "1" ]; then
  cargo build --release --locked
fi

if [ ! -f "target/release/$BIN_NAME" ]; then
  echo "error: target/release/$BIN_NAME not found" >&2
  exit 1
fi
if [ -n "$RELEASE_COMPANION_DLL" ]; then
  python3 scripts/check_embedded_companion.py "target/release/$BIN_NAME" "$JUNIMO_COMPANION_ARTIFACT_DIR"
fi

rm -rf "$STAGE_DIR" "$TARBALL" "$APPDIR" "$APPIMAGE"
mkdir -p "$STAGE_DIR"

cp "target/release/$BIN_NAME" "$STAGE_DIR/$APP_NAME"
chmod +x "$STAGE_DIR/$APP_NAME"
[ -f "assets/AppIcon.png" ] && cp "assets/AppIcon.png" "$STAGE_DIR/AppIcon.png"
[ -f "CHANGELOG.md" ] && cp "CHANGELOG.md" "$STAGE_DIR/CHANGELOG.md"
cp LICENSE THIRD_PARTY_NOTICES.md "$STAGE_DIR/"
if [ "${JUNIMO_REQUIRE_BUNDLED_FFMPEG:-0}" = "1" ] || [ -d target/ffmpeg-bundle ]; then
  python3 scripts/check_live_photo_ffmpeg.py target/ffmpeg-bundle
  cp -R target/ffmpeg-bundle "$STAGE_DIR/FFmpeg"
fi


if [ "${INCLUDE_EXPERIMENTAL_TSNET:-0}" = "1" ] && [[ "$(go env GOVERSION 2>/dev/null || true)" == go1.* ]]; then
  if ! (cd tsnet_helper && CGO_ENABLED=0 go build -mod=readonly -trimpath -ldflags="-s -w" -o "$STAGE_DIR/junimobox-tsnet" .); then
    echo "Warning: optional tsnet helper did not build; system Tailscale remains available." >&2
  fi
fi

COMPANION_STAGE="$STAGE_DIR/Companion"
mkdir -p "$COMPANION_STAGE/src"
cp companion_mod/{JunimoBox.Companion.csproj,ModEntry.cs,IGenericModConfigMenuApi.cs,manifest.json,THIRD_PARTY_NOTICES.md} "$COMPANION_STAGE/src/"
cp companion_mod/THIRD_PARTY_NOTICES.md "$COMPANION_STAGE/"
COMPANION_MANIFEST_SRC="companion_mod/manifest.json"
COMPANION_DLL_SRC="$RELEASE_COMPANION_DLL"
COMPANION_BUILD_ARGS=()
if [ -n "${STARDEW_GAME_PATH:-}" ]; then
  COMPANION_BUILD_ARGS+=("-p:GamePath=$STARDEW_GAME_PATH")
fi
if [ -z "$COMPANION_DLL_SRC" ] && command -v dotnet >/dev/null 2>&1 && dotnet build companion_mod/JunimoBox.Companion.csproj -c Release "${COMPANION_BUILD_ARGS[@]}"; then
  candidate=companion_mod/bin/Release/net6.0/JunimoBox.Companion.dll
  if python3 scripts/check_companion_dll.py "$candidate"; then COMPANION_DLL_SRC="$candidate"; fi
fi
if [ -z "$COMPANION_DLL_SRC" ]; then
  candidate=companion_mod/prebuilt/JunimoBox.Companion.dll
  if [ -f "$candidate" ] && [ -f "companion_mod/prebuilt/manifest.json" ] && python3 scripts/check_companion_dll.py "$candidate"; then
    COMPANION_DLL_SRC="$candidate"
    COMPANION_MANIFEST_SRC="companion_mod/prebuilt/manifest.json"
  fi
fi
cp "$COMPANION_MANIFEST_SRC" "$COMPANION_STAGE/manifest.json"
if [ -n "$COMPANION_DLL_SRC" ]; then
  cp "$COMPANION_DLL_SRC" "$COMPANION_STAGE/JunimoBox.Companion.dll"
elif [ "${REQUIRE_COMPANION:-0}" = "1" ]; then
  echo "error: required compatible Companion DLL not found (set STARDEW_GAME_PATH for source build)" >&2
  exit 1
else
  echo "Warning: Companion source included, but no compatible DLL (bundled file was rejected or unavailable)." >&2
fi

if [ -d "themes/minimal-shadcn/dist" ]; then
  mkdir -p "$STAGE_DIR/themes/minimal-shadcn"
  cp -R themes/minimal-shadcn/dist "$STAGE_DIR/themes/minimal-shadcn/"
  cp themes/minimal-shadcn/theme.json "$STAGE_DIR/themes/minimal-shadcn/"
fi

cat > "$STAGE_DIR/junimobox.desktop" << 'DESKTOP'
[Desktop Entry]
Version=1.0
Type=Application
Name=JunimoBOX
GenericName=Stardew Valley Mod Manager
Comment=Stardew Valley Mod Manager, Perfection Tracker, Live Companion & P2P Co-op
Exec=JunimoBOX %u
Icon=junimobox
Terminal=false
Categories=Game;Utility;
Keywords=Stardew Valley;SMAPI;Mod Manager;Nexus;Steam Deck;
MimeType=x-scheme-handler/nxm;
StartupNotify=true
StartupWMClass=JunimoBOX
DESKTOP

cat > "$STAGE_DIR/install.sh" << 'INSTALL'
#!/usr/bin/env bash
# User-space installer (writes only under $HOME; safe for SteamOS read-only rootfs).
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$BIN_DIR" "$DATA_HOME/applications" "$DATA_HOME/icons/hicolor/256x256/apps"
install -m 755 "$DIR/JunimoBOX" "$BIN_DIR/JunimoBOX"
mkdir -p "$DATA_HOME/junimobox"
install -m 644 "$DIR/LICENSE" "$DIR/THIRD_PARTY_NOTICES.md" "$DATA_HOME/junimobox/"
[ -f "$DIR/junimobox-tsnet" ] && install -m 755 "$DIR/junimobox-tsnet" "$BIN_DIR/junimobox-tsnet"
if [ -d "$DIR/FFmpeg" ]; then
  mkdir -p "$BIN_DIR/FFmpeg"
  cp -R "$DIR/FFmpeg/." "$BIN_DIR/FFmpeg/"
fi
if [ -d "$DIR/Companion" ]; then
  mkdir -p "$BIN_DIR/Companion" "$DATA_HOME/junimobox/Companion"
  cp -R "$DIR/Companion/." "$BIN_DIR/Companion/"
  cp -R "$DIR/Companion/." "$DATA_HOME/junimobox/Companion/"
fi
[ -d "$DIR/themes" ] && mkdir -p "$BIN_DIR/themes" && cp -R "$DIR/themes/." "$BIN_DIR/themes/"
[ -f "$DIR/AppIcon.png" ] && install -m 644 "$DIR/AppIcon.png" "$DATA_HOME/icons/hicolor/256x256/apps/junimobox.png"
awk -v exec_line="Exec=\"$BIN_DIR/JunimoBOX\" %u" '/^Exec=/{print exec_line; next} {print}' "$DIR/junimobox.desktop" > "$DATA_HOME/applications/junimobox.desktop"
xdg-mime default junimobox.desktop x-scheme-handler/nxm 2>/dev/null || true
update-desktop-database "$DATA_HOME/applications" 2>/dev/null || true
echo "Installed JunimoBOX to $BIN_DIR/JunimoBOX"
INSTALL
chmod +x "$STAGE_DIR/install.sh"

tar -czf "$TARBALL" -C "$DIST_DIR" "${APP_NAME}-Linux-${ARCH}"
echo "Built $TARBALL"

if command -v appimagetool >/dev/null 2>&1; then
  mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
    "$APPDIR/usr/share/metainfo"

  mkdir -p "$APPDIR/usr/share/doc/junimobox"
  cp "$STAGE_DIR/LICENSE" "$STAGE_DIR/THIRD_PARTY_NOTICES.md" "$APPDIR/usr/share/doc/junimobox/"
  cp "$STAGE_DIR/$APP_NAME" "$APPDIR/usr/bin/$APP_NAME"
  chmod +x "$APPDIR/usr/bin/$APP_NAME"
  [ -f "$STAGE_DIR/junimobox-tsnet" ] && cp "$STAGE_DIR/junimobox-tsnet" "$APPDIR/usr/bin/junimobox-tsnet"
  [ -f "$STAGE_DIR/CHANGELOG.md" ] && cp "$STAGE_DIR/CHANGELOG.md" "$APPDIR/usr/bin/CHANGELOG.md"
  [ -d "$STAGE_DIR/FFmpeg" ] && cp -R "$STAGE_DIR/FFmpeg" "$APPDIR/usr/bin/FFmpeg"
  [ -d "$STAGE_DIR/Companion" ] && cp -R "$STAGE_DIR/Companion" "$APPDIR/usr/bin/Companion"
  [ -d "$STAGE_DIR/themes" ] && cp -R "$STAGE_DIR/themes" "$APPDIR/usr/bin/themes"

  if [ -f "assets/AppIcon.png" ]; then
    cp "assets/AppIcon.png" "$APPDIR/junimobox.png"
    cp "assets/AppIcon.png" "$APPDIR/.DirIcon"
    cp "assets/AppIcon.png" "$APPDIR/usr/bin/AppIcon.png"
    cp "assets/AppIcon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/junimobox.png"
  fi

  cp "$STAGE_DIR/junimobox.desktop" "$APPDIR/junimobox.desktop"
  cp "$STAGE_DIR/junimobox.desktop" "$APPDIR/usr/share/applications/junimobox.desktop"
  if [ -f "packaging/flatpak/io.github.williamwang1721.JunimoBox.metainfo.xml" ]; then
    cp "packaging/flatpak/io.github.williamwang1721.JunimoBox.metainfo.xml" \
      "$APPDIR/usr/share/metainfo/io.github.williamwang1721.JunimoBox.metainfo.xml"
  fi

  cat > "$APPDIR/AppRun" << 'APPRUN'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
export XDG_DATA_DIRS="$HERE/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "$HERE/usr/bin/JunimoBOX" "$@"
APPRUN
  chmod +x "$APPDIR/AppRun"

  # APPIMAGE_EXTRACT_AND_RUN=1 allows building cleanly on Ubuntu CI/container runners without FUSE.
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" appimagetool --no-appstream "$APPDIR" "$APPIMAGE"
  chmod +x "$APPIMAGE"
  rm -rf "$APPDIR"
  echo "Built $APPIMAGE"
else
  if [ "${REQUIRE_APPIMAGE:-0}" = "1" ]; then
    echo "error: appimagetool is required when REQUIRE_APPIMAGE=1" >&2
    exit 1
  fi
  echo "note: appimagetool not found on PATH; skipped .AppImage build (only .tar.gz built)"
fi
