#!/usr/bin/env bash
# Compile the exact release tree against a locally installed game + SMAPI.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

ARTIFACT_DIR="${1:?Usage: bash scripts/build_release_companion.sh <empty-artifact-dir> <commit>}"
EXPECTED_COMMIT="${2:?Missing expected release commit}"
GAME_DIR="${STARDEW_GAME_PATH:?Set STARDEW_GAME_PATH to the licensed game installation containing SMAPI}"
if [ "$(git rev-parse HEAD)" != "$EXPECTED_COMMIT" ] || [ -n "$(git status --porcelain -- companion_mod)" ]; then
  echo "error: Companion source tree is not the clean release commit" >&2
  exit 1
fi
for reference in "Stardew Valley.dll" StardewModdingAPI.dll; do
  if [ ! -f "$GAME_DIR/$reference" ]; then
    echo "error: missing $reference in STARDEW_GAME_PATH" >&2
    exit 1
  fi
done

mkdir -p "$ARTIFACT_DIR"
if [ -n "$(ls -A "$ARTIFACT_DIR")" ]; then
  echo "error: Companion artifact directory must be empty" >&2
  exit 1
fi
TMP_BUILD="$(mktemp -d)"
trap 'rm -rf "$TMP_BUILD"' EXIT

VERSION="$(python3 -c 'import json; print(json.load(open("companion_mod/manifest.json"))["Version"])')"
dotnet build companion_mod/JunimoBox.Companion.csproj -c Release --nologo --no-incremental \
  "-p:Version=$VERSION" -p:ContinuousIntegrationBuild=true \
  -p:EnableModDeploy=false -p:EnableModZip=false \
  "-p:GamePath=$GAME_DIR" -o "$TMP_BUILD"
# Never copy referenced game assemblies, symbols or other files into the artifact.
cp "$TMP_BUILD/JunimoBox.Companion.dll" "$ARTIFACT_DIR/"
python3 scripts/release_companion.py record "$ARTIFACT_DIR" "$EXPECTED_COMMIT"
