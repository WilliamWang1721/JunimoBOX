#!/usr/bin/env python3
import contextlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from check_release_versions import validate_versions, version_key


def git(*args):
    return subprocess.run(
        ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
         "-c", "commit.gpgSign=false", *args],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True, text=True,
    ).stdout.strip()


@contextlib.contextmanager
def test_repo():
    old = Path.cwd()
    with tempfile.TemporaryDirectory() as folder:
        os.chdir(folder)
        try:
            git("init", "-q")
            Path("companion_mod").mkdir()
            yield
        finally:
            os.chdir(old)


def commit(desktop, companion, behavior="original", docs="docs"):
    Path("Cargo.toml").write_text(f'[package]\nname = "example"\nversion = "{desktop}"\n')
    Path("companion_mod/ModEntry.cs").write_text(
        f'public const string ModVersion = "{companion}";\n// {behavior}\n'
    )
    Path("companion_mod/manifest.json").write_text(json.dumps({"Version": companion, "EntryDll": "Example.dll"}))
    Path("companion_mod/BUILDING.md").write_text(docs)
    git("add", ".")
    git("commit", "-qm", f"desktop {desktop}")
    return git("rev-parse", "HEAD")


def publish(tag, **flags):
    git("tag", tag)
    return dict(tag_name=tag, draft=False, prerelease=False) | flags


class ReleaseVersionPolicy(unittest.TestCase):
    def test_owner_requested_lifecycle(self):
        with test_repo():
            first = commit("4.3.2", "4.3.2")
            self.assertEqual(validate_versions(first, "", [])["companion"], "4.3.2")
            releases = [publish("v4.3.2")]
            next_desktop = commit("4.3.5", "4.3.2", docs="docs changed")
            self.assertFalse(validate_versions(next_desktop, "", releases)["companion_changed"])
            releases.append(publish("v4.3.5"))
            updated = commit("5.0.0", "5.0.0", behavior="new implementation")
            result = validate_versions(updated, "v5.0.0", releases)
            self.assertEqual(result["companion"], "5.0.0")
            self.assertTrue(result["companion_changed"])
            self.assertEqual(result["previous_release"], "v4.3.5")

    def test_blocks_unneeded_bump_and_stale_shipped_version(self):
        with test_repo():
            commit("4.3.2", "4.3.2")
            releases = [publish("v4.3.2")]
            restamped = commit("4.3.5", "4.3.5")
            with self.assertRaisesRegex(ValueError, "unchanged.*4.3.2"):
                validate_versions(restamped, "", releases)
            stale = commit("4.3.6", "4.3.2", behavior="changed")
            with self.assertRaisesRegex(ValueError, "source changed.*4.3.6"):
                validate_versions(stale, "", releases)

    def test_existing_tags_and_publish_replacement_are_refused(self):
        with test_repo():
            first = commit("4.3.2", "4.3.2")
            releases = [publish("v4.3.2")]
            with self.assertRaisesRegex(ValueError, "already published"):
                validate_versions(first, "", releases)
            conflict = commit("4.3.2", "4.3.2", behavior="different tree")
            with self.assertRaisesRegex(ValueError, "different commit"):
                validate_versions(conflict, "", releases)
            with self.assertRaisesRegex(ValueError, "match Cargo.toml"):
                validate_versions(conflict, "v4.3.3", releases)

    def test_nightly_only_with_explicit_exact_request_and_fresh_companion(self):
        with test_repo():
            commit("4.3.2", "4.3.2")
            releases = [publish("v4.3.2")]
            nightly = commit("4.3.5-nightly.20261213", "4.3.5-nightly.20261213", behavior="changed")
            tag = "v4.3.5-nightly.20261213"
            for requested in ("", tag):
                with self.assertRaisesRegex(ValueError, "Nightly builds"):
                    validate_versions(nightly, requested, releases)
            with self.assertRaisesRegex(ValueError, "exact versioned tag"):
                validate_versions(nightly, "", releases, allow_nightly=True)
            with self.assertRaisesRegex(ValueError, "match Cargo.toml"):
                validate_versions(nightly, "v4.3.5", releases, allow_nightly=True)
            self.assertEqual(validate_versions(nightly, tag, releases, allow_nightly=True)["channel"], "nightly")
            with self.assertRaisesRegex(ValueError, "release draft"):
                validate_versions(nightly, tag, releases + [{"tag_name":tag,"draft":True}], allow_nightly=True)
            released = releases + [publish(tag, prerelease=True)]
            with self.assertRaisesRegex(ValueError, "already published"):
                validate_versions(nightly, tag, released, allow_nightly=True)
            self.assertEqual(validate_versions(nightly, tag, released, allow_nightly=True,
                                               candidate=True)["channel"], "nightly")
            stale = commit("4.3.5-nightly.20261214", "4.3.2", behavior="changed again")
            with self.assertRaisesRegex(ValueError, "source changed"):
                validate_versions(stale, "v4.3.5-nightly.20261214", releases, allow_nightly=True)

    def test_nightly_flag_cannot_publish_stable_or_preview_and_next_nightly_preserves_companion(self):
        with test_repo():
            stable = commit("4.3.2", "4.3.2")
            releases = [publish("v4.3.2")]
            with self.assertRaisesRegex(ValueError, "only publish a numbered Nightly"):
                validate_versions(stable, "v4.3.2", releases, allow_nightly=True)
            commit("4.3.5-nightly.1", "4.3.5-nightly.1", behavior="new")
            releases.append(publish("v4.3.5-nightly.1", prerelease=True))
            next_build = commit("4.3.5-nightly.2", "4.3.5-nightly.1", behavior="new")
            result = validate_versions(next_build, "v4.3.5-nightly.2", releases, allow_nightly=True)
            self.assertFalse(result["companion_changed"])
            self.assertEqual(result["previous_release"], "v4.3.5-nightly.1")
            preview = commit("4.3.5-rc.1", "4.3.5-rc.1", behavior="new")
            with self.assertRaisesRegex(ValueError, "only publish a numbered Nightly"):
                validate_versions(preview, "v4.3.5-rc.1", releases, allow_nightly=True)
            self.assertEqual(validate_versions(preview, "", releases)["previous_release"], "v4.3.2")

    def test_nightly_history_cannot_become_companion_release_baseline(self):
        with test_repo():
            commit("4.3.2", "4.3.2")
            releases = [publish("v4.3.2")]
            commit("4.3.3-nightly.20261213", "4.3.3-nightly.20261213", behavior="nightly-only")
            releases.append(publish("v4.3.3-nightly.20261213", prerelease=True))
            preview = commit("4.4.0-preview.1", "4.3.2")
            self.assertEqual(validate_versions(preview, "", releases)["previous_release"], "v4.3.2")

    def test_stable_uses_latest_stable_ancestor_not_preview(self):
        with test_repo():
            commit("4.3.2", "4.3.2")
            releases = [publish("v4.3.2")]
            preview = commit("4.4.0-rc.1", "4.4.0-rc.1", behavior="new")
            self.assertEqual(validate_versions(preview, "", releases)["companion"], "4.4.0-rc.1")
            releases.append(publish("v4.4.0-rc.1", prerelease=True))
            stable = commit("4.4.0", "4.4.0", behavior="new")
            self.assertEqual(validate_versions(stable, "", releases)["previous_release"], "v4.3.2")
            self.assertLess(version_key("4.4.0-rc.2"), version_key("4.4.0-rc.10"))
            self.assertLess(version_key("4.4.0-rc.10"), version_key("4.4.0"))


if __name__ == "__main__":
    unittest.main()
