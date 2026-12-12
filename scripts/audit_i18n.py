#!/usr/bin/env python3
"""i18n audit for CI.

Two checks:

1. Static audit (always runs, whole tree): the audited UI files must not pass raw
   Chinese literals to egui APIs, and every `localize_str("中文")` key they use must
   have an entry in the English table of src/i18n.rs.

2. Newly-added-code gate (runs when a diff range is given with --range): every
   user-facing Chinese string *added* by the change must be fully translated into
   all supported languages. zh-Hant is converted automatically; English and the
   seven regional tables (fr, ru, es, ja, ko, de, pt-BR) must each have an exact
   entry. Concretely, for added lines in src/**/*.rs:
     - `localize_str("..")`, `tr("..", ..)`, `tr_pair("..", ..)` keys that contain
       Chinese must exist in the EN table and in all 7 regional tables;
     - raw Chinese literals passed straight to egui UI APIs are rejected;
     - keys added to any table in src/i18n.rs must exist in every other table.

Usage: audit_i18n.py [--range BASE..HEAD | BASE...HEAD]
"""

import argparse
from collections import Counter
import re
import subprocess
import sys
from pathlib import Path

CJK = re.compile(r"[一-鿿]")
STR = r'"((?:[^"\\]|\\.)*)"'
RAW_UI_CALL = re.compile(
    r'(?:RichText::new|ui\.label|ui\.heading|ui\.small|ui\.strong|ui\.monospace|ui\.button|ui\.selectable_label|ui\.hyperlink_to|\.on_hover_text|\.hint_text|\.suffix|\.set_title|\.add_filter|egui::Window::new|Window::new)\(\s*"((?:[^"\\]|\\.)*)"',
    re.S,
)
RAW_UI_CALL_2 = re.compile(
    r'(?:ui\.colored_label|ui\.checkbox|ui\.selectable_value|ui\.radio_value)\([^)]*,\s*"((?:[^"\\]|\\.)*)"',
    re.S,
)
PIXEL_UI_CALL = re.compile(
    r'(?:pixel_button|pixel_chip_button|pixel_button_sized|pixel_badge|pixel_checkbox|pixel_bold_label|pixel_search_box)\([^;\n]*?"((?:[^"\\]|\\.)*)"'
)
LOCALIZE_CALL = re.compile(r"""localize_str\(\s*""" + STR + r"""\s*\)""")
TR_CALL = re.compile(r"""(?<![A-Za-z0-9_])(?:tr_pair|tr)\(\s*""" + STR)
EN_ENTRY = re.compile(r"""^\s*\(""" + STR + r"""\s*,""", re.M)
REGIONAL_ENTRY = re.compile(r"""^\s*""" + STR + r"""\s*=>""", re.M)



def collect_audited_files(root: Path) -> list[Path]:
    """All UI files: src/app.rs and every src/app/*.rs."""
    files: list[Path] = []
    if (root / "src/app.rs").is_file():
        files.append(root / "src/app.rs")
    if (root / "src/app").is_dir():
        files.extend(sorted((root / "src/app").glob("*.rs")))
    return files


REGIONAL = {
    "fr": "lookup_fr_exact",
    "ru": "lookup_ru_exact",
    "es": "lookup_es_exact",
    "ja": "lookup_ja_exact",
    "ko": "lookup_ko_exact",
    "de": "lookup_de_exact",
    "pt-BR": "lookup_pt_br_exact",
}


def fn_body(src: str, name: str) -> str:
    m = re.search(rf"^fn {name}\b.*?^}}", src, re.M | re.S)
    if not m:
        raise SystemExit(f"audit_i18n: cannot find `fn {name}` in src/i18n.rs")
    return m.group(0)


def load_tables(i18n_src: str) -> dict[str, set[str]]:
    tables = {"en": set(EN_ENTRY.findall(fn_body(i18n_src, "lookup_en_exact")))}
    for lang, fname in REGIONAL.items():
        tables[lang] = set(REGIONAL_ENTRY.findall(fn_body(i18n_src, fname)))
    return tables


def is_comment(line: str) -> bool:
    return line.strip().startswith("//")


def static_audit(root: Path, tables: dict[str, set[str]]) -> tuple[list[str], int]:
    """Whole-tree check of the UI files: no raw Chinese UI literals, every static key has an EN entry,
    and the EN table has no duplicate keys."""
    en_keys = tables["en"]
    errors = []
    i18n_src = (root / "src/i18n.rs").read_text(encoding="utf-8")
    en_list = EN_ENTRY.findall(fn_body(i18n_src, "lookup_en_exact"))
    for k, cnt in Counter(en_list).items():
        if cnt > 1:
            errors.append(f"src/i18n.rs: duplicate EN translation key ({cnt}x): {k!r}")
    files = collect_audited_files(root)
    for path in files:
        rel = path.relative_to(root).as_posix()
        raw_text = path.read_text(encoding="utf-8")
        # mask // comments, keep line numbers
        masked = re.sub(r"//[^\n]*", lambda m: " " * len(m.group(0)), raw_text)
        for rx in (RAW_UI_CALL, RAW_UI_CALL_2):
            for m in rx.finditer(masked):
                if CJK.search(m.group(1)):
                    lineno = masked.count("\n", 0, m.start()) + 1
                    errors.append(f"{rel}:{lineno}: unwrapped Chinese UI literal: {m.group(1)!r}")
        for lineno, line in enumerate(raw_text.splitlines(), 1):
            if is_comment(line):
                continue
            for m in LOCALIZE_CALL.finditer(line):
                key = m.group(1)
                if CJK.search(key) and key not in en_keys:
                    errors.append(f"{rel}:{lineno}: missing EN translation in src/i18n.rs for: {key!r}")
            for m in PIXEL_UI_CALL.finditer(line):
                key = m.group(1)
                if CJK.search(key) and "{" not in key and key not in en_keys:
                    errors.append(f"{rel}:{lineno}: missing EN translation in src/i18n.rs for pixel_* label: {key!r}")
    return errors, len(files)


