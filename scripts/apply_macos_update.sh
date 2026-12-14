#!/bin/sh
# Called by the desktop after it has validated and acquired the update source.
# The fourth argument is the read-only mount point, empty for a local .app.
# Automatic handoffs pass the running-session lease on stdin until the swap.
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
    exec </dev/null
    recovery=$1
    # Also print the path in case the graphical session cannot show a dialog.
    printf '%s\n' "JunimoBOX could not install the update. The previous app and its data were kept at: $recovery" >&2
    if [ "${2:-}" != keep-open ]; then
        open -a "$recovery" >/dev/null 2>&1 || true
    fi
    extra=${3:-}
    if [ -n "$extra" ]; then
        printf '%s\n' "Data from the incomplete startup was also retained at: $extra" >&2
    fi
    osascript - "$recovery" "$extra" >/dev/null 2>&1 <<'APPLESCRIPT' || true
on run argv
    set recoveryPath to item 1 of argv
    set detail to "原应用与数据已保留 / Previous app and data kept at:" & return & recoveryPath
    if (item 2 of argv) is not "" then set detail to detail & return & "新版启动时的数据副本 / Additional startup data:" & return & (item 2 of argv)
    display alert "JunimoBOX 更新未安装 / Update not installed" message detail
end run
APPLESCRIPT
}

fail() {
    report "$target"
    exit 1
}

# Use the bundle directory's device and inode, not just its name. Another
# installation may have taken that name while Launch Services was running.
bundle_id() {
    [ -d "$1" ] && [ ! -L "$1" ] && stat -f '%d:%i' "$1"
}

vacant() {
    [ ! -e "$1" ] && [ ! -L "$1" ]
}

rollback_launch() {
    # The old bundle stays protected even if either rename fails. Never
    # overwrite a replacement, discard the only good copy or run two apps.
    if [ "$(bundle_id "$target")" != "$new_id" ] ||
       [ "$(bundle_id "$old")" != "$old_id" ] ||
       ! vacant "$candidate" || ! mv "$target" "$candidate" ||
       [ "$(bundle_id "$candidate")" != "$new_id" ] ||
       ! vacant "$target" || ! mv "$old" "$target"; then
        report "$old" keep-open
        exit 1
    fi
    if [ "$(bundle_id "$target")" != "$old_id" ]; then
        # A concurrent directory creation could cause mv to nest the source.
        report "$target/$app_name" keep-open
        exit 1
    fi

    # A failed startup may already have written into the portable profile.
    # Keep that copy separately, without replacing the original profile or
    # leaving the transaction lock behind on a successful rollback.
    extra=
    if ! vacant "$candidate/$layout"; then
        if [ -L "$candidate/Contents" ] || [ -L "$candidate/Contents/MacOS" ] ||
           ! extra=$(mktemp -d "$target.startup-data.XXXXXXXX") ||
           ! mv "$candidate/$layout" "$extra/JunimoBoxData"; then
            report "$target" reopen "$candidate/$layout"
            exit 1
        fi
    fi
    retained=
    # Release the update lock before reopening. An alert can stay on screen
    # indefinitely; its exit trap must never clean up a later transaction.
    cleanup || true
    stage=
    report "$target" reopen "$extra"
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
old_id=$(bundle_id "$target") || fail
new_id=$(bundle_id "$candidate") || fail
if [ "${5:-}" = automatic ]; then
    # Portable profiles can take a while to copy. A game started meanwhile
    # or an unavailable process list must stop us before the first rename.
    status=0
    pgrep -fi '[S]tardewModdingAPI|[S]tardew Valley' >/dev/null 2>&1 || status=$?
    [ "$status" = 1 ] || fail
fi
retained=1
if ! mv "$target" "$old"; then
    if vacant "$old" && [ "$(bundle_id "$target")" = "$old_id" ]; then retained=; fi
    fail
fi
if [ -e "$target" ] || [ -L "$target" ] || ! mv "$candidate" "$target"; then
    if [ ! -e "$target" ] && [ ! -L "$target" ] && mv "$old" "$target"; then
        retained=
        fail
    fi
    # A target conflict or second failure must not authorize deletion of old.
    report "$old" keep-open
    exit 1
fi
# -n starts an independent instance; -W keeps the waiter alive until that
# instance exits. A timeout alone is NOT permission to swap out a live app.
# Detach its stdio so a successful update needn't wait for the app to quit.
exec </dev/null
open -W -n -a "$target" --args "--junimobox-update-ready=$token" </dev/null >/dev/null 2>&1 &
waiter=$!
ticks=0
while [ ! -f "$stage/ready" ] && kill -0 "$waiter" 2>/dev/null; do
    sleep 1
    ticks=$((ticks + 1))
    if [ "$ticks" -eq 30 ] && [ ! -f "$stage/ready" ]; then
        printf '%s\n' "JunimoBOX is still starting. If startup fails, quit it to restore the previous version." >&2
        osascript -e 'display notification "新版还在启动。若一直没有响应，请退出新版，系统会自动恢复旧版。 / If startup stalls, quit the app to restore the previous version." with title "JunimoBOX"' >/dev/null 2>&1 || true
    fi
done
if [ ! -f "$stage/ready" ]; then
    status=0
    wait "$waiter" || status=$?
    # A killed waiter is not proof of exit. Also leave the transaction
    # untouched if another copy is running or we cannot check the process list.
    running=0
    pgrep -ix junimobox >/dev/null 2>&1 || running=$?
    if [ ! -f "$stage/ready" ]; then
        if [ "$status" -gt 128 ] || [ "$running" -ne 1 ]; then
            report "$old" keep-open
            exit 1
        fi
        rollback_launch
    fi
fi
if [ "$(bundle_id "$target")" != "$new_id" ]; then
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
