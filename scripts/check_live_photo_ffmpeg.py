"""Validate the exact auxiliary encoder staged into an official app package."""
import argparse
import platform
import struct
import subprocess
from pathlib import Path


def check(root: Path):
    os_name = platform.system()
    arch = platform.machine().lower()
    encoder = root / ("ffmpeg.exe" if os_name == "Windows" else "ffmpeg")
    for name in (
        "NOTICE.txt",
        "FFmpeg-COPYING.GPLv3",
        "x264-COPYING",
        "zlib-LICENSE",
        "sources/build_live_photo_ffmpeg.sh",
    ):
        if not (root / name).is_file():
            raise ValueError(f"FFmpeg bundle missing {name}")
    for pattern in ("ffmpeg-*.tar.xz", "x264-*.tar.gz", "zlib-*.tar.gz"):
        if len(list((root / "sources").glob(pattern))) != 1:
            raise ValueError(f"FFmpeg bundle requires one corresponding source archive: {pattern}")
    with encoder.open("rb") as stream:
        header = stream.read(64)
        if os_name == "Windows" and arch in ("amd64", "x86_64"):
            stream.seek(struct.unpack_from("<I", header, 0x3C)[0])
            valid = header[:2] == b"MZ" and stream.read(6) == b"PE\0\0\x64\x86"
        elif os_name == "Darwin":
            cpu = {"arm64": 0x0100000C, "x86_64": 0x01000007}.get(arch)
            valid = header[:4] == b"\xcf\xfa\xed\xfe" and struct.unpack_from("<I", header, 4)[0] == cpu
        elif os_name == "Linux":
            machine = {"x86_64": 62, "aarch64": 183}.get(arch)
            valid = header[:6] == b"\x7fELF\x02\x01" and struct.unpack_from("<H", header, 18)[0] == machine
        else:
            valid = False
    if not valid:
        raise ValueError(f"FFmpeg binary not built for {os_name}/{arch}: {encoder}")
    encoders = subprocess.run(
        [str(encoder.resolve()), "-hide_banner", "-encoders"],
        capture_output=True, text=True, check=True, timeout=30,
    ).stdout
    names = {line.split()[1] for line in encoders.splitlines() if len(line.split()) >= 2}
    if not {"libx264", "gif"}.issubset(names):
        raise ValueError(f"FFmpeg bundle lacks the required H.264 and GIF encoders: {encoder}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    check(parser.parse_args().bundle)
