"""Verify the isolated carry-forward gate before packaging."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import transition_companion as transition


class CarryForwardTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.folder = Path(self.tmp.name)
        self.sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=transition.ROOT).decode().strip()

    def test_unflagged_and_other_release_cannot_reuse(self):
        for tag in ("", "v4.3.5", "v4.3.5-preview.1", "v4.3.5-nightly.20261219"):
            with self.subTest(tag=tag), patch.dict(os.environ, JUNIMO_TRANSITION_NIGHTLY=tag), self.assertRaises(ValueError):
                transition.gate(self.sha)

    def test_incorrect_checkout_and_other_cargo_version_rejected(self):
        with patch.dict(os.environ, JUNIMO_TRANSITION_NIGHTLY=transition.TAG), self.assertRaises(ValueError):
            transition.gate("0" * 40)
        with patch.dict(os.environ, JUNIMO_TRANSITION_NIGHTLY=transition.TAG), patch.object(
            Path, "read_text", return_value='version = "4.3.5"\n'
        ), self.assertRaises(ValueError):
            transition.gate(self.sha)

    def test_corrupt_archive_never_produces_an_artifact(self):
        (self.folder/"bad").write_bytes(b"not the release")
        output = self.folder/"out"
        with patch.dict(os.environ, JUNIMO_TRANSITION_NIGHTLY=transition.TAG), self.assertRaises(ValueError):
            transition.prepare(self.folder/"bad", output, self.sha)
        self.assertFalse(output.exists())

    def test_changed_dll_or_provenance_rejected(self):
        (self.folder/transition.DLL).write_bytes(b"MZ not the published DLL")
        with patch.dict(os.environ, JUNIMO_TRANSITION_NIGHTLY=transition.TAG):
            for meta in ({"commit": self.sha}, transition.ORIGIN):
                (self.folder/"origin.json").write_text(json.dumps(meta))
                with self.subTest(meta=meta), self.assertRaises(ValueError):
                    transition.verify(self.folder, self.sha)

    def test_regular_verifier_does_not_accept_carry_forward_metadata(self):
        # A real source artifact from one run cannot be signed off solely with a carry record.
        env = dict(os.environ, JUNIMO_TRANSITION_NIGHTLY="")
        (self.folder/"origin.json").write_text(json.dumps(transition.ORIGIN))
        p = subprocess.run([sys.executable, str(transition.ROOT/"scripts/release_companion.py"),
                            "verify", str(self.folder), self.sha], capture_output=True, env=env)
        self.assertNotEqual(p.returncode, 0)


if __name__ == "__main__":
    unittest.main()
