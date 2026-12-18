#!/usr/bin/env python3
"""Record and verify a same-run, source-built Companion artifact."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys


DLL = "JunimoBox.Companion.dll"
METADATA = "build.json"
ROOT = Path(__file__).resolve().parents[1]


def metadata(directory: Path, commit: str) -> dict[str, str]:
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Expected the full release commit SHA")
    dll = directory / DLL
    if not dll.is_file() or dll.is_symlink():
        raise ValueError(f"Missing source-built {DLL}: {dll}")
    subprocess.run(
        [sys.executable, str(ROOT / "scripts/check_companion_dll.py"), str(dll)], check=True
    )
    manifest = json.loads((ROOT / "companion_mod/manifest.json").read_text(encoding="utf-8"))
    if manifest["EntryDll"] != DLL:
        raise ValueError("Companion manifest and artifact entry DLL names do not match")
    version = manifest["Version"]
    source = (ROOT / "companion_mod/ModEntry.cs").read_text(encoding="utf-8")
    declared_version = re.search(r'\bconst\s+string\s+ModVersion\s*=\s*"([^"]+)"', source)
    if not declared_version or declared_version.group(1) != version:
        raise ValueError("Companion source ModVersion does not match manifest Version")
    data = dll.read_bytes()
    if "gmcm_live_callbacks".encode("utf-16-le") not in data:
        raise ValueError("Release Companion is missing the GMCM live-callback marker")
    return {
        "commit": commit,
        "version": version,
        "sha256": hashlib.sha256(data).hexdigest(),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("record", "verify"))
    parser.add_argument("artifact", type=Path)
    parser.add_argument("commit")
    args = parser.parse_args()
    try:
        if args.action == "verify" and os.environ.get("JUNIMO_TRANSITION_NIGHTLY"):
            from transition_companion import verify
            verify(args.artifact, args.commit)
            print("Verified carried-forward Companion (not rebuilt)")
            return 0
        expected = metadata(args.artifact, args.commit)
        path = args.artifact / METADATA
        if args.action == "record":
            path.write_text(json.dumps(expected, sort_keys=True) + "\n", encoding="utf-8")
        elif json.loads(path.read_text(encoding="utf-8")) != expected:
            raise ValueError("Companion artifact commit, version, or SHA-256 does not match")
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as exc:
        print(f"Release Companion: {exc}", file=sys.stderr)
        return 1
    print(f"Companion v{expected['version']} {expected['commit']}: SHA-256 {expected['sha256']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
