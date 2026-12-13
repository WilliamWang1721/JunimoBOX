#!/usr/bin/env bash
# Build the pinned, offline-at-runtime Live Photo/Timelapse encoder for the current release host.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
output="$root/target/ffmpeg-bundle"
ffmpeg=8.1.4
x264=31e19f92f00c7003fa115047ce50978bc98c3a0d
zlib=1.3.2
ffmpeg_src="ffmpeg-$ffmpeg.tar.xz"
x264_src="x264-$x264.tar.gz"
zlib_src="zlib-$zlib.tar.gz"
ffmpeg_sha=8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
x264_sha=d053c9d86988d6bc78237ca5205865c5ddf99c98ef4cd9927eec8f6d388f6dd9
zlib_sha=bb329a0a2cd0274d05519d61c667c062e06990d72e125ee2dfa8de64f0119d16
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
host_os="$(uname -s)"

verify_source() {
  local name="$1" digest="$2"
  printf '%s  %s\n' "$digest" "$name" > "$name.sha256"
  # macOS uses the native Perl shasum with an explicit checksum manifest.
  if [[ "$host_os" == Darwin ]] || ! command -v sha256sum >/dev/null; then
    shasum -a 256 -c "$name.sha256"
  else
    sha256sum -c "$name.sha256"
  fi
}

download() {
  local name="$1" digest="$2" url
  shift 2
  if [[ -n "${JUNIMO_FFMPEG_SOURCE_DIR:-}" ]]; then
    cp "$JUNIMO_FFMPEG_SOURCE_DIR/$name" "$name" && verify_source "$name" "$digest"
    return
  fi
  for url in "$@"; do
    if curl --fail --show-error --silent --location --proto '=https' --proto-redir '=https' \
      --connect-timeout 20 --max-time 180 --retry 3 -o "$name" "$url" && verify_source "$name" "$digest"; then
      return 0
    fi
    rm -f -- "$name"
  done
  echo "No verified download for $name" >&2
  return 1
}

download "$ffmpeg_src" "$ffmpeg_sha" "https://ffmpeg.org/releases/$ffmpeg_src"
download "$x264_src" "$x264_sha" "https://code.videolan.org/videolan/x264/-/archive/$x264/$x264_src"
# The maintainer's GitHub release serves the same pinned archive; never
# accept substituted bytes when one host serves a corrupt response.
download "$zlib_src" "$zlib_sha" "https://zlib.net/fossils/$zlib_src" \
  "https://github.com/madler/zlib/releases/download/v$zlib/$zlib_src"
tar -xf "$ffmpeg_src"
tar -xf "$x264_src"
tar -xf "$zlib_src"

suffix=''
prefix="$work/prefix"
static_link=false
x86_asm=true
case "$host_os" in
  Linux) static_link=true ;;
  Darwin) ;;
  MSYS*|MINGW*|UCRT*)
    [[ "${MSYSTEM:-}" == UCRT64 ]] || { echo "Run in MSYS2 UCRT64" >&2; exit 1; }
    suffix=.exe
    prefix="$(cygpath -m "$prefix")"
    static_link=true
    ;;
  *) echo "Unsupported build host: $host_os" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64|i686)
    if ! command -v nasm >/dev/null; then
      x86_asm=false
    fi ;;
esac

jobs="${JUNIMO_FFMPEG_JOBS:-4}"
(
  cd "x264-$x264"
  # Use positional parameters for optional args: Bash 3.2 with nounset
  # treats an empty array expansion as unbound (the macOS system shell).
  set --
  if ! "$x86_asm"; then set -- --disable-asm; fi
  ./configure --prefix="$prefix" --disable-cli --enable-static --disable-opencl "$@"
  make -j "$jobs"
  make install
)
(
  cd "zlib-$zlib"
  if [[ "$suffix" == .exe ]]; then
    make -j "$jobs" -f win32/Makefile.gcc libz.a
    cp zlib.h zconf.h "$prefix/include/"
    cp libz.a "$prefix/lib/"
  else
    ./configure --static --prefix="$prefix"
    make -j "$jobs" libz.a
    make install
  fi
)
# Resolve only these exact dependency archives, never an unrelated system zlib.
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
unset PKG_CONFIG_PATH
if [[ "$suffix" == .exe ]]; then
  cat > "$PKG_CONFIG_LIBDIR/zlib.pc" <<ZLIB_PC
