#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

APP_NAME="JunimoBOX"
BIN_NAME="junimobox"
ARCH="$(uname -m)"
DIST_DIR="$ROOT_DIR/dist"
STAGE_DIR="$DIST_DIR/${APP_NAME}-Linux-${ARCH}"
TARBALL="$DIST_DIR/${APP_NAME}-Linux-${ARCH}.tar.gz"
APPDIR="$DIST_DIR/${APP_NAME}.AppDir"
APPIMAGE="$DIST_DIR/${APP_NAME}-${ARCH}.AppImage"

cargo build --release --locked

rm -rf "$STAGE_DIR" "$TARBALL" "$APPDIR" "$APPIMAGE"
mkdir -p "$STAGE_DIR"

cp "target/release/$BIN_NAME" "$STAGE_DIR/$APP_NAME"
chmod +x "$STAGE_DIR/$APP_NAME"
[ -f "assets/AppIcon.png" ] && cp "assets/AppIcon.png" "$STAGE_DIR/AppIcon.png"
[ -f "CHANGELOG.md" ] && cp "CHANGELOG.md" "$STAGE_DIR/CHANGELOG.md"

if [ -d "tsnet_helper" ] && command -v go >/dev/null 2>&1; then
  (cd tsnet_helper && CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o "$STAGE_DIR/junimobox-tsnet" .) || true
fi

COMPANION_DLL_SRC=""
if command -v dotnet >/dev/null 2>&1 && [ -f "companion_mod/JunimoBox.Companion.csproj" ]; then
  if dotnet build companion_mod/JunimoBox.Companion.csproj -c Release; then
    [ -f "companion_mod/bin/Release/net6.0/JunimoBox.Companion.dll" ] && COMPANION_DLL_SRC="companion_mod/bin/Release/net6.0/JunimoBox.Companion.dll"
  fi
fi
if [ -z "$COMPANION_DLL_SRC" ] && [ -f "companion_mod/prebuilt/JunimoBox.Companion.dll" ]; then
  COMPANION_DLL_SRC="companion_mod/prebuilt/JunimoBox.Companion.dll"
fi
if [ -n "$COMPANION_DLL_SRC" ]; then
  mkdir -p "$STAGE_DIR/Companion"
  cp "$COMPANION_DLL_SRC" "$STAGE_DIR/Companion/JunimoBox.Companion.dll"
  cp companion_mod/manifest.json "$STAGE_DIR/Companion/"
  cp companion_mod/THIRD_PARTY_NOTICES.md "$STAGE_DIR/Companion/"
fi

if [ -d "themes/minimal-shadcn/dist" ]; then
  mkdir -p "$STAGE_DIR/themes/minimal-shadcn"
  cp -R themes/minimal-shadcn/dist "$STAGE_DIR/themes/minimal-shadcn/"
  cp themes/minimal-shadcn/theme.json "$STAGE_DIR/themes/minimal-shadcn/"
fi

cat > "$STAGE_DIR/junimobox.desktop" << 'DESKTOP'
[Desktop Entry]
Type=Application
Name=JunimoBOX
Comment=Stardew Valley Mod Manager, Perfection Tracker & P2P Co-op
Exec=JunimoBOX %u
Icon=junimobox
Terminal=false
Categories=Game;Utility;
MimeType=x-scheme-handler/nxm;
StartupWMClass=JunimoBOX
DESKTOP

cat > "$STAGE_DIR/install.sh" << 'INSTALL'
#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$BIN_DIR" "$DATA_HOME/applications" "$DATA_HOME/icons/hicolor/256x256/apps"
install -m 755 "$DIR/JunimoBOX" "$BIN_DIR/JunimoBOX"
[ -f "$DIR/junimobox-tsnet" ] && install -m 755 "$DIR/junimobox-tsnet" "$BIN_DIR/junimobox-tsnet"
[ -d "$DIR/Companion" ] && mkdir -p "$DATA_HOME/junimobox/Companion" && cp -R "$DIR/Companion/." "$DATA_HOME/junimobox/Companion/"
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
  mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
  cp "$STAGE_DIR/$APP_NAME" "$APPDIR/usr/bin/$APP_NAME"
  [ -f "$STAGE_DIR/junimobox-tsnet" ] && cp "$STAGE_DIR/junimobox-tsnet" "$APPDIR/usr/bin/junimobox-tsnet"
  [ -d "$STAGE_DIR/Companion" ] && cp -R "$STAGE_DIR/Companion" "$APPDIR/usr/bin/Companion"
  if [ -f "assets/AppIcon.png" ]; then
    cp "assets/AppIcon.png" "$APPDIR/junimobox.png"
    cp "assets/AppIcon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/junimobox.png"
  fi
  cp "$STAGE_DIR/junimobox.desktop" "$APPDIR/junimobox.desktop"
  cat > "$APPDIR/AppRun" << 'APPRUN'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/JunimoBOX" "$@"
APPRUN
  chmod +x "$APPDIR/AppRun"
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" appimagetool --no-appstream "$APPDIR" "$APPIMAGE"
  rm -rf "$APPDIR"
  echo "Built $APPIMAGE"
fi
