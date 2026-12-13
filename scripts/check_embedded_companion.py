#!/usr/bin/env python3
"""Verify that a packaged executable contains the exact fresh Companion bundle."""

import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("artifact", type=Path)
    args = parser.parse_args()

    binary = args.executable.read_bytes()
    manifest = (ROOT / "companion_mod" / "manifest.json").read_bytes()
    dll = (args.artifact / "JunimoBox.Companion.dll").read_bytes()
    version = json.loads(manifest)["Version"]
    if not isinstance(version, str) or not version or version.encode("utf-16-le") not in dll:
        parser.exit(1, f"{args.executable}: DLL does not declare the matching Companion version\n")
    if not dll.startswith(b"MZ") or dll not in binary:
        parser.exit(1, f"{args.executable}: exact source-built Companion DLL is not embedded\n")
    if not manifest or manifest not in binary:
        parser.exit(1, f"{args.executable}: matching Companion manifest is not embedded\n")
    print(f"{args.executable}: exact Companion DLL and manifest verified")


if __name__ == "__main__":
    main()