prefix=$prefix
Name: zlib
Description: zlib compression library
Version: $zlib
Libs: -L\${prefix}/lib -lz
Cflags: -I\${prefix}/include
ZLIB_PC
fi
(
  cd "ffmpeg-$ffmpeg"
  set --
  if "$static_link"; then set -- "$@" --extra-ldflags=-static; fi
  if ! "$x86_asm"; then set -- "$@" --disable-x86asm; fi
  ./configure --disable-autodetect --disable-ffplay --disable-ffprobe --disable-doc --disable-debug \
    --disable-network --disable-everything --enable-ffmpeg --enable-gpl --enable-version3 \
    --enable-libx264 --enable-zlib --pkg-config-flags=--static \
    --enable-protocol=file,pipe --enable-demuxer=rawvideo,concat,image2,png_pipe \
    --enable-decoder=rawvideo,png --enable-encoder=libx264,gif \
    --enable-muxer=mov,mp4,gif --enable-filter=pad,overlay,scale,format,setsar,null,fps "$@"
  make -j "$jobs" "ffmpeg$suffix"
)

encoder="$work/ffmpeg-$ffmpeg/ffmpeg$suffix"
# Prove this exact binary supports the command shape actually used by Live Photo:
# file-based raw RGBA capture, a raw RGBA overlay, scaling/padding/overlay, H.264, MOV and MP4.
dd if=/dev/zero of=frame.rgba bs=64 count=1 2>/dev/null
dd if=/dev/zero of=overlay.rgba bs=16 count=1 2>/dev/null
for ext in mov mp4; do
  "$encoder" -hide_banner -loglevel error -nostdin -f rawvideo -pix_fmt rgba \
    -s 4x4 -r 30 -i frame.rgba -f rawvideo -pix_fmt rgba -s 2x2 -i overlay.rgba \
    -filter_complex '[0:v]pad=8:10:2:2:color=#34160a[bg];[bg][1:v]overlay=0:0,scale=trunc(iw/2)*2:trunc(ih/2)*2' \
    -c:v libx264 -preset fast -crf 20 -pix_fmt yuv420p \
    -movflags +faststart+use_metadata_tags -metadata:g com.apple.quicktime.still-image-time=0 "test.$ext"
  test -s "test.$ext"
done

# Timelapse: the desktop app passes scripted file durations with a final
# repeated frame. Exercise the actual concat PNG input and all three outputs.
printf '\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x02\x00\x00\x00\x02\x08\x06\x00\x00\x00\x72\xb6\x0d\x24\x00\x00\x00\x11\x49\x44\x41\x54\x78\x9c\x63\xf8\xcf\xc0\xd0\x00\xc2\x0c\x30\x06\x00\x38\xe8\x05\xfd\x11\x33\x30\xc9\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82' > frame.png
cat > frames.ffconcat <<'CONCAT'
file 'frame.png'
duration 0.5
file 'frame.png'
duration 0.5
file 'frame.png'
CONCAT
for ext in mov mp4 gif; do
  if [[ "$ext" == gif ]]; then
    opts=(-vf fps=4,scale=640:-1:flags=neighbor)
  else
    opts=(-c:v libx264 -pix_fmt yuv420p -movflags +faststart)
  fi
  "$encoder" -hide_banner -loglevel error -nostdin -f concat -safe 1 -i frames.ffconcat "${opts[@]}" "timelapse.$ext"
  test -s "timelapse.$ext"
done

rm -rf "$output"
mkdir -p "$output/sources"
cp "$encoder" "$output/ffmpeg$suffix"
cp "$ffmpeg_src" "$x264_src" "$zlib_src" "$output/sources/"
cp "ffmpeg-$ffmpeg/COPYING.GPLv3" "$output/FFmpeg-COPYING.GPLv3"
cp "x264-$x264/COPYING" "$output/x264-COPYING"
cp "zlib-$zlib/LICENSE" "$output/zlib-LICENSE"
cp "$root/scripts/build_live_photo_ffmpeg.sh" "$output/sources/"
cat > "$output/NOTICE.txt" <<NOTICE
JunimoBOX Live Photo and Timelapse encoder (separate FFmpeg program)
FFmpeg $ffmpeg: https://ffmpeg.org/releases/$ffmpeg_src
x264 commit $x264: https://code.videolan.org/videolan/x264/-/archive/$x264/$x264_src
zlib $zlib: https://zlib.net/fossils/$zlib_src
This binary is built with GPL components, with GNU GPL version 3 applying to
the combined binary. Its corresponding source and build script are in sources/.
To rebuild, put the script under scripts/ and set JUNIMO_FFMPEG_SOURCE_DIR to
the absolute path of the directory containing the provided source archives.
A C toolchain, make, pkg-config, and tar are needed.
No network access or system FFmpeg is used by the bundled binary at runtime.
NOTICE
printf '%s\n' "FFmpeg bundle ready: $output"
