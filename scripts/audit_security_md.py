#!/usr/bin/env python3
"""Fails if an outbound host literal appears in non-test source but is not documented in SECURITY.md.

Keeps the audit index honest: adding a new network endpoint requires listing it in section 3.
Usage: audit_security_md.py
"""

import re
import sys
from pathlib import Path

HOST = re.compile(r"""https?://([A-Za-z0-9][A-Za-z0-9.-]*\.[A-Za-z]{2,}|localhost|127\.0\.0\.1)""")
IGNORE = re.compile(r"(^|\.)(example\.(com|org)|example|w3\.org|localhost)$|evil|^127\.0\.0\.1$|^ns\.(adobe|google)\.com$")
SCAN_DIRS = [("src", "*.rs"), ("tsnet_helper", "*.go"), ("companion_mod", "*.cs")]


def source_hosts(root: Path) -> dict[str, str]:
    found: dict[str, str] = {}
    for d, pat in SCAN_DIRS:
        for path in sorted((root / d).rglob(pat)):
            in_tests = False
            for lineno, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                s = line.strip()
                if s.startswith("#[cfg(test)]"):
                    in_tests = True  # test modules sit at the end of each file
                if in_tests or s.startswith("//") or "assert" in s:
                    continue
                for m in HOST.finditer(line):
                    host = m.group(1).lower()
                    if not IGNORE.search(host):
                        found.setdefault(host, f"{path.relative_to(root)}:{lineno}")
    return found


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    doc = (root / "SECURITY.md").read_text(encoding="utf-8").lower()
    missing = {h: w for h, w in source_hosts(root).items() if h not in doc}
    if missing:
        print("SECURITY.md audit failed: outbound hosts in source are not documented:", file=sys.stderr)
        for h, w in sorted(missing.items()):
            print(f"  - {h}  (first seen at {w})", file=sys.stderr)
        print("\nAdd each host to the network egress table (section 3) of SECURITY.md.", file=sys.stderr)
        return 1
    print(f"SECURITY.md audit passed ({len(source_hosts(root))} outbound hosts documented).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
