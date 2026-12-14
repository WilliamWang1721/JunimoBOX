"""Native, disposable old -> exact candidate launch. Not a release workflow."""
import contextlib
import ctypes
import hashlib
import json
import os
import plistlib
from pathlib import Path
import re
import shutil
import signal
import subprocess as sp
import sys
import tarfile
import tempfile
import time
import zipfile

from build import ROOT, VERSION

WIN, MAC, LINUX = sys.platform == "win32", sys.platform == "darwin", sys.platform == "linux"
PROBE = ROOT / "scripts/windows_launch_probe.ps1"
CLIENT = "JunimoBox.exe" if WIN else "junimobox" if MAC else "JunimoBOX"
SIDECARS = ("Companion/manifest.json", "Companion/JunimoBox.Companion.dll")
TAR, IMG = "JunimoBOX-Linux-x86_64.tar.gz", "JunimoBOX-x86_64.AppImage"


def require(condition, step):
    if not condition:
        raise RuntimeError(step)


def digest(stream):
    check = hashlib.sha256()
    while block := stream.read(1024 * 1024):
        check.update(block)
    return check.hexdigest()


def sha(path):
    with path.open("rb") as stream:
        return digest(stream)


def expected_files(asset, case):
    if asset.name == IMG:
        return {asset.name: sha(asset)}
    if MAC:
        mount = case / "read-only"
        mount.mkdir()
        sp.run(["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, asset], check=True)
        try:
            app = mount / "JunimoBOX.app"
            sp.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
            return {name: sha(app / name) for name in ("Contents/MacOS/junimobox",
                    *("Contents/Resources/" + s for s in SIDECARS))}
        finally:
            sp.run(["hdiutil", "detach", mount], check=True)
    if WIN:
        with zipfile.ZipFile(asset) as archive:
            files = {p.filename.replace("\\", "/"): p for p in archive.infolist()}
            names = (CLIENT, *SIDECARS, "FFmpeg/ffmpeg.exe", "themes/minimal-shadcn/dist/index.html")
            return {name: digest(archive.open(files[name])) for name in names}
    with tarfile.open(asset, "r:gz") as archive:
        files = {p.name.removeprefix("JunimoBOX-Linux-x86_64/"): p for p in archive if p.isfile()}
        return {name: digest(archive.extractfile(files[name])) for name in (CLIENT, *SIDECARS, "FFmpeg/ffmpeg")}


def profile(case, display):
    home = case / "home"
    temp = case / "tmp"
    for folder in (home, temp):
        folder.mkdir(mode=0o700)
    env = dict(UPDATER_PROBE_CASE=str(case), HOME=str(home), TMPDIR=str(temp),
               PATH="/usr/bin:/bin:/usr/sbin:/sbin", LANG="en_US.UTF-8")
    if WIN:
        for name in ("SystemRoot", "WINDIR", "SystemDrive"):
            env[name] = os.environ[name]
        env.update(USERPROFILE=str(home), TEMP=str(temp), TMP=str(temp),
                   PATH=os.environ["SystemRoot"] + r"\System32;" + os.environ["SystemRoot"])
        for key, name in (("LOCALAPPDATA", "Local"), ("APPDATA", "Roaming")):
            (home / name).mkdir()
            env[key] = str(home / name)
    elif LINUX:
        env.update(XDG_RUNTIME_DIR=str(temp), LIBGL_ALWAYS_SOFTWARE="1")
        if display:
            env.update(DISPLAY=os.environ["DISPLAY"], XAUTHORITY=os.environ["XAUTHORITY"])
    return env


def predecessor(lab, asset, case, env):
    install = case / "private install"
    if MAC:
        install /= "JunimoBOX.app"
    install.mkdir(parents=True)
    directory = install / "Contents/MacOS" if MAC else install
    if asset.name == IMG:
        # Only the predecessor's APPDIR mapping is synthetic. The newly
        # activated image must invoke its own runtime and bundled desktop.
        env.update(APPIMAGE=str(install / IMG), APPDIR=str(case / "old.AppDir"),
                   APPIMAGE_EXTRACT_AND_RUN="1")
        directory = Path(env["APPDIR"]) / "usr/bin"
        shutil.copyfile(asset, install / IMG)
        os.link(install / IMG, case / "old-image-inode")
    directory.mkdir(parents=True, exist_ok=True)
    old = directory / CLIENT
    shutil.copy2(lab / ("junimobox.exe" if WIN else "junimobox"), old)
    if MAC:
        (install / "Contents/Info.plist").write_bytes(plistlib.dumps(dict(
            CFBundleExecutable=CLIENT, CFBundleIdentifier="org.junimobox.fixture.predecessor",
            CFBundlePackageType="APPL", CFBundleVersion="1", CFBundleName="JunimoBOX")))
        sp.run(["codesign", "--force", "--sign", "-", install], check=True)
    elif asset.name != IMG:
        (directory / "Companion").mkdir()
        for name in SIDECARS:
            (directory / name).write_bytes(b"old sidecar")
    data = (install if asset.name == IMG else directory) / "JunimoBoxData"
    data.mkdir()
    (data / "preserve.bin").write_bytes(b"portable user data")
    prefs = dict(onboarding_dismissed=True, auto_check_updates=True, update_channel="nightly",
                 last_seen_changelog_version=VERSION)
    (data / "config.json").write_text(json.dumps(prefs), encoding="utf-8")
    return old, install, data


def mac_pid(exe):
    getpath = ctypes.CDLL("/usr/lib/libproc.dylib").proc_pidpath
    for pid in sp.run(["pgrep", "-ix", CLIENT], capture_output=True, text=True).stdout.split():
        buf = ctypes.create_string_buffer(4096)
        if getpath(int(pid), buf, len(buf)) > 0 and Path(os.fsdecode(buf.value)).resolve() == exe:
            return int(pid)
    return None


def mac_window(install, files):
    exe = install / "Contents/MacOS/junimobox"
    pending = install.with_name(install.name + ".junimobox-update")
    until = time.monotonic() + 100
    while time.monotonic() < until:
        pid = mac_pid(exe)
        # Only the real nonce-bound ready frame removes the pending bundle
        # while keeping the new executable and its matching process alive.
        if pid and not pending.exists() and exe.is_file() and sha(exe) == files["Contents/MacOS/junimobox"]:
            time.sleep(1.5)
            require(mac_pid(exe) == pid and not pending.exists(), "unstable macOS replacement")
            os.kill(pid, signal.SIGTERM)
            return
        time.sleep(.25)
    raise RuntimeError("macOS first frame not committed")


def watch_receipts(slot):
    # Observe moves, not the token or file contents. Even if the first frame
    # fails immediately, distinguish a real desktop claim from a dead wrapper.
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
    require(fd >= 0 and libc.inotify_add_watch(fd, os.fsencode(slot), 0x80) >= 0, "receipt watch unavailable")
    return fd


def check_receipts(fd, mode):
    import struct
    names = []
    with contextlib.suppress(BlockingIOError):
        events = os.read(fd, 65536)
        offset = 0
        while offset < len(events):
            _, _, _, length = struct.unpack_from("iIII", events, offset)
            offset += 16
            names.append(events[offset:offset + length].rstrip(b"\0"))
            offset += length
    print(f"{mode}: claimed={b'launch.claimed' in names} ready={b'launch.ready' in names}", flush=True)
    require((b"launch.claimed" in names) == (mode != "corrupt"), "native replacement never claimed the ticket")
    require((b"launch.ready" in names) == (mode == "positive"), "incorrect first-frame acknowledgement")


def linux_window(session, env, lease):
    import fcntl
    with lease.open("rb") as file:
        try:
            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            pass
        else:
            raise RuntimeError("replacement lost running lease")
        tree = sp.check_output(["xwininfo", "-root", "-tree"], env=env, text=True)
        match = re.search(r'^\s*(0x[0-9a-f]+)\s+"JunimoBOX"', tree, re.MULTILINE | re.IGNORECASE)
        require(match, "no JunimoBOX window")
        for delay in (0, 1.5):
            time.sleep(delay)
            info = sp.check_output(["xwininfo", "-id", match[1]], env=env, text=True)
            require("Map State: IsViewable" in info, "window not mapped")
            prop = sp.check_output(["xprop", "-id", match[1], "_NET_WM_PID"], env=env, text=True)
            require(os.getsid(int(prop.split("=")[1])) == session, "window not from this launch")


def x11_runtime():
    names = ("libX11-xcb.so.1", "libxcb-xkb.so.1", "libxkbcommon-x11.so.0",
             "libXcursor.so.1", "libXi.so.6", "libXrandr.so.2", "libXinerama.so.1",
             "libEGL.so.1", "libGL.so.1", "libGLX_mesa.so.0")
    missing = []
    for name in names:
        try:
            ctypes.CDLL(name)
        except OSError:
            missing.append(name)
    print("Missing X11/GL runtime:", ", ".join(missing) or "none", flush=True)
    return missing


def classify_failure(case, absent):
    # Report fixed strings only. No raw logs, argv, one-shot tokens or paths.
    log = (case / "predecessor.log").read_bytes()[:65536]
    known = ("Library libxkbcommon-x11.so could not be loaded.",
             "Failed to load one of xlib's shared libraries", "Failed to open connection to X server",
             "XOpenDisplayFailed", "BadFBConfig", "GLX", "EGL", "panicked at", "EventLoopError")
    print("Diagnostic stderr categories:", [msg for msg in known if msg.encode() in log], flush=True)
    return known[0].encode() in log and "libxkbcommon-x11.so.0" in absent


def run(lab, asset, mode, diagnose=False):
    case = Path(tempfile.mkdtemp(prefix=asset.suffix[1:] + "-" + mode + "-", dir=lab))
    env = profile(case, mode == "positive")
    if LINUX and mode == "positive":
        sp.run(["xwininfo", "-root"], env=env, check=True, stdout=sp.DEVNULL)
        absent = x11_runtime()
        if diagnose:
            env["JBU_DIAG"] = "1"
        else:
            require(not absent, "X11 runtime incomplete")
    expected = expected_files(asset, case)
    old, install, data = predecessor(lab, asset, case, env)
    before = sha(old)
    tag = "v" + VERSION
    descriptor = dict(name=asset.name, digest="sha256:" + sha(asset), size=asset.stat().st_size,
                      browser_download_url=f"https://github.com/WilliamWang1721/JunimoBOX/releases/download/{tag}/{asset.name}")
    listing = [dict(tag_name=tag, prerelease=True, draft=False, assets=[descriptor])]
    (case / "listing.json").write_text(json.dumps(listing), encoding="utf-8")
    shutil.copyfile(asset, case / asset.name)
    with (case / "predecessor.log").open("wb") as log:
        args = dict(cwd=install.parent, env=env, stdin=sp.DEVNULL, stdout=log, stderr=sp.STDOUT)
        sp.run([old, "--fixture-stage"], check=True, timeout=120, **args)
        require((case / "stage").read_bytes() == b"queued" and sha(old) == before, "download changed install")
        home = Path(env["LOCALAPPDATA" if WIN else "HOME"])
        [receipt] = (home / ".junimobox-updates").glob("*/pending")
        slot = receipt.parent
        require(sha(slot / asset.name) == sha(asset), "staged bytes do not match the artifact")
        if mode == "corrupt":
            with (slot / asset.name).open("r+b") as stream:
                byte = stream.read(1)
                stream.seek(0)
                stream.write(bytes([byte[0] ^ 1]))
        watch = watch_receipts(slot) if LINUX else None
        parent = sp.Popen([old], start_new_session=LINUX, **args)
        try:
            require(parent.wait(timeout=150) == 0, "predecessor process failed")
            state = (case / "restart").read_bytes()
            diagnosed_missing_xkb = False
            if watch is not None:
                print(f"{asset.name}: handed_off={state == b'handoff'} continued={state == b'continued'}", flush=True)
                if diagnose and state == b"continued" and classify_failure(case, absent):
                    # Only this separate, explicitly labelled baseline may be
                    # a diagnosed missing-runtime reproduction. Never count it
                    # as a successful launch; still require complete rollback.
                    check_receipts(watch, "no-frame")
                    diagnosed_missing_xkb = True
                else:
                    check_receipts(watch, mode)
            require(not receipt.exists(), "queued receipt survived")
            require((slot / "attempted").is_file() == (mode != "corrupt"), "attempt marker mismatch")
            if mode != "positive" or diagnosed_missing_xkb:
                require(state == b"continued" and sha(old) == before, "wrong fallback")
                if mode == "no-frame" or diagnosed_missing_xkb:
                    logs = (data / "logs/junimobox.log").read_text(encoding="utf-8")
                    require("Updated app exited before confirming startup" in logs, "did not reach a real child")
                if asset.name == IMG:
                    require(os.path.samefile(install / IMG, case / "old-image-inode"), "previous image inode lost")
                if not MAC and asset.name != IMG:
                    require(all((install / s).read_bytes() == b"old sidecar" for s in SIDECARS), "mixed sidecars")
            else:
                require(state == b"handoff", "installer did not accept the new app")
                if WIN:
                    sp.run(["pwsh", "-NoProfile", "-File", Path(__file__).with_name("window.ps1"),
                            PROBE, install / CLIENT], check=True, timeout=70)
                elif MAC:
                    mac_window(install, expected)
                else:
                    linux_window(parent.pid, env, slot / "running.lock")
                    if asset.name == IMG:
                        require(not os.path.samefile(install / IMG, case / "old-image-inode"), "image not exchanged")
                for name, value in expected.items():
                    require(sha(install / name) == value, "unexpected installed bytes: " + name)
            require(not list(install.glob(".junimobox-recovery-*")), "unresolved installation")
            require((data / "preserve.bin").read_bytes() == b"portable user data", "portable data changed")
            if diagnose:
                print("Original X11 baseline: " + ("launched" if not diagnosed_missing_xkb else
                      "confirmed missing libxkbcommon-x11; recovered predecessor"), flush=True)
            else:
                print(f"{asset.name} {mode} passed: {descriptor['digest']}", flush=True)
        finally:
            if watch is not None:
                os.close(watch)
            if LINUX:
                with contextlib.suppress(ProcessLookupError):
                    os.killpg(parent.pid, signal.SIGTERM)
            elif parent.poll() is None:
                parent.kill()


if __name__ == "__main__":
    require(os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted", "disposable runners only")
    tmp = Path(os.environ["RUNNER_TEMP"]).resolve()
    if sys.argv[1:] == ["--diagnose"]:
        require(LINUX, "X11 diagnostic requires Linux")
        run(tmp / "jbu-probe", tmp / "jbu-verified" / TAR, "positive", diagnose=True)
        sys.exit(0)
    require(not sys.argv[1:], "unexpected arguments")
    packages = [TAR, IMG] if LINUX else ["JunimoBOX-arm64.dmg"] if MAC else ["JunimoBox-Windows-x64.zip"]
    for name in packages:
        for mode in (["corrupt", "no-frame", "positive"] if LINUX else ["corrupt", "positive"]):
            run(tmp / "jbu-probe", tmp / "jbu-verified" / name, mode)
