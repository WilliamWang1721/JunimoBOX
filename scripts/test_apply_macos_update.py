#!/usr/bin/env python3
"""Exercise the macOS replacement transaction with a fake .app and utilities."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("apply_macos_update.sh")
DATA = Path("Contents/MacOS/JunimoBoxData")


class MacBundleUpdateTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.target = self.root / "Junimo Box.app"
        self.source = self.root / "download" / "Junimo Box.app"
        self.write(self.target / "version", "old")
        self.write(self.source / "version", "new")
        (self.source / "Contents/MacOS").mkdir(parents=True)
        (self.target / "Contents/MacOS").mkdir(parents=True)
        self.recovery = Path(str(self.target) + ".junimobox-update")
        self.utility(
            "ditto",
            r'''case "$1" in */JunimoBoxData)
                if [ "${COPY_FAIL:-}" = yes ]; then
                    mkdir -p "$2"
                    exit 1
                fi ;;
            esac
            exec /bin/cp -R "$@"''',
        )
        self.utility(
            "open",
            r'''if [ "${OPEN_EXIT:-0}" != 0 ]; then exit "$OPEN_EXIT"; fi
            if [ "$1" = -n ] && [ "${ACK:-yes}" = yes ]; then
                stage="$3.junimobox-update"
                read -r token < "$stage/launch-token" || exit 1
                [ "$5" = "--junimobox-update-ready=$token" ] || exit 1
                touch "$stage/ready"
            fi''',
        )
        self.utility("sleep", "exit 0")
        self.utility("osascript", "cat >/dev/null")
        self.utility(
            "mv",
            r'''case "$1" in
            */staged/*)
                if [ "${SWAP_FAIL:-}" = yes ]; then exit 1; fi ;;
            */previous/*)
                if [ "${ROLLBACK_FAIL:-}" = yes ]; then exit 1; fi ;;
            esac
            exec /bin/mv "$@"''',
        )

    @staticmethod
    def write(path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def utility(self, name, body):
        path = self.bin / name
        path.write_text("#!/bin/sh\n" + body + "\n")
        path.chmod(0o755)

    def run_update(self, **settings):
        return subprocess.run(
            ["/bin/sh", SCRIPT, "2147483647", self.target, self.source, ""],
            env={**os.environ, "PATH": str(self.bin) + ":" + os.environ["PATH"], **settings},
            capture_output=True,
            text=True,
            timeout=5,
        )

    def put_data(self):
        self.write(self.target / DATA / "config.json", "my-config")
        self.write(self.target / DATA / ".junimobox-use-native", "")

    def assert_old_restored(self):
        self.assertEqual((self.target / "version").read_text(), "old")
        self.assertEqual((self.target / DATA / "config.json").read_text(), "my-config")
        self.assertFalse(self.recovery.exists())

    def test_upgrade_carries_internal_profile_and_preserves_legacy_external_data(self):
        self.put_data()
        external = self.root / "JunimoBoxData" / "library/legacy.txt"
        self.write(external, "legacy-mod")
        result = self.run_update()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.target / "version").read_text(), "new")
        self.assertEqual((self.target / DATA / "config.json").read_text(), "my-config")
        self.assertTrue((self.target / DATA / ".junimobox-use-native").is_file())
        self.assertEqual(external.read_text(), "legacy-mod")
        self.assertFalse(self.recovery.exists())

    def test_legacy_external_only_is_not_replaced_by_empty_internal_profile(self):
        external = self.root / "JunimoBoxData" / "config.json"
        self.write(external, "legacy-profile")
        result = self.run_update()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse((self.target / DATA).exists())
        self.assertEqual(external.read_text(), "legacy-profile")

    def test_copy_interruption_never_moves_previous_data(self):
        self.put_data()
        self.assertEqual(self.run_update(COPY_FAIL="yes").returncode, 1)
        self.assert_old_restored()

    def test_failed_swap_restores_data(self):
        self.put_data()
        self.assertEqual(self.run_update(SWAP_FAIL="yes").returncode, 1)
        self.assert_old_restored()

    def test_failed_rollback_retains_previous_bundle_in_recovery_directory(self):
        self.put_data()
        result = self.run_update(SWAP_FAIL="yes", ROLLBACK_FAIL="yes")
        self.assertEqual(result.returncode, 1)
        saved = self.recovery / "previous" / self.target.name
        self.assertIn(str(saved), result.stderr)
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")

    def test_launch_without_first_frame_keeps_one_recovery_and_blocks_next_update(self):
        self.put_data()
        result = self.run_update(ACK="no")
        self.assertEqual(result.returncode, 1)
        saved = self.recovery / "previous" / self.target.name
        self.assertIn(str(saved), result.stderr)
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")
        self.assertEqual((saved / "version").read_text(), "old")
        self.assertEqual((self.target / "version").read_text(), "new")
        self.assertEqual(self.run_update().returncode, 1)
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")

    def test_refuses_to_copy_data_through_existing_target_contents_symlink(self):
        (self.target / "Contents/MacOS").rmdir()
        (self.target / "Contents").rmdir()
        external = self.root / "external-contents"
        self.write(external / "MacOS/JunimoBoxData/config.json", "external-config")
        (self.target / "Contents").symlink_to(external, target_is_directory=True)
        self.assertEqual(self.run_update().returncode, 1)
        self.assertTrue((self.target / "Contents").is_symlink())
        self.assertEqual((external / "MacOS/JunimoBoxData/config.json").read_text(), "external-config")
        self.assertFalse(self.recovery.exists())

    def test_never_adopts_another_apps_portable_profile(self):
        self.put_data()
        self.write(self.source / DATA / "config.json", "not-my-config")
        self.assertEqual(self.run_update().returncode, 1)
        self.assert_old_restored()


if __name__ == "__main__":
    unittest.main()
