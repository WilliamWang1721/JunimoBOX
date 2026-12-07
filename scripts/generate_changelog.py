#!/usr/bin/env python3
"""Generate bundled assets/changelog.json and dist/RELEASE_NOTES.md from git commits."""
import datetime
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO_TOML = ROOT / "Cargo.toml"
CHANGELOG_JSON = ROOT / "assets" / "changelog.json"
RELEASE_NOTES = ROOT / "dist" / "RELEASE_NOTES.md"


def read_cargo_version() -> str:
    text = CARGO_TOML.read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    return m.group(1) if m else "0.0.0"


def git_output(args: list[str]) -> str:
    try:
        out = subprocess.check_output(["git", *args], cwd=ROOT, stderr=subprocess.DEVNULL)
        return out.decode("utf-8", errors="replace").strip()
    except Exception:
        return ""


def collect_commits() -> tuple[str, list[str]]:
    tags_raw = git_output(["tag", "--sort=-v:refname"])
    tags = [t.strip() for t in tags_raw.splitlines() if t.strip()]
    head_tag = git_output(["describe", "--tags", "--exact-match"])
    prev_tag = ""
    for t in tags:
        if t != head_tag:
            prev_tag = t
            break
    rev_range = f"{prev_tag}..HEAD" if prev_tag else "-n25"
    log_args = ["log", "--no-merges", "--pretty=format:%s"]
    if prev_tag:
        log_args.append(rev_range)
    else:
        log_args.extend(["-n", "25"])
    raw = git_output(log_args)
    commits = [line.strip() for line in raw.splitlines() if line.strip()]
    return prev_tag, commits


def categorize(commits: list[str]) -> dict[str, list[str]]:
    buckets: dict[str, list[str]] = {
        "新功能与升级": [],
        "界面与体验": [],
        "修复与优化": [],
        "构建与工程": [],
    }
    for c in commits:
        low = c.lower()
        if any(k in low for k in ("fix", "bug", "repair", "crash", "stale", "修复", "修正")):
            buckets["修复与优化"].append(c)
        elif any(k in low for k in ("ui", "home", "board", "theme", "icon", "style", "界面", "主题", "样式", "设置")):
            buckets["界面与体验"].append(c)
        elif any(k in low for k in ("ci", "workflow", "packaging", "release", "build", "打包", "构建")):
            buckets["构建与工程"].append(c)
        else:
            buckets["新功能与升级"].append(c)
    return {k: v for k, v in buckets.items() if v}


def main() -> int:
    version = os.environ.get("RELEASE_VERSION", "").lstrip("v") or read_cargo_version()
    today = datetime.date.today().isoformat()
    prev_tag, commits = collect_commits()
    sections_map = categorize(commits)
    if not sections_map:
        sections_map = {"新功能与升级": [f"Release v{version}"]}

    entry = {
        "version": version,
        "date": today,
        "summary": f"基于 {prev_tag or '近期提交'} 以来的 {len(commits)} 条提交自动生成",
        "sections": [{"title": k, "items": v} for k, v in sections_map.items()],
    }

    existing: list[dict] = []
    if CHANGELOG_JSON.is_file():
        try:
            existing = json.loads(CHANGELOG_JSON.read_text(encoding="utf-8"))
        except Exception:
            existing = []
    existing = [e for e in existing if e.get("version") != version]
    existing.insert(0, entry)
    existing = existing[:15]

    CHANGELOG_JSON.parent.mkdir(parents=True, exist_ok=True)
    CHANGELOG_JSON.write_text(json.dumps(existing, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    RELEASE_NOTES.parent.mkdir(parents=True, exist_ok=True)
    lines = [f"## JunimoBox v{version} ({today})", "", entry["summary"], ""]
    for sec in entry["sections"]:
        lines.append(f"### {sec['title']}")
        for item in sec["items"]:
            lines.append(f"- {item}")
        lines.append("")
    RELEASE_NOTES.write_text("\n".join(lines), encoding="utf-8")
    print(f"Generated changelog for v{version} ({len(commits)} commits)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
