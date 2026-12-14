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
SOURCE = "7805e844c5046e230d9084c5c2d1e1004d0e37e6"
TREE = "da39300035c0a06243878dba3309869743485c8d"
BASE = "7305efaa9abce7b5bd5d43423e6235e3a2785ce7"
BRANCH = "codex/combined-review-safe-updates-v2-20261214"
QA = "qa/native-updater-integrated-20261214"
RUN, CI = 49313592567, 49313592605
LIMIT = 512 * 1024 * 1024
PLATFORMS = {
    ("win32", "amd64"): ("windows-x64", {"JunimoBOX-Setup.exe", "JunimoBox-Windows-x64.zip"}),
    ("linux", "x86_64"): ("linux-x86_64", {"JunimoBOX-Linux-x86_64.tar.gz", "JunimoBOX-x86_64.AppImage"}),
    ("darwin", "arm64"): ("macos-arm64", {"JunimoBOX-arm64.dmg"}),
}
# Outer ZIP hashes verified locally against the completed candidate run.
PINS = {
    "windows-x64": (16769576190, "sha256:c27e63753e1343ffc2f669c483f1d479e7234a622935596c2953b2b905f8188f"),
    "linux-x86_64": (16766341662, "sha256:5600a7f8b3a88ff48d9e1e8619c44b3ab21e433b05c049a94fb75716fa10f927"),
    "macos-arm64": (16767141214, "sha256:e75f83cdfa453bef7990564771a2dd48a017e9e176ac077be70e007453eac2b2"),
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
    require(run["id"] == run_id and run["event"] == "push" and run["run_attempt"] == (2 if run_id == CI else 1) and
            run["path"] == ".github/workflows/" + workflow and run["head_sha"] == SOURCE and
            run["head_branch"] == BRANCH and run["repository"]["id"] == REPO_ID and
            run["head_repository"]["id"] == REPO_ID and run["status"] == "completed" and
            run["conclusion"] == "success", "source run not successful or mismatched")


# Attempt 1 timed out fetching Ubuntu system dependencies for Chromium.
# Only its exact replacement may supply the missing browser check. The pack
# is bound to the original green attempt, never a re-uploaded artifact.
CANCELLED = 151737434472
RETRY = 151750489697
CHROMIUM = "Check narrow layouts and interaction in Chromium"
JOBS = {
    CI: {
        151737433540: "i18n audit",
        151737434118: "Unit tests",
        151737434182: "Unit tests",
        151737434428: "Optimized build",
        CANCELLED: CHROMIUM,
        151737434591: "Unit tests",
    },
    RUN: {
        151737431958: "Build and check macOS DMG",
        151737432415: "Smoke-test Windows Setup and all four app launches",
        151737432448: "Build and check Linux tarball and AppImage",
    },
}
# GitHub lists the five carried-forward successful results under new IDs
# as well as the rerun Chromium job. Require both complete snapshots.
SECOND = {
    RETRY: CHROMIUM,
    151750494329: "Unit tests",
    151750494702: "Unit tests",
    151750566857: "i18n audit",
    151750567964: "Unit tests",
    151750598288: "Optimized build",
}
JOBS[CI].update(SECOND)


def verify_jobs(run_id):
    expected = JOBS[run_id]
    raw = get(f"runs/{run_id}/jobs?filter=all&per_page=100")
    require(raw["total_count"] == len(raw["jobs"]) == len(expected) and
            {j["id"] for j in raw["jobs"]} == set(expected), "unexpected job history")
    for job in raw["jobs"]:
        key = job["id"]
        outcome = "cancelled" if key == CANCELLED else "success"
        require(job["run_id"] == run_id and job["head_sha"] == SOURCE and
                job["run_attempt"] == (2 if key in SECOND else 1) and
                job["status"] == "completed" and job["conclusion"] == outcome,
                "wrong job, attempt or result")
        matches = [step["conclusion"] for step in job["steps"] if step["name"] == expected[key]]
        require(matches == [outcome], "required native validation step did not match")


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
    verify_jobs(CI)
    verify_jobs(RUN)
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
