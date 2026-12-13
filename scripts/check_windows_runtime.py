#!/usr/bin/env python3
"""Reject Microsoft redistributable DLL imports from a portable Windows exe."""
import pathlib
import re
import struct
import sys

# Universal CRT API sets are supplied by supported versions of Windows.
REDISTRIBUTABLE = re.compile(
    r"(?:vcruntime|msvcp|msvcr|concrt|vcomp)\d+[^.]*\.dll", re.I
)


def imports(data: bytes) -> set[str]:
    def u16(offset):
        return struct.unpack_from("<H", data, offset)[0]

    def u32(offset):
        return struct.unpack_from("<I", data, offset)[0]

    if data[:2] != b"MZ":
        raise ValueError("not a Windows executable")
    pe = u32(0x3C)
    if data[pe : pe + 4] != b"PE\0\0" or u16(pe + 4) != 0x8664:
        raise ValueError("expected a Windows x64 PE image")
    opt = pe + 24
    opt_size = u16(pe + 20)
    if u16(opt) != 0x20B or opt_size < 112:
        raise ValueError("expected a PE32+ optional header")
    sections = opt + opt_size
    section_count = u16(pe + 6)
    if not 0 < section_count <= 96 or sections + 40 * section_count > len(data):
        raise ValueError("invalid PE section table")

    def file_range(rva, size):
        for off in range(sections, sections + 40 * section_count, 40):
            start, raw_size, raw_start = u32(off + 12), u32(off + 16), u32(off + 20)
            delta = rva - start
            if 0 <= delta < raw_size and delta + size <= raw_size:
                pos = raw_start + delta
                if pos + size <= len(data):
                    return pos, min(raw_start + raw_size, len(data))
        raise ValueError("invalid PE import reference")

    result = set()
    # Regular import descriptors and delay-loaded import descriptors.
    directories = min(u32(opt + 108), (opt_size - 112) // 8)
    for index, stride, name_offset in ((1, 20, 12), (13, 32, 4)):
        if directories <= index:
            continue
        rva, length = struct.unpack_from("<II", data, opt + 112 + 8 * index)
        if not rva and not length:
            continue
        if length < stride:
            raise ValueError("invalid PE import directory size")
        for delta in range(0, length - stride + 1, stride):
            off, _ = file_range(rva + delta, stride)
            if not any(data[off : off + stride]):
                break
            if index == 13 and u32(off) != 1:
                raise ValueError("expected RVA-based delay imports in a PE32+ image")
            pos, end = file_range(u32(off + name_offset), 1)
            terminator = data.find(b"\0", pos, min(end, pos + 256))
            if terminator <= pos:
                raise ValueError("invalid PE import name")
            result.add(data[pos:terminator].decode("ascii").lower())
        else:
            raise ValueError("unterminated PE import directory")
    return result


def main() -> int:
    try:
        dependencies = imports(pathlib.Path(sys.argv[1]).read_bytes())
        external = sorted(name for name in dependencies if REDISTRIBUTABLE.fullmatch(name))
        if external:
            raise ValueError("requires a separate Visual C++ runtime: " + ", ".join(external))
    except (OSError, ValueError, struct.error) as exc:
        print(f"Windows portable package check: {exc}", file=sys.stderr)
        return 1
    print("Windows x64: no external Visual C++ runtime imports.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
