#!/usr/bin/env python3
"""Check desktop/Companion version policy before any formal build starts."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

SEMVER = re.compile(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$")
CONSTANT = re.compile(rb'(\bconst\s+string\s+ModVersion\s*=\s*")[^"]+(")')


def version_key(value):
    match = SEMVER.fullmatch(value)
    if match is None:
        raise ValueError(f"Unsupported release version: {value}")
    major, minor, patch, suffix = match.groups()
    ids = []
    for part in (suffix or "").split(".") if suffix else ():
        if part.isdigit():
            if len(part) > 1 and part[0] == "0":
                raise ValueError(f"Leading zero in prerelease: {value}")
            ids.append((0, int(part)))
        else:
            ids.append((1, part))
    return (int(major), int(minor), int(patch), suffix is None, tuple(ids))


def release_channel(version):
    version_key(version)
    suffix = SEMVER.fullmatch(version).group(4)
    if suffix is None:
        return "stable"
    track, *build_numbers = suffix.split(".")
    if all(n.isascii() and n.isdigit() for n in build_numbers):
        if track in {"preview", "alpha", "beta", "rc"}:
            return "preview"
        if track == "nightly" and build_numbers:
            return "nightly"
    raise ValueError(f"{version} is not a supported Stable, Preview, or numbered Nightly release version.")


def git(*args):
    return subprocess.run(["git", *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True).stdout


def read_at(ref, path):
    return git("show", f"{ref}:{path}")


def companion_files(ref):
    output = {}
    for path in git("ls-tree", "-r", "--name-only", "-z", ref, "companion_mod").decode().split("\0"):
        if not path or path.startswith("companion_mod/prebuilt/") or path.endswith(".md"):
            continue
        raw = read_at(ref, path)
        if path == "companion_mod/manifest.json":
            obj = json.loads(raw)
            obj.pop("Version", None)
            raw = json.dumps(obj, sort_keys=True, ensure_ascii=False).encode()
        elif path == "companion_mod/ModEntry.cs":
            raw, count = CONSTANT.subn(rb'\g<1>release-version\g<2>', raw)
            if count != 1:
                raise ValueError(f"Expected one Companion version constant at {ref}")
        output[path] = raw
    return output


def manifest_version(ref):
    return json.loads(read_at(ref, "companion_mod/manifest.json"))["Version"]


def is_ancestor(ref, target):
    result = subprocess.run(["git", "merge-base", "--is-ancestor", ref, target], stderr=subprocess.PIPE)
    if result.returncode not in (0, 1):
        raise ValueError(f"Cannot verify previous release ancestry for {ref}: {result.stderr.decode().strip()}")
    return result.returncode == 0


def previous_release(releases, target, app_version):
    current = version_key(app_version)
    publishing_nightly = release_channel(app_version) == "nightly"
    options = []
    for release in releases:
        tag = release.get("tag_name", "")
        if release.get("draft") or not tag.startswith("v"):
            continue
        try:
            channel = release_channel(tag[1:])
            k = version_key(tag[1:])
        except ValueError:
            continue
        if channel == "nightly" and (not publishing_nightly or not release.get("prerelease")):
            continue
        if k >= current or (current[3] and (release.get("prerelease") or not k[3])):
            continue
        ref = f"refs/tags/{tag}"
        commit = git("rev-parse", "--verify", f"{ref}^{{commit}}").decode().strip()
        if is_ancestor(commit, target):
            options.append((k, tag, commit))
    return max(options, default=None)


def validate_versions(target, tag, releases, *, allow_nightly=False, candidate=False):
    app = re.search(rb'^version\s*=\s*"([^"]+)"', read_at(target, "Cargo.toml"), re.MULTILINE)
    if not app:
        raise ValueError("Cannot identify the desktop version in Cargo.toml")
    app_version = app.group(1).decode()
    channel = release_channel(app_version)
    if channel == "nightly" and (not allow_nightly or not tag):
        raise ValueError("Nightly builds require an explicit Nightly release request and exact versioned tag")
    if channel != "nightly" and allow_nightly:
        raise ValueError("A Nightly release request can only publish a numbered Nightly version")
    tag = tag or f"v{app_version}"
    if tag != f"v{app_version}":
        raise ValueError(f"Release tag {tag} must be v{app_version} to match Cargo.toml")
    head = git("rev-parse", f"{target}^{{commit}}").decode().strip()
    if not candidate:
        existing = subprocess.run(["git", "rev-parse", "--verify", "--quiet", f"refs/tags/{tag}^{{commit}}"], capture_output=True)
        if existing.returncode == 0 and existing.stdout.decode().strip() != head:
            raise ValueError(f"{tag} already points to a different commit; use a new desktop version")
        if any(rel.get("tag_name") == tag and not rel.get("draft") for rel in releases):
            raise ValueError(f"{tag} is already published; release assets must not be overwritten")
        if channel == "nightly" and any(rel.get("tag_name") == tag for rel in releases):
            raise ValueError(f"{tag} already has a release draft; do not overwrite it")

    current = manifest_version(head)
    constant = re.search(rb'\bconst\s+string\s+ModVersion\s*=\s*"([^"]+)"', read_at(head, "companion_mod/ModEntry.cs"))
    if not isinstance(current, str) or constant is None or current != constant.group(1).decode():
        raise ValueError("Companion manifest Version and ModEntry.ModVersion must agree")
    version_key(current)
    previous = previous_release(releases, head, app_version)
    if previous is None and any(not rel.get("draft") for rel in releases):
        raise ValueError("No earlier published release on this commit's history; verify release history instead of resetting Companion version")
    previous_tag = previous[1] if previous else None
    changed = previous is None or companion_files(head) != companion_files(previous[2])
    expected = app_version if changed else manifest_version(previous[2])
    version_key(expected)
    if current != expected:
        reason = "Companion source changed" if changed else f"Companion source unchanged since {previous_tag}"
        raise ValueError(f"{reason}: set both Companion versions to {expected}; found {current}")
    return {"tag": tag, "channel": channel, "companion": current, "companion_changed": changed, "previous_release": previous_tag}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--tag", default="")
    parser.add_argument("--releases-json", type=Path, required=True)
    parser.add_argument("--allow-nightly", action="store_true")
    parser.add_argument("--candidate", action="store_true",
                        help="Validate an unpublished test build, even if its version is already released")
    args = parser.parse_args()
    try:
        releases = json.loads(args.releases_json.read_text(encoding="utf-8"))
        if not isinstance(releases, list):
            raise ValueError("Missing GitHub releases array")
        flat = [row for page in releases for row in (page if isinstance(page, list) else [page])]
        if any(not isinstance(row, dict) or "tag_name" not in row for row in flat):
            raise ValueError("Malformed GitHub releases response")
        print(json.dumps(validate_versions(args.commit, args.tag, flat,
                                          allow_nightly=args.allow_nightly, candidate=args.candidate)))
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as e:
        print(f"Release preflight: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