def added_lines(root: Path, rng: str) -> dict[str, list[tuple[int, str]]]:
    out = subprocess.run(
        ["git", "diff", "-U0", "--no-color", "--no-ext-diff", rng, "--", "src"],
        cwd=root, capture_output=True, text=True, encoding="utf-8",
    )
    if out.returncode != 0:
        raise SystemExit(f"audit_i18n: git diff {rng} failed: {out.stderr.strip()}")
    files: dict[str, list[tuple[int, str]]] = {}
    cur, lineno = None, 0
    for line in out.stdout.splitlines():
        if line.startswith("+++ "):
            cur = line[6:] if line.startswith("+++ b/") else None
            if cur and not cur.endswith(".rs"):
                cur = None
        elif line.startswith("@@"):
            m = re.search(r"\+(\d+)", line)
            lineno = int(m.group(1)) if m else 0
        elif line.startswith("+") and not line.startswith("+++"):
            if cur:
                files.setdefault(cur, []).append((lineno, line[1:]))
            lineno += 1
    return files


def missing_langs(key: str, tables: dict[str, set[str]]) -> list[str]:
    return [lang for lang, keys in tables.items() if key not in keys]


def base_revision(rng: str) -> str:
    # "A..B" / "A...B" -> A (for ...B git uses merge-base, close enough for key lookup)
    return re.split(r"\.\.\.?", rng, maxsplit=1)[0] or "HEAD"


def keys_at_base(root: Path, rng: str) -> set[str]:
    """Every Chinese UI key already used or defined anywhere in src/ at the base revision.
    Code that was merely moved (e.g. splitting app.rs) is therefore not treated as new."""
    base = base_revision(rng)
    out = subprocess.run(
        ["git", "grep", "-h", "-I", "-e", "", base, "--", "src"],
        cwd=root, capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    keys: set[str] = set()
    if out.returncode not in (0, 1):
        return keys
    text = out.stdout
    for rx in (LOCALIZE_CALL, TR_CALL, PIXEL_UI_CALL, EN_ENTRY, REGIONAL_ENTRY):
        keys.update(rx.findall(text))
    return keys


def diff_gate(root: Path, rng: str, tables: dict[str, set[str]]) -> tuple[list[str], int]:
    errors = []
    checked = 0
    preexisting = keys_at_base(root, rng)
    for rel, lines in added_lines(root, rng).items():
        in_i18n = rel == "src/i18n.rs"
        for lineno, line in lines:
            if is_comment(line):
                continue
            if in_i18n:
                for key in EN_ENTRY.findall(line) + REGIONAL_ENTRY.findall(line):
                    if not CJK.search(key) or key in preexisting:
                        continue
                    checked += 1
                    miss = missing_langs(key, tables)
                    if miss:
                        errors.append(f"{rel}:{lineno}: new i18n key {key!r} is not translated for: {', '.join(miss)}")
                continue
            for rx in (RAW_UI_CALL, RAW_UI_CALL_2):
                for m in rx.finditer(line):
                    if CJK.search(m.group(1)):
                        errors.append(f"{rel}:{lineno}: new unwrapped Chinese UI literal (wrap in localize_str/tr): {m.group(1)!r}")
            keys = (
                [m.group(1) for m in LOCALIZE_CALL.finditer(line)]
                + [m.group(1) for m in TR_CALL.finditer(line)]
                + [m.group(1) for m in PIXEL_UI_CALL.finditer(line) if "{" not in m.group(1)]
            )
            for key in keys:
                if not CJK.search(key) or key in preexisting:
                    continue
                checked += 1
                miss = missing_langs(key, tables)
                if miss:
                    errors.append(f"{rel}:{lineno}: new UI string {key!r} is not translated for: {', '.join(miss)}")
    # de-duplicate while keeping order
    return list(dict.fromkeys(errors)), checked


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--range", help="git revision range of the change to gate, e.g. BASE...HEAD")
    args = ap.parse_args()

    root = Path(__file__).resolve().parent.parent
    tables = load_tables((root / "src/i18n.rs").read_text(encoding="utf-8"))

    errors, n_files = static_audit(root, tables)
    checked = 0
    if args.range:
        gate_errors, checked = diff_gate(root, args.range, tables)
        errors += gate_errors

    if errors:
        print("i18n audit failed:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        print(
            "\nFix: add an exact entry for each key to the EN table and to every regional table "
            "(fr, ru, es, ja, ko, de, pt-BR) in src/i18n.rs; zh-Hant is converted automatically.",
            file=sys.stderr,
        )
        return 1

    gate = f", {checked} newly added strings fully translated ({args.range})" if args.range else ""
    print(f"i18n audit passed ({n_files} files checked, {len(tables['en'])} EN keys indexed{gate}).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
