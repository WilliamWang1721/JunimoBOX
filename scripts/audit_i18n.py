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
import re
import subprocess
import sys
from pathlib import Path

CJK = re.compile(r"[一-鿿]")
STR = r'"((?:[^"\\]|\\.)*)"'
RAW_UI_CALL = re.compile(
    r'''(?:RichText::new|ui\.label|\.on_hover_text|\.hint_text|\.suffix|\.set_title|\.add_filter)\(\s*"([^"]*)"'''
)
LOCALIZE_CALL = re.compile(r"""localize_str\(\s*""" + STR + r"""\s*\)""")
TR_CALL = re.compile(r"""(?<![A-Za-z0-9_])(?:tr_pair|tr)\(\s*""" + STR)
EN_ENTRY = re.compile(r"""^\s*\(""" + STR + r"""\s*,""", re.M)
REGIONAL_ENTRY = re.compile(r"""^\s*""" + STR + r"""\s*=>""", re.M)

AUDITED_FILES = [
    "src/app/live_photo_view.rs",
    "src/app/sections.rs",
]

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


def static_audit(root: Path, en_keys: set[str]) -> list[str]:
    errors = []
    for rel in AUDITED_FILES:
        path = root / rel
        if not path.is_file():
            continue
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if is_comment(line):
                continue
            for m in RAW_UI_CALL.finditer(line):
                if CJK.search(m.group(1)):
                    errors.append(f"{rel}:{lineno}: unwrapped Chinese UI literal: {m.group(1)!r}")
            for m in LOCALIZE_CALL.finditer(line):
                key = m.group(1)
                if CJK.search(key) and key not in en_keys:
                    errors.append(f"{rel}:{lineno}: missing EN translation in src/i18n.rs for: {key!r}")
    return errors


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


def diff_gate(root: Path, rng: str, tables: dict[str, set[str]]) -> tuple[list[str], int]:
    errors = []
    checked = 0
    for rel, lines in added_lines(root, rng).items():
        in_i18n = rel == "src/i18n.rs"
        for lineno, line in lines:
            if is_comment(line):
                continue
            if in_i18n:
                for key in EN_ENTRY.findall(line) + REGIONAL_ENTRY.findall(line):
                    if not CJK.search(key):
                        continue
                    checked += 1
                    miss = missing_langs(key, tables)
                    if miss:
                        errors.append(f"{rel}:{lineno}: new i18n key {key!r} is not translated for: {', '.join(miss)}")
                continue
            for m in RAW_UI_CALL.finditer(line):
                if CJK.search(m.group(1)):
                    errors.append(f"{rel}:{lineno}: new unwrapped Chinese UI literal (wrap in localize_str/tr): {m.group(1)!r}")
            keys = [m.group(1) for m in LOCALIZE_CALL.finditer(line)] + [m.group(1) for m in TR_CALL.finditer(line)]
            for key in keys:
                if not CJK.search(key):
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

    errors = static_audit(root, tables["en"])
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
    print(f"i18n audit passed ({len(AUDITED_FILES)} files checked, {len(tables['en'])} EN keys indexed{gate}).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
