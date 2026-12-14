#!/usr/bin/env python3
"""Exercise the macOS replacement transaction with a fake .app and utilities."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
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
        # This fake preserves the important semantics of open -W: it stays
        # alive while the launched instance runs, even if it's slow to draw.
        self.utility(
            "open",
            r'''if [ "$1" = -a ]; then
                if [ -d "$2.junimobox-update" ]; then touch "$TEST_ROOT/locked-at-relaunch"; fi
                cat "$2/version" > "$TEST_ROOT/reopened"
                exit 0
            fi
            [ "$1 $2 $3" = "-W -n -a" ] && [ "$5" = "--args" ] || exit 1
            stage="$4.junimobox-update"
            read -r token < "$stage/launch-token" || exit 1
            [ "$6" = "--junimobox-update-ready=$token" ] || exit 1
            touch "$TEST_ROOT/attempted"
            if [ "${OPEN_EXIT:-0}" != 0 ]; then exit "$OPEN_EXIT"; fi
            if [ "${DELAY:-no}" = yes ]; then
                # At 30 ticks the supervisor must warn, not move a live app.
                for spin in $(seq 1 150); do
                    if [ -f "$TEST_ROOT/warned" ]; then break; fi
                    /bin/sleep 0.01
                done
                [ -f "$TEST_ROOT/warned" ] || exit 1
                [ "$(cat "$4/version")" = new ] || exit 1
                [ "$(cat "$stage/previous/${4##*/}/version")" = old ] || exit 1
                [ ! -f "$TEST_ROOT/reopened" ] || exit 1
                touch "$TEST_ROOT/alive-at-timeout"
            fi
            if [ "${STARTUP_WRITE:-no}" = yes ]; then
                printf 'startup-change' > "$4/Contents/MacOS/JunimoBoxData/config.json"
            fi
            if [ "${REPLACE:-no}" = yes ]; then
                /bin/mv "$4" "$TEST_ROOT/displaced"
                mkdir "$4"
                printf 'other' > "$4/version"
            fi
            if [ "${ACK:-yes}" = yes ]; then touch "$stage/ready"; fi
            if [ "${WAIT_AFTER_ACK:-no}" = yes ]; then
                for spin in $(seq 1 150); do
                    if [ ! -d "$stage" ]; then break; fi
                    /bin/sleep 0.01
                done
                if [ -d "$stage" ]; then exit 1; fi
                touch "$TEST_ROOT/waiter-exited"
            fi
            exit 0''',
        )
        self.utility("sleep", "exec /bin/sleep 0.002")
        self.utility("osascript", 'if [ "$1" = -e ]; then touch "$TEST_ROOT/warned"; else cat >/dev/null; fi')
        self.utility(
            "pgrep",
            r'''if [ "${ACK_WHEN_REAPED:-no}" = yes ]; then touch "$TEST_ROOT/Junimo Box.app.junimobox-update/ready"; fi
            exit "${PROCESS_RESULT:-1}"''',
        )
        if sys.platform != "darwin":
            self.utility("stat", 'exec /usr/bin/stat -c "%d:%i" "$3"')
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

    def run_update(self, mode="manual", **settings):
        return subprocess.run(
            ["/bin/sh", "-c", SCRIPT.read_text(), "junimobox-macos-update", "2147483647", self.target, self.source, "", mode],
            env={**os.environ, "PATH": str(self.bin) + ":" + os.environ["PATH"], "TEST_ROOT": str(self.root), **settings},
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

    def test_automatic_swap_rechecks_game_after_portable_copy(self):
        self.put_data()
        for status in ("0", "2"):
            result = self.run_update(mode="automatic", PROCESS_RESULT=status)
            self.assertNotEqual(result.returncode, 0, result.stderr)
            self.assert_old_restored()
            self.assertFalse((self.root / "attempted").exists())
        result = self.run_update(mode="automatic", PROCESS_RESULT="1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.target / "version").read_text(), "new")
        self.assertEqual((self.target / DATA / "config.json").read_text(), "my-config")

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

    def test_launch_refusal_restores_reopens_and_allows_retry(self):
        self.put_data()
        result = self.run_update(OPEN_EXIT="1")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertTrue((self.root / "attempted").is_file())
        self.assert_old_restored()
        self.assertEqual((self.root / "reopened").read_text(), "old")
        self.assertFalse((self.root / "locked-at-relaunch").exists())
        self.assertEqual(self.run_update().returncode, 0)
        self.assertEqual((self.target / "version").read_text(), "new")

    def test_exit_before_first_frame_keeps_both_portable_profiles(self):
        self.put_data()
        result = self.run_update(ACK="no", STARTUP_WRITE="yes")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assert_old_restored()
        self.assertEqual((self.root / "reopened").read_text(), "old")
        backup, = self.root.glob("Junimo Box.app.startup-data.*")
        self.assertIn(str(backup), result.stderr)
        self.assertEqual((backup / "JunimoBoxData/config.json").read_text(), "startup-change")
        self.assertEqual(self.run_update().returncode, 0)

    def test_slow_launch_exits_without_first_frame_before_rollback(self):
        self.put_data()
        result = self.run_update(ACK="no", DELAY="yes")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertTrue((self.root / "alive-at-timeout").is_file())
        self.assert_old_restored()

    def test_late_first_frame_wins_without_running_a_second_copy(self):
        self.put_data()
        result = self.run_update(DELAY="yes")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.root / "alive-at-timeout").is_file())
        self.assertFalse((self.root / "reopened").exists())
        self.assertEqual((self.target / "version").read_text(), "new")
        self.assertFalse(self.recovery.exists())

    def test_first_frame_unlocks_while_app_is_still_running(self):
        result = self.run_update(WAIT_AFTER_ACK="yes")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(self.recovery.exists())
        marker = self.root / "waiter-exited"
        for _ in range(150):
            if marker.exists():
                break
            time.sleep(0.01)
        self.assertTrue(marker.exists())
        self.assertFalse((self.root / "reopened").exists())

    def test_interrupted_launch_waiter_is_not_proof_of_exit(self):
        self.put_data()
        result = self.run_update(OPEN_EXIT="143")
        self.assertEqual(result.returncode, 1, result.stderr)
        saved = self.recovery / "previous" / self.target.name
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")
        self.assertEqual((self.target / "version").read_text(), "new")
        self.assertFalse((self.root / "reopened").exists())

    def test_acknowledgement_at_waiter_exit_wins(self):
        result = self.run_update(ACK="no", ACK_WHEN_REAPED="yes")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.target / "version").read_text(), "new")
        self.assertFalse((self.root / "reopened").exists())
        self.assertFalse(self.recovery.exists())

    def test_inconclusive_exit_never_swaps_or_restarts_another_live_copy(self):
        self.put_data()
        result = self.run_update(ACK="no", PROCESS_RESULT="0")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertFalse((self.root / "reopened").exists())
        self.assertEqual((self.target / "version").read_text(), "new")
        saved = self.recovery / "previous" / self.target.name
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")
        self.assertEqual(self.run_update().returncode, 1)

    def test_rollback_after_failed_launch_preserves_old_when_move_fails(self):
        self.put_data()
        result = self.run_update(ACK="no", ROLLBACK_FAIL="yes")
        self.assertEqual(result.returncode, 1, result.stderr)
        saved = self.recovery / "previous" / self.target.name
        self.assertIn(str(saved), result.stderr)
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")
        self.assertFalse((self.root / "reopened").exists())

    def test_other_bundle_taking_target_does_not_get_replaced(self):
        self.put_data()
        result = self.run_update(ACK="no", REPLACE="yes")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual((self.target / "version").read_text(), "other")
        saved = self.recovery / "previous" / self.target.name
        self.assertEqual((saved / DATA / "config.json").read_text(), "my-config")
        self.assertFalse((self.root / "reopened").exists())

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
