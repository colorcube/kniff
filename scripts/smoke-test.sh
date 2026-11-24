#!/usr/bin/env bash
# End-to-end check of a built tree: the GUI binary runs a preset offscreen (no D-Bus, so no
# notification) and writes the expected file. Usage: scripts/smoke-test.sh [build-dir]
set -euo pipefail
BUILD_DIR="${1:-build}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# 64×48 RGB test PNG
python3 - "$tmp/test.png" <<'PY'
import struct, sys, zlib
w, h = 64, 48
rows = b"".join(b"\x00" + bytes(v for x in range(w) for v in (x * 4 % 256, y * 5 % 256, 128)) for y in range(h))
chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                              + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
PY

run() { DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 60 "$BUILD_DIR/kniff-image" "$@"; }

run --preset convert-webp "$tmp/test.png"
test -s "$tmp/test.webp"
run --preset rotate-90 "$tmp/test.png"
test -s "$tmp/test_rotated.png"
"$BUILD_DIR"/cargo-target/release/kniff-image-cli servicemenu print --dir "$tmp/menus" >/dev/null
grep -q "Exec=kniff-image --preset resize-1280 %F" "$tmp/menus/kniff-image.desktop"
# kniff-video (needs ffmpeg)
if [ -x "$BUILD_DIR/kniff-video" ] && command -v ffmpeg >/dev/null; then
    ffmpeg -hide_banner -loglevel error -f lavfi -i testsrc2=size=640x360:rate=30:duration=2 \
        -f lavfi -i sine=duration=2 -c:v mpeg4 -c:a aac "$tmp/clip.mp4"
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 120 \
        "$BUILD_DIR/kniff-video" --preset share "$tmp/clip.mp4"
    test -s "$tmp/clip_share.mp4"
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 60 \
        "$BUILD_DIR/kniff-video" --preset extract-audio "$tmp/clip.mp4"
    test -s "$tmp/clip.m4a"
    "$BUILD_DIR"/cargo-target/release/kniff-video-cli servicemenu print --dir "$tmp/vmenus" >/dev/null
    grep -q "Exec=kniff-video --preset size-25 %F" "$tmp/vmenus/kniff-video.desktop"
fi
echo "smoke test passed"
