"""Fail CI when desktop package metadata advertises a different project license."""
from pathlib import Path
import tomllib
import xml.etree.ElementTree as ET


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    cargo = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    appstream = ET.parse(root / "packaging/flatpak/io.github.williamwang1721.JunimoBox.metainfo.xml")
    expected = cargo["package"]["license"]
    found = appstream.getroot().findtext("project_license")
    if expected != found:
        print(f"AppStream project_license mismatch: expected {expected!r}, found {found!r}")
        return 1
    print(f"AppStream and Cargo project licenses match: {expected}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
