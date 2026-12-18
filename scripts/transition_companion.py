"""Reuse one exact published Companion, for the 2026-12-18 Nightly only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile

ROOT = Path(__file__).resolve().parents[1]
TAG = "v4.3.5-nightly.20261218"
DONOR = "v4.3.5-nightly.20261213"
DLL = "JunimoBox.Companion.dll"
PREFIX = "JunimoBOX-Linux-x86_64/Companion/"
ORIGIN = {
    "kind": "reused-published-companion",
    "release": DONOR,
    "tag_commit": "3e1c1f6afed248e3ce44ca200a8ff3630b5d34d1",
    "release_asset_id": 873928646,
    "archive_sha256": "6e332e63efe7f1e1815e1a158b5c89161982eb2a38e79b26fee8dec58d25c71a",
    "manifest_sha256": "348633b507a0a55a5511a1e497e66f17337c403a1dde4d726a838f842cb034c7",
    "dll_sha256": "a42cf8a7d9a328bc66852fb7de2289653f5f3c18abe401cc163344276281e3c8",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def gate(commit):
    if os.environ.get("JUNIMO_TRANSITION_NIGHTLY") != TAG:
        raise ValueError("No carry-forward exemption for this build")
    if subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT).decode().strip() != commit:
        raise ValueError("Unexpected desktop checkout")
    # Cargo version must be checked independently of GitHub ref/environment.
    import re
    m = re.search(r'^version\s*=\s*"([^"]+)"', (ROOT/"Cargo.toml").read_text("utf-8"), re.M)
    if not m or "v" + m.group(1) != TAG:
        raise ValueError("This desktop version may not reuse a Companion")


def verify(directory, commit):
    gate(commit)
    path = directory/DLL
    provenance = directory/"origin.json"
    if path.is_symlink() or provenance.is_symlink() or json.loads(provenance.read_text("utf-8")) != ORIGIN:
        raise ValueError("Invalid carried-forward Companion provenance")
    # On Windows git may materialize the text manifest with CRLF.
    manifest = (ROOT/"companion_mod/manifest.json").read_bytes().replace(b"\r\n", b"\n")
    if digest(manifest) != ORIGIN["manifest_sha256"] or digest(path.read_bytes()) != ORIGIN["dll_sha256"]:
        raise ValueError("Published DLL/manifest digest mismatch")


def prepare(archive, directory, commit):
    gate(commit)
    if digest(archive.read_bytes()) != ORIGIN["archive_sha256"]:
        raise ValueError("Published download digest mismatch")
    directory.mkdir(parents=True, exist_ok=True)
    if any(directory.iterdir()):
        raise ValueError("Refusing to mix artifacts")
    with tarfile.open(archive, "r:gz") as bundle:
        # Read fixed regular members only; never unpack archive-controlled paths.
        def read(name):
            member = bundle.getmember(PREFIX + name)
            if not member.isfile() or member.size > 1024 * 1024:
                raise ValueError("Unexpected donor archive member")
            return bundle.extractfile(member).read()
        if digest(read("manifest.json")) != ORIGIN["manifest_sha256"]:
            raise ValueError("Incorrect donor manifest")
        # Refuse to carry the binary forward over changes to the Companion source.
        source = ROOT/"companion_mod"
        tracked = subprocess.check_output(
            ["git", "ls-files", "-z", "--", "companion_mod"], cwd=ROOT
        ).decode().split("\0")
        for name in filter(None, tracked):
            rel = Path(name).relative_to("companion_mod").as_posix()
            if not rel.startswith("prebuilt/") and not rel.endswith(".md"):
                if read("src/" + rel) != (source/rel).read_bytes().replace(b"\r\n", b"\n"):
                    raise ValueError(f"Companion source changed: {rel}")
        dll = read(DLL)
        if digest(dll) != ORIGIN["dll_sha256"]:
            raise ValueError("Incorrect donor DLL")
        (directory/DLL).write_bytes(dll)
        (directory/"origin.json").write_text(json.dumps(ORIGIN, sort_keys=True) + "\n", encoding="utf-8")
    verify(directory, commit)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("archive", type=Path)
    p.add_argument("directory", type=Path)
    p.add_argument("commit")
    a = p.parse_args()
    prepare(a.archive, a.directory, a.commit)
