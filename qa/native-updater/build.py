"""Build a per-lab fake *older* launcher. Never patch the candidate package."""
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
VERSION = "4.3.5-nightly.20261214"


def once(text, old, new):
    if text.count(old) != 1:
        raise RuntimeError("predecessor source did not match the pinned candidate")
    return text.replace(old, new)


def build(lab, offline=False):
    lab.mkdir(mode=0o700)
    src = lab / "old"
    src.mkdir()
    for item in (".cargo", "assets", "src", "companion_mod", "scripts"):
        shutil.copytree(ROOT / item, src / item)
    shutil.copyfile(ROOT / "build.rs", src / "build.rs")
    for name in ("Cargo.toml", "Cargo.lock"):
        raw = (ROOT / name).read_text(encoding="utf-8")
        marker = f'name = "junimobox"\nversion = "{VERSION}"'
        replaced = once(raw, marker, 'name = "junimobox"\nversion = "0.0.1"')
        (src / name).write_text(replaced, encoding="utf-8")

    # Two input seams in this test-only binary: a local release listing and a
    # file-backed start_with() stream. No installer, lock or frame-ack stubs.
    update = src / "src/self_update.rs"
    text = update.read_text(encoding="utf-8")
    start = text.index("fn fetch_release_page(")
    end = text.index("\nfn check_releases(", start)
    mock = '''fn fetch_release_page(page: usize) -> Result<Vec<GhRelease>, Failure> {
    assert_eq!(page, 1);
    let case = PathBuf::from(std::env::var_os("UPDATER_PROBE_CASE").unwrap());
    Ok(serde_json::from_slice(&fs::read(case.join("listing.json")).unwrap()).unwrap())
}
'''
    update.write_text(text[:start] + mock + text[end:], encoding="utf-8")
    with (src / "src/self_update/automatic.rs").open("a", encoding="utf-8") as out:
        out.write("\n" + Path(__file__).with_name("driver.rs.in").read_text(encoding="utf-8"))
    if sys.platform == "linux":
        # In the private diagnostic run only, preserve child stderr inside
        # the ephemeral case. The required acceptance run still uses null.
        handoff = src / "src/self_update/automatic/handoff.rs"
        sink = '''.stderr(if std::env::var_os("JBU_DIAG").is_some() {
            Stdio::inherit()
        } else {
            Stdio::null()
        });'''
        handoff.write_text(once(handoff.read_text(encoding="utf-8"),
                                ".stderr(Stdio::null());", sink), encoding="utf-8")
    main = src / "src/main.rs"
    entry = "fn main() -> eframe::Result {"
    new = "fn main() { self_update::automatic::fixture_main() }\nfn unused_desktop() -> eframe::Result {"
    main.write_text(once(main.read_text(encoding="utf-8"), entry, new), encoding="utf-8")
    args = ["cargo", "build", "--quiet", "--locked", "--bin", "junimobox"]
    if offline:
        args.append("--offline")
    env = dict(os.environ, QA_ONLY_LAB=str(lab), CARGO_TARGET_DIR=str(lab / "build"),
               CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0", CARGO_TERM_COLOR="never")
    # Most of the desktop is deliberately unreachable from the little driver.
    with (lab / "predecessor-build.log").open("wb") as log:
        result = subprocess.run(args, cwd=src, env=env, stdout=log, stderr=log)
    if result.returncode:
        lines = (lab / "predecessor-build.log").read_text(encoding="utf-8", errors="replace").splitlines()
        print("\n".join([line for line in lines if line.startswith("error")][:20] + lines[-16:]))
        result.check_returncode()
    binary = "junimobox.exe" if sys.platform == "win32" else "junimobox"
    shutil.copy2(lab / "build/debug" / binary, lab / binary)


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("use only on a disposable GitHub runner")
    build(Path(os.environ["RUNNER_TEMP"]).resolve() / "jbu-probe")
