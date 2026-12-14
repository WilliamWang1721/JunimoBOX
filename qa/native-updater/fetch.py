"""Fetch only exact green, immutable, trusted hosted-candidate artifacts."""
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
import zipfile

REPO = "WilliamWang1721/JunimoBOX"
REPO_ID = 1486546543
SOURCE = "c37cdcb4a99061f7cabad9d8207cdd641c38bb88"
TREE = "4e44de5ebbb11387ba86f30d80978e11e926abd3"
BASE = "b22b4ed869cecfe7bab1a5f88ac7de9e1c2b6db1"
BRANCH = "codex/combined-review-safe-app-updates-20261214"
QA = "qa/native-updater-graphics-20261214"
RUN, CI = 49304042768, 49304042738
LIMIT = 512 * 1024 * 1024
PLATFORMS = {
    ("win32", "amd64"): ("windows-x64", {"JunimoBOX-Setup.exe", "JunimoBox-Windows-x64.zip"}),
    ("linux", "x86_64"): ("linux-x86_64", {"JunimoBOX-Linux-x86_64.tar.gz", "JunimoBOX-x86_64.AppImage"}),
    ("darwin", "arm64"): ("macos-arm64", {"JunimoBOX-arm64.dmg"}),
}
# Outer ZIP hashes verified locally against the completed candidate run.
PINS = {
    "windows-x64": (16761798402, "sha256:ead47b5902c610c0f390f45c8ee00941df7d4c890dada2e9e8cfee7cac24f1ad"),
    "linux-x86_64": (16762065805, "sha256:a975c6c66c7f00b273de159596fa5c6b1916f7a6dc49c3cd718e9287b5d3745a"),
    "macos-arm64": (16762066710, "sha256:66adf7f87c43a69772040db6b698a12fa5f940264e2f4bf2467cfa0ff70d427a"),
}


def require(ok, detail):
    if not ok:
        raise RuntimeError(detail)


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def verify_checkout():
    require(os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted" and
            os.environ.get("GITHUB_REPOSITORY") == REPO and
            os.environ.get("GITHUB_REF") == f"refs/heads/{QA}" and
            os.environ.get("GITHUB_EVENT_NAME") == "push", "wrong runner or trigger")
    require(git("rev-parse", "HEAD") == os.environ["GITHUB_SHA"] and
            git("show", "-s", "--format=%P", "HEAD") == SOURCE and
            git("rev-parse", SOURCE + "^{tree}") == TREE and
            git("show", "-s", "--format=%P", SOURCE) == BASE, "wrong checkout ancestry")
    files = {".github/workflows/native-updater-smoke.yml"}
    files.update("qa/native-updater/" + name for name in
                 ("fetch.py", "driver.rs.in", "build.py", "smoke.py", "window.ps1"))
    changed = set(git("diff", "--name-only", SOURCE, "HEAD").splitlines())
    added = set(git("diff", "--name-only", "--diff-filter=A", SOURCE, "HEAD").splitlines())
    require(changed == added == files and not git("status", "--porcelain"), "non-fixture changes")


class NoRedirects(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


OPEN = urllib.request.build_opener(NoRedirects())


def api(path):
    url = f"https://api.github.com/repos/{REPO}/actions/{path}"
    req = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json", "User-Agent": "JunimoBOX-candidate-verifier",
        "Authorization": "Bearer " + os.environ["READ_TOKEN"]})
    return OPEN.open(req, timeout=45)


def get(path):
    with api(path) as response:
        require(response.status == 200, "cannot verify workflow")
        return json.loads(response.read(2 * 1024 * 1024))


def verify_run(run_id, workflow):
    run = get(f"runs/{run_id}")
    require(run["id"] == run_id and run["event"] == "push" and run["run_attempt"] == 1 and
            run["path"] == ".github/workflows/" + workflow and run["head_sha"] == SOURCE and
            run["head_branch"] == BRANCH and run["repository"]["id"] == REPO_ID and
            run["head_repository"]["id"] == REPO_ID and run["status"] == "completed" and
            run["conclusion"] == "success", "source run not successful or mismatched")


def verify_artifact(key):
    artifact_id, pinned = PINS[key]
    require(artifact_id > 0 and re.fullmatch(r"sha256:[0-9a-f]{64}", pinned), "unset artifact pin")
    meta = get(f"artifacts/{artifact_id}")
    w = meta["workflow_run"]
    require(w["id"] == RUN and w["head_sha"] == SOURCE and w["head_branch"] == BRANCH and
            w["head_repository_id"] == w["repository_id"] == REPO_ID and
            meta["id"] == artifact_id and meta["name"] == f"JunimoBOX-test-{key}-{RUN}" and
            not meta["expired"] and meta["digest"] == pinned and
            0 < meta["size_in_bytes"] <= LIMIT, "artifact does not match pinned source run")
    return meta


def download(meta, path):
    try:
        with api(f"artifacts/{meta['id']}/zip"):
            raise RuntimeError("expected a signed artifact redirect")
    except urllib.error.HTTPError as err:
        with err:
            require(err.code == 302, "could not request artifact")
            signed = err.headers["Location"]
    url = urllib.parse.urlsplit(signed)
    require(url.scheme == "https" and url.hostname and url.username is None and url.port in (None, 443)
            and url.hostname.endswith((".blob.core.windows.net", ".actions.githubusercontent.com")),
            "unexpected artifact storage endpoint")
    # Fresh anonymous request: never forward the API token or log a signed URL.
    check = hashlib.sha256()
    size = 0
    with OPEN.open(signed, timeout=120) as src, path.open("xb") as dest:
        require(src.status == 200, "artifact storage unavailable")
        while block := src.read(1024 * 1024):
            size += len(block)
            require(size <= meta["size_in_bytes"], "unexpected artifact size")
            check.update(block)
            dest.write(block)
    require(size == meta["size_in_bytes"] and "sha256:" + check.hexdigest() == meta["digest"],
            "bad outer artifact SHA-256")


def unpack(path, expected):
    with zipfile.ZipFile(path) as archive:
        entries = archive.infolist()
        require(len(entries) == len(expected) and {item.filename for item in entries} == expected,
                "unexpected layout in Actions artifact")
        for entry in entries:
            kind = stat.S_IFMT(entry.external_attr >> 16)
            require(kind in (0, stat.S_IFREG) and 0 < entry.file_size <= LIMIT, "unsafe artifact entry")
            if entry.filename.endswith("Setup.exe"):
                continue  # The automatic updater takes the ZIP, never a Setup installer.
            with archive.open(entry) as src, (path.parent / entry.filename).open("xb") as dst:
                shutil.copyfileobj(src, dst, 1024 * 1024)


def main():
    verify_checkout()
    key, names = PLATFORMS[(sys.platform, platform.machine().lower())]
    verify_run(CI, "ci.yml")
    verify_run(RUN, "candidate-packages.yml")
    meta = verify_artifact(key)
    tmp = Path(os.environ["RUNNER_TEMP"]).resolve() / "jbu-verified"
    tmp.mkdir(mode=0o700)
    archive = tmp / "artifact.zip"
    download(meta, archive)
    unpack(archive, names)
    print("Verified source, CI, candidate package and archive:", SOURCE, meta["id"], meta["digest"])


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, zipfile.BadZipFile) as problem:
        sys.exit("Native fixture acquisition failed: " + type(problem).__name__)
