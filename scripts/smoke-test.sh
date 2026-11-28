#!/usr/bin/env bash
# End-to-end check of a built tree: the GUI binary runs a preset offscreen (no D-Bus, so no
# notification) and writes the expected file.
# Usage: scripts/smoke-test.sh [build-dir]   or   scripts/smoke-test.sh --installed
set -euo pipefail
if [ "${1:-}" = "--installed" ]; then
    GUI=/usr/bin CLI=/usr/bin
else
    GUI="${1:-build}" CLI="${1:-build}/cargo-target/release"
fi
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

run() { DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 60 "$GUI/kniff-image" "$@"; }

run --preset convert-webp "$tmp/test.png"
test -s "$tmp/test.webp"
run --preset rotate-90 "$tmp/test.png"
test -s "$tmp/test_rotated.png"
"$CLI"/kniff-image-cli servicemenu print --dir "$tmp/menus" >/dev/null
grep -q "Exec=kniff-image --preset resize-1280 %F" "$tmp/menus/kniff-image.desktop"
# kniff-video (needs ffmpeg)
if [ -x "$GUI/kniff-video" ] && command -v ffmpeg >/dev/null; then
    # MPEG-4 Part 2 is missing from some builds (Fedora's ffmpeg-free): fall back to VP8/WebM.
    clip="$tmp/clip.mp4"
    lavfi=(-hide_banner -loglevel error -f lavfi -i testsrc2=size=640x360:rate=30:duration=2 -f lavfi -i sine=duration=2)
    ffmpeg "${lavfi[@]}" -c:v mpeg4 -c:a aac "$clip" 2>/dev/null || {
        clip="$tmp/clip.webm"
        ffmpeg "${lavfi[@]}" -c:v libvpx -c:a libopus "$clip"
    }
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 120 \
        "$GUI/kniff-video" --preset share "$clip"
    test -s "$tmp/clip_share.mp4"
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 60 \
        "$GUI/kniff-video" --preset extract-audio "$clip"
    test -s "$tmp/clip.m4a" || test -s "$tmp/clip.opus"
    "$CLI"/kniff-video-cli servicemenu print --dir "$tmp/vmenus" >/dev/null
    grep -q "Exec=kniff-video --preset size-25 %F" "$tmp/vmenus/kniff-video.desktop"
fi
# kniff-pdf
if [ -x "$GUI/kniff-pdf" ]; then
    # Minimal 2-page PDF with text (built by hand, offsets computed).
    python3 - "$tmp/doc.pdf" <<'PY'
import sys
objs = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>"]
font = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"
for n, text in ((3, b"Hello kniff"), (5, b"Second page")):
    content = b"BT /F1 24 Tf 72 720 Td (" + text + b") Tj ET"
    objs.append(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 7 0 R >> >> /Contents %d 0 R >>" % (n + 1))
    objs.append(b"<< /Length %d >>\nstream\n" % len(content) + content + b"\nendstream")
objs.append(font)
out, offsets = bytearray(b"%PDF-1.4\n"), []
for i, o in enumerate(objs, 1):
    offsets.append(len(out))
    out += b"%d 0 obj\n" % i + o + b"\nendobj\n"
xref = len(out)
out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + b"".join(b"%010d 00000 n \n" % o for o in offsets)
out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
open(sys.argv[1], "wb").write(out)
PY
    runp() { DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent QT_QPA_PLATFORM=offscreen timeout 120 "$GUI/kniff-pdf" "$@"; }
    runp --preset split "$tmp/doc.pdf"
    test -s "$tmp/doc_page-01.pdf" && test -s "$tmp/doc_page-02.pdf"
    runp --preset extract-text "$tmp/doc.pdf"
    grep -q "Hello kniff" "$tmp/doc.txt"
    runp --preset merge "$tmp/doc_page-02.pdf" "$tmp/doc_page-01.pdf"
    test -s "$tmp/doc_page-01_merged.pdf"
fi
echo "smoke test passed"
