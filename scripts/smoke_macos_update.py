#!/usr/bin/env python3
"""Optional native smoke test: run with python3 scripts/smoke_macos_update.py on a logged-in macOS desktop with Xcode.
Uses real Launch Services, ditto, stat and pgrep, but *only* disposable AppKit
bundles; suppresses AppleScript alerts. No game, JunimoBOX install or network required.
"""
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import uuid

SCRIPT = Path(__file__).with_name("apply_macos_update.sh")
DATA = Path("Contents/MacOS/JunimoBoxData/config.json")

# These two versions share an identifier, just like an in-place upgrade. Do
# not assume open(1) succeeded: require a real NSView draw and validate the
# same --junimobox-update-ready argument and launch-token as the desktop.
PROBE = r"""
import AppKit

let bundle = Bundle.main.bundleURL.resolvingSymlinksInPath()
let root = bundle.deletingLastPathComponent()
let stage = root.appendingPathComponent(bundle.lastPathComponent + ".junimobox-update")
let files = FileManager.default
func text(_ url: URL) -> String {
    return (try? String(contentsOf: url, encoding: .utf8)) ?? ""
}
func mark(_ name: String) {
    try! "\(getpid())".write(to: root.appendingPathComponent(name), atomically: true, encoding: .utf8)
}
let mode = text(root.appendingPathComponent("probe-mode"))
guard ["exit", "ready", "slow"].contains(mode) else { exit(80) }
if Bundle.main.object(forInfoDictionaryKey: "ProbeVersion") as? String == "old" {
    mark("reopened")
    exit(0)
}
let token = text(stage.appendingPathComponent("launch-token")).trimmingCharacters(in: .newlines)
guard token.count == 8 && CommandLine.arguments.contains("--junimobox-update-ready=\(token)") else { exit(81) }
mark("launched")
if mode == "exit" {
    try! "new-data".write(to: bundle.appendingPathComponent("Contents/MacOS/JunimoBoxData/config.json"),
                          atomically: true, encoding: .utf8)
    exit(1)
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
final class Frame: NSView {
    var drawn = false
    override func draw(_ rect: NSRect) {
        NSColor.systemGreen.setFill()
        NSBezierPath(rect: bounds).fill()
        if drawn { return }
        drawn = true
        DispatchQueue.main.async {
            mark("drew")
            try! Data().write(to: stage.appendingPathComponent("ready"), options: .withoutOverwriting)
        }
    }
}
let rect = NSRect(x: 60, y: 60, width: 160, height: 60)
let window = NSWindow(contentRect: rect, styleMask: [.titled], backing: .buffered, defer: false)
window.title = "JunimoBOX update test"
@MainActor func showWhenReady() {
    if mode == "slow" {
        guard files.fileExists(atPath: root.appendingPathComponent("warned").path) else {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { showWhenReady() }
            return
        }
        guard files.fileExists(atPath: stage.appendingPathComponent("previous/\(bundle.lastPathComponent)").path),
              !files.fileExists(atPath: stage.appendingPathComponent("ready").path),
              !files.fileExists(atPath: root.appendingPathComponent("reopened").path) else { exit(82) }
        mark("alive-at-timeout")
    }
    // AppKit may draw an assigned content view before orderFrontRegardless().
    // Only install the real drawing/ACK view after the slow-start checkpoint.
    window.contentView = Frame(frame: rect)
    window.orderFrontRegardless()
    window.display()
}
@MainActor func watchCommit() {
    if !files.fileExists(atPath: stage.path) {
        mark("unlocked")
        exit(0)
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { watchCommit() }
}
DispatchQueue.main.async { showWhenReady(); watchCommit() }
DispatchQueue.main.asyncAfter(deadline: .now() + 15) { exit(83) }
app.run()
"""


@unittest.skipUnless(sys.platform == "darwin", "requires macOS Launch Services and a GUI session")
class NativeUpdateSmoke(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.probe = Path(tmp.name) / "junimobox"
        source = Path(tmp.name) / "main.swift"
        source.write_text(PROBE)
        subprocess.run(["xcrun", "swiftc", "-swift-version", "5", source, "-o", cls.probe], check=True)

    def make_bundle(self, path, version):
        macos = path / "Contents/MacOS"
        macos.mkdir(parents=True)
        shutil.copy2(self.probe, macos / "junimobox")
        (path / "Contents/Info.plist").write_bytes(plistlib.dumps({
            "CFBundleIdentifier": self.identifier, "CFBundleName": "JunimoBOX Update Smoke",
            "CFBundleExecutable": "junimobox", "CFBundlePackageType": "APPL",
            "CFBundleVersion": "1" if version == "old" else "2", "ProbeVersion": version,
        }))
        subprocess.run(["codesign", "--force", "--sign", "-", path], check=True)

    def exercise(self, mode):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        (root / "probe-mode").write_text(mode)
        self.identifier = f"org.junimobox.update-test-{uuid.uuid4().hex}"
        target = root / "Junimo Launch Test.app"
        source = root / "download" / target.name
        self.make_bundle(target, "old")
        self.make_bundle(source, "new")
        (target / DATA).parent.mkdir()
        (target / DATA).write_text("original")
        # The script still waits 30 ticks; accelerate just the timer. Capture
        # the warning without popping a dialog in the user's desktop session.
        for name, cmd in {
            "sleep": "exec /bin/sleep 0.1",
            "osascript": 'if [ "$1" = -e ]; then touch "$PROBE_ROOT/warned"; else cat >/dev/null; fi',
        }.items():
            shim = root / name
            shim.write_text("#!/bin/sh\n" + cmd + "\n")
            shim.chmod(0o755)
        result = subprocess.run(
            ["/bin/sh", "-c", SCRIPT.read_text(), "junimobox-macos-update", "2147483647", target, source, ""],
            env={**os.environ, "PATH": f"{root}:/usr/bin:/bin:/usr/sbin:/sbin", "PROBE_ROOT": str(root)},
            text=True, capture_output=True, timeout=30,
        )
        self.assertEqual(result.returncode, int(mode == "exit"), result.stderr)
        self.assertTrue((root / "launched").is_file(), result.stderr)
        self.assertFalse(Path(str(target) + ".junimobox-update").exists(), result.stderr)
        self.assertEqual((target / DATA).read_text(), "original")
        expected = "reopened" if mode == "exit" else "unlocked"
        for _ in range(200):
            if (root / expected).is_file():
                break
            time.sleep(0.05)
        self.assertTrue((root / expected).is_file(), result.stderr)
        self.assertEqual((root / "drew").exists(), mode != "exit")
        self.assertEqual((root / "reopened").exists(), mode == "exit")
        if mode == "slow":
            self.assertTrue((root / "warned").is_file())
            launched = (root / "launched").read_text()
            for marker in ("alive-at-timeout", "drew", "unlocked"):
                self.assertEqual((root / marker).read_text(), launched, marker)
        if mode == "exit":
            backup, = root.glob("*.startup-data.*/JunimoBoxData/config.json")
            self.assertEqual(backup.read_text(), "new-data")
        # Allow each disposable instance to exit before the next test's
        # conservative process check. Never signal a process by name.
        pid = int((root / expected).read_text())
        for _ in range(100):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.05)
        self.fail("Native probe did not exit")

    def test_early_exit_rolls_back(self):
        self.exercise("exit")

    def test_first_frame_commits(self):
        self.exercise("ready")

    def test_slow_app_stays_in_place_until_first_frame(self):
        self.exercise("slow")


if __name__ == "__main__":
    unittest.main(verbosity=2)
