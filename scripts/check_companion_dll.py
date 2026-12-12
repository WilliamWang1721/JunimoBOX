#!/usr/bin/env python3
"""Reject a Companion DLL missing the desktop client's required routes."""

import pathlib
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print(f"Usage: {sys.argv[0]} <JunimoBox.Companion.dll>", file=sys.stderr)
        return 2
    path = pathlib.Path(sys.argv[1])
    try:
        data = path.read_bytes()
    except OSError as exc:
        print(exc, file=sys.stderr)
        return 1
    for route in ("/v1/livephoto/start", "/v1/handshake"):
        if not data.startswith(b"MZ") or route.encode("utf-16-le") not in data:
            print(f"{path}: incompatible Companion DLL (missing {route})", file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
