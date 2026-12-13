#!/bin/sh
# Called by the desktop after it has validated and acquired the update source.
# The last argument is the read-only mount point, empty for a local .app.
set -eu

pid=$1
target=$2
source=$3
mount_point=$4
stage=
retained=

detach_source() {
    if [ -n "$mount_point" ]; then
        hdiutil detach -quiet "$mount_point" || return 1
        rmdir "$mount_point" 2>/dev/null || true
        mount_point=
    fi
}

cleanup() {
    detach_source || true
    if [ -n "$stage" ] && [ -z "$retained" ]; then
        rm -rf "$stage"
    fi
}

report() {
    recovery=$1
    # Also print the path in case the graphical session cannot show a dialog.
    printf '%s\n' "JunimoBOX could not install the update. The previous app and its data were kept at: $recovery" >&2
    if [ "${2:-}" != keep-open ]; then
        open -a "$recovery" >/dev/null 2>&1 || true
    fi
    osascript - "$recovery" >/dev/null 2>&1 <<'APPLESCRIPT' || true
on run argv
    set recoveryPath to item 1 of argv
    display alert "JunimoBOX 更新未安装 / Update not installed" message ("原应用与数据已保留 / Previous app and data kept at:" & return & recoveryPath)
end run
APPLESCRIPT
}

fail() {
    report "$target"
    exit 1
}

trap cleanup 0
while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done

# One recoverable predecessor per app. Never remove an existing transaction
# automatically: it may hold the only copy after a failed rollback.
app_name=${target##*/}
pending="$target.junimobox-update"
if ! mkdir -m 700 "$pending"; then
    [ ! -d "$pending/previous/$app_name" ] || report "$pending/previous/$app_name" keep-open
    exit 1
fi
stage="$pending"
candidate="$stage/staged/$app_name"
old="$stage/previous/$app_name"
mkdir -p "$stage/staged" "$stage/previous" || fail
ditto "$source" "$candidate" || fail
detach_source || fail
for bundle in "$candidate" "$target"; do
    [ -d "$bundle/Contents/MacOS" ] &&
        [ ! -L "$bundle" ] &&
        [ ! -L "$bundle/Contents" ] &&
        [ ! -L "$bundle/Contents/MacOS" ] || fail
done

layout=Contents/MacOS/JunimoBoxData
source_data="$target/$layout"
target_data="$candidate/$layout"
# Never import another bundle's portable profile or follow a source link.
if [ -e "$target_data" ] || [ -L "$target_data" ]; then fail; fi
if [ -e "$source_data" ] || [ -L "$source_data" ]; then
    [ -d "$source_data" ] && [ ! -L "$source_data" ] || fail
    # Copy first: interruption, disk-full, or any later rename failure never
    # removes the last copy. Legacy data next to the .app stays untouched.
    ditto "$source_data" "$target_data" || fail
fi

# Lease the acknowledgement to this transaction; stat/open success alone is
# not proof that the new app booted. Only the freshly launched app knows it.
token_path=$(mktemp "$stage/token.XXXXXXXX") || fail
token=${token_path##*.}
printf '%s\n' "$token" > "$stage/launch-token" || fail
mv "$target" "$old" || fail
retained=1
if [ -e "$target" ] || [ -L "$target" ] || ! mv "$candidate" "$target"; then
    if [ ! -e "$target" ] && [ ! -L "$target" ] && mv "$old" "$target"; then
        retained=
        fail
    fi
    # A target conflict or second failure must not authorize deletion of old.
    report "$old"
    exit 1
fi
# Keep the predecessor if launch is refused or if the new app cannot draw
# an initial frame. Avoid starting two copies on a slow, unacknowledged launch.
if ! open -n -a "$target" --args "--junimobox-update-ready=$token"; then
    report "$old"
    exit 1
fi
for tick in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30; do
    [ -f "$stage/ready" ] && break
    sleep 1
done
if [ ! -f "$stage/ready" ]; then
    report "$old" keep-open
    exit 1
fi
retained=
LSREG=/System/Library/Frameworks/CoreServices.framework/Support/lsregister
# The usual path includes Versions/A on modern macOS.
if [ ! -x "$LSREG" ]; then
    LSREG=/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Support/lsregister
fi
if [ -x "$LSREG" ] && [ -d "$target/Contents/Helpers/JunimoBoxNxmHandler.app" ]; then
    "$LSREG" -f "$target/Contents/Helpers/JunimoBoxNxmHandler.app" || true
fi
