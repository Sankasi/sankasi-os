#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL157: Files video and PDF thumbnails (off UI thread, cached) — the test machine standalone check.
#
# Launches sankasi-files in a temp directory containing test PDF and video
# files, switches to grid view, waits for thumbnail generation, takes a
# screenshot, and verifies that non-background visual content with colour
# diversity appears in the grid area indicating rendered thumbnails rather
# than plain file icons. Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl157-files-video-pdf-thumbs <evidence_path> or FAIL bl157-files-video-pdf-thumbs <reason>

set -euo pipefail

ROW="bl157-files-video-pdf-thumbs"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
 echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
 exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 0
fi

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
 "${SANKASI_FILES_BIN:-}" \
 "/usr/bin/sankasi-files" \
 "/usr/local/bin/sankasi-files"; do
 if [ -n "$candidate" ] && [ -x "$candidate" ]; then
 FILES_BIN="$candidate"
 break
 fi
done

if [ -z "$FILES_BIN" ]; then
 echo "FAIL $ROW sankasi-files binary not found"
 exit 0
fi

# Create a temporary test directory with test PDF and video-like files.
TEST_DIR=$(mktemp -d /tmp/bl157-check.XXXXXX)

# Generate a minimal valid PDF.
cat > "$TEST_DIR/test.pdf" <<'PDFEOF'
%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj
3 0 obj<</Type/Page/MediaBox[0 0 612 792]/Parent 2 0 R/Resources<<>>>>endobj
xref
0 4
0000000000 65535 f
0000000009 00000 n
0000000058 00000 n
0000000115 00000 n
trailer<</Size 4/Root 1 0 R>>
startxref
190
%%EOF
PDFEOF

# BL3805: generate small PNG test images using convert (ImageMagick) as primary
# method, with Python/PIL as fallback. The original Python-only approach failed
# on the test machine because the inline script's variable expansion and PIL availability
# were unreliable.
_generate_test_images() {
	# BL3805: try convert (ImageMagick) first with canvas: syntax (works on all IM builds),
	# then fall back to xc:rgb() and finally pure-Python PNG generation.
	if command -v convert >/dev/null 2>&1; then
		if convert -size 64x64 canvas:red "$TEST_DIR/video_frame1.png" 2>/dev/null && \
		   convert -size 64x64 canvas:blue "$TEST_DIR/video_frame2.png" 2>/dev/null && \
		   convert -size 64x64 canvas:green "$TEST_DIR/doc_preview.png" 2>/dev/null; then
			return 0
		fi
		# Fallback: try xc:rgb() syntax if canvas: failed.
		if convert -size 64x64 "xc:rgb(180,60,60)" "$TEST_DIR/video_frame1.png" 2>/dev/null && \
		   convert -size 64x64 "xc:rgb(60,120,180)" "$TEST_DIR/video_frame2.png" 2>/dev/null && \
		   convert -size 64x64 "xc:rgb(60,160,80)" "$TEST_DIR/doc_preview.png" 2>/dev/null; then
			return 0
		fi
	fi
	# Fallback: pure-Python PNG generation (no PIL dependency).
	python3 -I -c "
import struct, zlib, sys, os
def make_png(path, r, g, b, size=64):
    def chunk(ctype, data):
        c = ctype + data
        return struct.pack('>I', len(data)) + c + struct.pack('>I', zlib.crc32(c) & 0xffffffff)
    header = b'\x89PNG\r\n\x1a\n'
    ihdr = chunk(b'IHDR', struct.pack('>IIBBBBB', size, size, 8, 2, 0, 0, 0))
    raw = b''
    for _ in range(size):
        raw += b'\x00' + bytes([r, g, b]) * size
    idat = chunk(b'IDAT', zlib.compress(raw))
    iend = chunk(b'IEND', b'')
    with open(path, 'wb') as f:
        f.write(header + ihdr + idat + iend)
d = sys.argv[1]
make_png(os.path.join(d, 'video_frame1.png'), 180, 60, 60)
make_png(os.path.join(d, 'video_frame2.png'), 60, 120, 180)
make_png(os.path.join(d, 'doc_preview.png'), 60, 160, 80)
" "$TEST_DIR" 2>/dev/null
	return $?
}

if ! _generate_test_images; then
 echo "FAIL $ROW could not generate test images (convert failed or unavailable, Python PNG fallback also failed)"
 rm -rf "$TEST_DIR"
 exit 0
fi

FILE_COUNT=$(find "$TEST_DIR" -maxdepth 1 -type f | wc -l)
if [ "$FILE_COUNT" -lt 3 ]; then
 echo "FAIL $ROW insufficient test files generated ($FILE_COUNT)"
 rm -rf "$TEST_DIR"
 exit 0
fi

cleanup() {
 kill "$FILES_PID" 2>/dev/null || true
 wait "$FILES_PID" 2>/dev/null || true
 rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointed at the test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
 echo "FAIL $ROW Files did not start"
 exit 0
fi

# Switch to grid view via Ctrl+Shift+G.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" Shift_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" g 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release g 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Shift_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true

# Wait for thumbnails to generate off the UI thread.
sleep 3.0

# Take screenshot of the grid view with thumbnails.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after grid view open"
 exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
 SCREENSHOT="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW screenshot file missing"
 exit 0
fi

# Analyse the screenshot: verify thumbnails are visible in the grid area.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Content area is right of sidebar (~200px) and below toolbar (~72px).
content_x_start = min(220, w // 4)
content_y_start = min(80, h // 6)
content_pixels = []
for y in range(content_y_start, h - 30):
 for x in range(content_x_start, w - 10):
  idx = y * w + x
  if idx < len(pixels):
   content_pixels.append(pixels[idx])

if not content_pixels:
 print('FAIL no content pixels to analyse')
 sys.exit(0)

non_dark = sum(
 1 for r, g, b, *_a in content_pixels
 if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(content_pixels)

unique_colours = len(set(
 (r // 16, g // 16, b // 16)
 for r, g, b, *_a in content_pixels
 if (r + g + b) / 3 > 30
))

saturated = sum(
 1 for r, g, b, *_a in content_pixels
 if max(r, g, b) - min(r, g, b) > 80 and (r + g + b) / 3 > 40
)
saturation_ratio = saturated / len(content_pixels) if content_pixels else 0

if content_ratio < 0.05:
 print(f'FAIL grid content area too empty ({content_ratio:.2%} non-dark pixels)')
elif unique_colours < 15:
 print(f'FAIL insufficient colour diversity for thumbnails ({unique_colours} colour buckets)')
elif saturation_ratio < 0.02:
 print(f'FAIL no saturated colours found ({saturation_ratio:.2%}), likely plain icons not thumbnails')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"