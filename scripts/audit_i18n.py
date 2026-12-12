#!/usr/bin/env python3
"""Static i18n audit: automatically scans src/app.rs and all src/app/*.rs UI files,
failing if raw unwrapped Chinese literals (single- or multi-line) are passed directly
to egui rendering/label APIs, if localize_str() / pixel_*() static Chinese keys are
missing from src/i18n.rs, or if lookup_en_exact contains duplicate keys."""

import re
import sys
from collections import Counter
from pathlib import Path

CJK = re.compile(r"[\u4e00-\u9fff]")
RAW_UI_CALL = re.compile(
    r'(?:RichText::new|ui\.label|ui\.heading|ui\.small|ui\.strong|ui\.monospace|ui\.button|ui\.selectable_label|ui\.hyperlink_to|\.on_hover_text|\.hint_text|\.suffix|\.set_title|\.add_filter|egui::Window::new|Window::new)\(\s*"((?:[^"\\]|\\.)*)"',
    re.S,
)
RAW_UI_CALL_2 = re.compile(
    r'(?:ui\.colored_label|ui\.checkbox|ui\.selectable_value|ui\.radio_value)\([^)]*,\s*"((?:[^"\\]|\\.)*)"',
    re.S,
)
LOCALIZE_CALL = re.compile(r'localize_str\(\s*"((?:[^"\\]|\\.)*)"\s*\)')
PIXEL_UI_CALL = re.compile(
    r'(?:pixel_button|pixel_chip_button|pixel_button_sized|pixel_badge|pixel_checkbox|pixel_bold_label|pixel_search_box)\([^;\n]*?"((?:[^"\\]|\\.)*)"'
)
I18N_KEY = re.compile(r'^\s*\("((?:[^"\\]|\\.)*)"\s*,', re.M)


def collect_audited_files(root: Path) -> list[Path]:
    files: list[Path] = []
    app_root = root / "src/app.rs"
    if app_root.is_file():
        files.append(app_root)
    app_dir = root / "src/app"
    if app_dir.is_dir():
        files.extend(sorted(app_dir.glob("*.rs")))
    return files


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    i18n_src = (root / "src/i18n.rs").read_text(encoding="utf-8")
    en_block = i18n_src.split("fn lookup_en_exact", 1)[1].split("fn translate_en_dynamic", 1)[0]
    en_keys = I18N_KEY.findall(en_block)
    known_keys = set(en_keys)
    audited_files = collect_audited_files(root)

    errors: list[str] = []
    for k, cnt in Counter(en_keys).items():
        if cnt > 1:
            errors.append(f"src/i18n.rs: duplicate EN translation key ({cnt}x): {k!r}")

    for path in audited_files:
        rel = path.relative_to(root).as_posix()
        raw_text = path.read_text(encoding="utf-8")
        # Mask // line comments while preserving line numbers for multi-line matching
        masked = re.sub(r"//[^\n]*", lambda m: " " * len(m.group(0)), raw_text)
        for rx in (RAW_UI_CALL, RAW_UI_CALL_2):
            for m in rx.finditer(masked):
                if CJK.search(m.group(1)):
                    lineno = masked.count("\n", 0, m.start()) + 1
                    errors.append(
                        f"{rel}:{lineno}: unwrapped Chinese UI literal: {m.group(1)!r}"
                    )
        for lineno, line in enumerate(raw_text.splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("//") or stripped.startswith("///"):
                continue
            for m in LOCALIZE_CALL.finditer(line):
                key = m.group(1)
                if CJK.search(key) and key not in known_keys:
                    errors.append(
                        f"{rel}:{lineno}: missing EN translation in src/i18n.rs for: {key!r}"
                    )
            for m in PIXEL_UI_CALL.finditer(line):
                key = m.group(1)
                if CJK.search(key) and "{" not in key and key not in known_keys:
                    errors.append(
                        f"{rel}:{lineno}: missing EN translation in src/i18n.rs for pixel_* label: {key!r}"
                    )

    if errors:
        print("i18n static audit failed:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"i18n static audit passed ({len(audited_files)} files checked, {len(known_keys)} EN keys indexed)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
