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

Usage: audit_i18n.py [--range BASE | BASE..HEAD | BASE...HEAD]
"""

import argparse
from bisect import bisect_right
from collections import Counter
from dataclasses import dataclass
import re
import subprocess
import sys
from pathlib import Path

CJK = re.compile(r"[一-鿿]")
STR = r'"((?:[^"\\]|\\.)*)"'
# Tokenize only enough Rust to find whole literal arguments, while ignoring
# comments (including nested block comments) and syntax-looking text inside
# literals. Keep source offsets so an added continuation line is auditable.
TOKEN = re.compile(
    r'(?P<line>//[^\n]*)|(?P<block>/\*)'
    r'|(?P<raw>(?:br|cr|r)(?P<hash>#{0,255})")'
    r'|(?P<string>[bc]?"(?:[^"\\]|\\[\s\S])*")'
    r"|(?P<char>b?'(?:[^'\\\n]|\\(?:u\{[a-fA-F0-9_]+\}|x[a-fA-F0-9]{2}|.))')"
    r'|(?P<ident>[A-Za-z_][A-Za-z_0-9]*)|(?P<punct>[^\s])'
)
BLOCK_MARKER = re.compile(r"/\*|\*/")

PIXEL_ARG = {
    "pixel_button": 1, "pixel_chip_button": 1, "pixel_button_sized": 1,
    "pixel_badge": 1, "pixel_bold_label": 1, "pixel_checkbox": 2, "pixel_search_box": 2,
}
UI_ARG = {
    "label": 0, "heading": 0, "small": 0, "strong": 0, "monospace": 0,
    "button": 0, "selectable_label": 1, "hyperlink_to": 0, "colored_label": 1,
    "checkbox": 1, "selectable_value": 2, "radio_value": 2,
}
METHOD_ARG = {
    "on_hover_text": 0, "hint_text": 0, "suffix": 0, "set_title": 0, "add_filter": 0,
}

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


@dataclass(frozen=True)
class Token:
    kind: str
    text: str
    start: int
    end: int


@dataclass(frozen=True)
class UiLiteral:
    kind: str
    key: str
    start: int
    end: int


def source_tokens(source: str) -> list[Token]:
    pos = 0
    tokens = []
    while match := TOKEN.search(source, pos):
        kind = match.lastgroup
        pos = match.end()
        if kind == "line":
            continue
        if kind == "block":
            depth = 1
            while depth and (end := BLOCK_MARKER.search(source, pos)):
                depth += 1 if end.group() == "/*" else -1
                pos = end.end()
            if depth:
                break
            continue
        if kind == "raw":
            separator = '"' + match["hash"]
            end = source.find(separator, pos)
            if end < 0:
                break
            value = source[pos:end]
            pos = end + len(separator)
            tokens.append(Token("string", value, match.start(), pos))
        elif kind == "string":
            # Exact-table keys are compared in the same source spelling.
            value = source[source.index('"', match.start(), pos) + 1:pos - 1]
            tokens.append(Token(kind, value, match.start(), pos))
        else:
            tokens.append(Token(kind, match.group(), match.start(), pos))
    return tokens


def top_level_arguments(tokens: list[Token], opening: int):
    stack = [")"]
    begin = opening + 1
    args = []
    pairs = {"(": ")", "[": "]", "{": "}"}
    for i in range(begin, len(tokens)):
        tok = tokens[i]
        if tok.kind != "punct":
            continue
        if tok.text in pairs:
            stack.append(pairs[tok.text])
        elif tok.text in (")", "]", "}"):
            if tok.text != stack[-1]:
                return [], i
            stack.pop()
            if not stack:
                args.append(tokens[begin:i])
                return args, i
        elif tok.text == "," and len(stack) == 1:
            args.append(tokens[begin:i])
            begin = i + 1
    return [], opening


def literal_argument(arg: list[Token]):
    if arg and arg[0].kind == "punct" and arg[0].text == "&":
        arg = arg[1:]
    if len(arg) == 1 and arg[0].kind == "string":
        yield arg[0]


def ui_literals(tokens: list[Token]):
    for index, t in enumerate(tokens[:-1]):
        if t.kind != "ident" or tokens[index + 1].text != "(":
            continue
        name = t.text
        if name in {"localize_str", "tr", "tr_pair"}:
            kind, arg_idx = ("localize" if name == "localize_str" else "tr"), 0
        elif name in PIXEL_ARG:
            kind, arg_idx = "pixel", PIXEL_ARG[name]
        elif name in METHOD_ARG and index >= 1 and tokens[index - 1].text == ".":
            kind, arg_idx = "raw", METHOD_ARG[name]
        elif name in UI_ARG and index >= 2 and [u.text for u in tokens[index - 2:index]] == ["ui", "."]:
            kind, arg_idx = "raw", UI_ARG[name]
        elif (
            name == "new" and index >= 3 and tokens[index - 3].text in {"RichText", "Window"}
            and [u.text for u in tokens[index - 2:index]] == [":", ":"]
        ):
            kind, arg_idx = "raw", 0
        else:
            continue
        args, closing = top_level_arguments(tokens, index + 1)
        if arg_idx >= len(args):
            continue
        arg = args[arg_idx]
        literals = list(literal_argument(arg))
        if kind == "pixel" and arg and arg[0].kind == "ident" and arg[0].text == "if":
            # Pixel labels also commonly use a simple `if condition { "…" }
            # else { "…" }`. Audit literal branches, not strings in
            # condition expressions, nested calls, or format strings.
            for x, u in enumerate(arg[:-2]):
                if (
                    u.kind == "punct" and u.text == "{"
                    and arg[x + 1].kind == "string"
                    and arg[x + 2].kind == "punct" and arg[x + 2].text == "}"
                ):
                    literals.append(arg[x + 1])
        for literal in literals:
            if kind == "pixel" and "{" in literal.text:
                continue
            yield UiLiteral(kind, literal.text, t.start, tokens[closing].end)


def newlines(source: str) -> list[int]:
    return [m.start() for m in re.finditer("\n", source)]


def line_at(breaks: list[int], offset: int) -> int:
    return bisect_right(breaks, offset) + 1


def static_audit(root: Path, tables: dict[str, set[str]]) -> tuple[list[str], int]:
    """Whole-tree check: no raw Chinese UI literals, every static localized
    label has an EN entry, and the EN table has no duplicate keys."""
    return static_audit_sources(
        {p.relative_to(root).as_posix(): p.read_text(encoding="utf-8") for p in collect_audited_files(root)},
        (root / "src/i18n.rs").read_text(encoding="utf-8"),
        tables,
    )


def static_audit_sources(
    sources: dict[str, str], i18n_src: str, tables: dict[str, set[str]]
) -> tuple[list[str], int]:
    errors = []
    en_list = EN_ENTRY.findall(fn_body(i18n_src, "lookup_en_exact"))
    for k, count in Counter(en_list).items():
        if count > 1:
            errors.append(f"src/i18n.rs: duplicate EN translation key ({count}x): {k!r}")
    for rel, source in sources.items():
        breaks = newlines(source)
        for item in ui_literals(source_tokens(source)):
            if not CJK.search(item.key):
                continue
            line = line_at(breaks, item.start)
            if item.kind == "raw":
                errors.append(f"{rel}:{line}: unwrapped Chinese UI literal: {item.key!r}")
            elif item.kind in {"pixel", "localize"} and item.key not in tables["en"]:
                label = " for pixel_* label" if item.kind == "pixel" else ""
                errors.append(f"{rel}:{line}: missing EN translation in src/i18n.rs{label} for: {item.key!r}")
    return list(dict.fromkeys(errors)), len(sources)


def git(root: Path, *args: str) -> str:
    result = subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, encoding="utf-8")
    if result.returncode:
        raise SystemExit(f"audit_i18n: git {args[0]} failed: {result.stderr.strip()}")
    return result.stdout


def comparison_revisions(root: Path, rng: str) -> tuple[str, str | None]:
    base, separator, target = re.split(r"(\.\.\.?|$)", rng, maxsplit=1)
    base = git(root, "rev-parse", "--verify", "--end-of-options", f"{base or 'HEAD'}^{{commit}}").strip()
    if not separator:
        return base, None
    target = git(root, "rev-parse", "--verify", "--end-of-options", f"{target or 'HEAD'}^{{commit}}").strip()
    if separator == "...":
        base = git(root, "merge-base", base, target).strip()
    return base, target


def added_lines(root: Path, base: str, target: str | None) -> dict[str, set[int]]:
    refs = [base, target] if target else [base]
    out = git(root, "diff", "-U0", "--no-color", "--no-ext-diff", "--no-renames", *refs, "--", "src")
    files: dict[str, set[int]] = {}
    current, lineno = None, 0
    in_hunk = False
    for line in out.splitlines():
        if line.startswith("diff --git"):
            current, in_hunk = None, False
        elif not in_hunk and line.startswith("+++ b/"):
            current = line[6:].removesuffix("\t")
            if not current.endswith(".rs"):
                current = None
        elif line.startswith("@@"):
            match = re.search(r"\+(\d+)", line)
            lineno = int(match[1]) if match else 0
            in_hunk = current is not None
        elif in_hunk and line.startswith("+"):
            files.setdefault(current, set()).add(lineno)
            lineno += 1
        elif in_hunk and line.startswith(" "):
            lineno += 1
    return files


def missing_langs(key: str, tables: dict[str, set[str]]) -> list[str]:
    return [lang for lang, keys in tables.items() if key not in keys]


def rust_paths_at(root: Path, revision: str) -> list[str]:
    return [p for p in git(root, "ls-tree", "-rz", "--name-only", revision, "--", "src").split("\0") if p.endswith(".rs")]


def source_at(root: Path, revision: str | None, path: str) -> str:
    if revision is None:
        return (root / path).read_text(encoding="utf-8")
    return git(root, "show", f"{revision}:{path}")


@dataclass
class Baseline:
    localized: set[str]
    literals: set[str]

    def classify(self, key: str) -> str:
        if key in self.localized:
            return "existing"
        if key in self.literals:
            return "existing literal newly localized"
        return "new"


def keys_at_base(root: Path, base: str) -> Baseline:
    # Read complete files individually rather than concatenating their lines:
    # a match must not start in one file and end in another. Existing raw
    # literals are tracked but are NOT exempt when localized for the first time.
    localized, literals = set(), set()
    for path in rust_paths_at(root, base):
        src = source_at(root, base, path)
        tokens = source_tokens(src)
        literals.update(t.text for t in tokens if t.kind == "string" and CJK.search(t.text))
        localized.update(m.key for m in ui_literals(tokens) if m.kind != "raw" and CJK.search(m.key))
        if path == "src/i18n.rs":
            for table in load_tables(src).values():
                localized.update(table)
    return Baseline(localized, literals)


def intersects(changed: set[int], start: int, end: int) -> bool:
    # Most calls are short; avoid sweeping all changed lines for each call.
    return any(n in changed for n in range(start, end + 1))


def diff_gate(
    root: Path, base: str, target: str | None, tables: dict[str, set[str]]
) -> tuple[list[str], int]:
    errors = []
    checked = 0
    previous = keys_at_base(root, base)
    for rel, changed in added_lines(root, base, target).items():
        source = source_at(root, target, rel)
        breaks = newlines(source)
        if rel == "src/i18n.rs":
            # Table regexes are anchored and can span whitespace. Report
            # against the key rather than a preceding blank/indentation line.
            for rx in (EN_ENTRY, REGIONAL_ENTRY):
                for match in rx.finditer(source):
                    key = match[1]
                    first = line_at(breaks, match.start(1))
                    last = line_at(breaks, match.end(1))
                    if not CJK.search(key) or not intersects(changed, first, last):
                        continue
                    category = previous.classify(key)
                    if category == "existing":
                        continue
                    checked += 1
                    miss = missing_langs(key, tables)
                    if miss:
                        errors.append(f"{rel}:{first}: {category} i18n key {key!r} is not translated for: {', '.join(miss)}")
            continue
        for item in ui_literals(source_tokens(source)):
            first, last = line_at(breaks, item.start), line_at(breaks, item.end - 1)
            if not CJK.search(item.key) or not intersects(changed, first, last):
                continue
            if item.kind == "raw":
                errors.append(f"{rel}:{first}: new unwrapped Chinese UI literal (wrap in localize_str/tr): {item.key!r}")
                continue
            category = previous.classify(item.key)
            if category == "existing":
                continue
            checked += 1
            miss = missing_langs(item.key, tables)
            if miss:
                errors.append(f"{rel}:{first}: {category} UI string {item.key!r} is not translated for: {', '.join(miss)}")
    return list(dict.fromkeys(errors)), checked


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--range", help="audit BASE against the worktree, or a git range BASE..TARGET / BASE...TARGET")
    args = ap.parse_args()

    root = Path(__file__).resolve().parent.parent
    base, target = comparison_revisions(root, args.range) if args.range else (None, None)
    i18n_src = source_at(root, target, "src/i18n.rs")
    tables = load_tables(i18n_src)
    if target:
        paths = [p for p in rust_paths_at(root, target) if p == "src/app.rs" or re.fullmatch(r"src/app/[^/]+\.rs", p)]
        errors, n_files = static_audit_sources({p: source_at(root, target, p) for p in paths}, i18n_src, tables)
    else:
        errors, n_files = static_audit(root, tables)
    checked = 0
    if base:
        gate_errors, checked = diff_gate(root, base, target, tables)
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
