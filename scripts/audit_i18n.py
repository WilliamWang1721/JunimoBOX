#!/usr/bin/env python3
"""Static i18n audit: fails if audited UI files pass raw unwrapped Chinese literals
directly to egui rendering/label APIs or reference localize_str() keys missing from src/i18n.rs."""

import re
import sys
from pathlib import Path

CJK = re.compile(r"[\u4e00-\u9fff]")
RAW_UI_CALL = re.compile(
    r"""(?:RichText::new|ui\.label|\.on_hover_text|\.hint_text|\.suffix|\.set_title|\.add_filter)\(\s*"([^"]*)" """
)
LOCALIZE_CALL = re.compile(r"""localize_str\(\s*"((?:[^"\\]|\\.)*)"\s*\)""")
I18N_KEY = re.compile(r"""^\s*\("((?:[^"\\]|\\.)*)"\s*,""", re.M)

AUDITED_FILES = [
    "src/app/live_photo_view.rs",
    "src/app/sections.rs",
]


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    i18n_src = (root / "src/i18n.rs").read_text(encoding="utf-8")
    known_keys = set(I18N_KEY.findall(i18n_src))

    errors: list[str] = []
    for rel in AUDITED_FILES:
        path = root / rel
        if not path.is_file():
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        for lineno, line in enumerate(lines, 1):
            stripped = line.strip()
            if stripped.startswith("//") or stripped.startswith("///"):
                continue
            for m in RAW_UI_CALL.finditer(line):
                if CJK.search(m.group(1)):
                    errors.append(f"{rel}:{lineno}: unwrapped Chinese UI literal: {m.group(1)!r}")
            for m in LOCALIZE_CALL.finditer(line):
                key = m.group(1)
                if CJK.search(key) and key not in known_keys:
                    errors.append(f"{rel}:{lineno}: missing EN translation in src/i18n.rs for: {key!r}")

    if errors:
        print("i18n static audit failed:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(f"i18n static audit passed ({len(AUDITED_FILES)} files checked, {len(known_keys)} EN keys indexed).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
