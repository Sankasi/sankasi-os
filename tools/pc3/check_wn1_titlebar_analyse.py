"""BL194: Analyse title bar from a PC3 screenshot.

Called by check-wn1-titlebar.sh with four positional arguments:
  1. window_info JSON string
  2. screenshot path
  3. ROW identifier
  4. evidence directory path

Prints PASS or FAIL line to stdout; writes evidence JSON to EVIDENCE_DIR.
"""
import datetime
import json
import os
import sys

try:
    from PIL import Image
except ImportError:
    print("FAIL " + sys.argv[3] + " python3-pillow not installed")
    sys.exit(0)

window_info = json.loads(sys.argv[1])
screenshot_path = sys.argv[2]
ROW = sys.argv[3]
EVIDENCE_DIR = sys.argv[4]

# Expected values from design/tokens.json chrome.titlebar
EXPECTED_TITLEBAR_H = 28
# BL5292 loop #99: the owner's BL9984 macOS identity set (design/tokens.json
# chrome.titlebar.macos_buttons), replacing the 14 Nov coral/amber/teal set.
BUTTON_COLORS = {
    "close": (0xFF, 0x5F, 0x57),      # red #FF5F57
    "minimize": (0xFE, 0xBC, 0x2E),   # amber #FEBC2E
    "maximize": (0x28, 0xC8, 0x40),   # green #28C840
}
BUTTON_DIAMETER = 12
BUTTON_GAP = 8
BUTTON_MARGIN_LEFT = 4

img = Image.open(screenshot_path).convert("RGB")
screen_w, screen_h = img.size

wx = window_info.get("x", 0)
wy = window_info.get("y", 0)
ww = window_info.get("w", 0)
wh = window_info.get("h", 0)

if ww < 100 or wh < 100:
    print("FAIL " + ROW + " window too small (" + str(ww) + "x" + str(wh) + ")")
    sys.exit(0)

# Clamp window bounds to screen
wx = max(0, min(wx, screen_w - 1))
wy = max(0, min(wy, screen_h - 1))
wx2 = min(wx + ww, screen_w)
wy2 = min(wy + wh, screen_h)

# Extract titlebar region: top 40 pixels of the window
tb_crop_h = min(40, wy2 - wy)
titlebar_region = img.crop((wx, wy, wx2, wy + tb_crop_h))
tb_w, tb_h_px = titlebar_region.size


def color_distance(c1, c2):
    return sum((a - b) ** 2 for a, b in zip(c1, c2)) ** 0.5


left_col = [titlebar_region.getpixel((2, y)) for y in range(tb_h_px)]
ref_color = left_col[0]
measured_tb_h = EXPECTED_TITLEBAR_H  # default
for y in range(1, tb_h_px):
    dist = color_distance(left_col[y], ref_color)
    if dist > 30:  # significant colour change = end of titlebar
        measured_tb_h = y
        break

# Check titlebar height is 28 px (allow +-2 px tolerance for rounding/scale)
tb_height_ok = abs(measured_tb_h - EXPECTED_TITLEBAR_H) <= 2

# Check button colours: sample small circles at expected positions.
button_y = measured_tb_h // 2
button_results = {}
for name, expected_rgb in BUTTON_COLORS.items():
    idx = {"close": 0, "minimize": 1, "maximize": 2}[name]
    cx = BUTTON_MARGIN_LEFT + idx * (BUTTON_DIAMETER + BUTTON_GAP) + BUTTON_DIAMETER // 2
    if cx < tb_w and button_y < tb_h_px:
        samples = []
        for dx in range(-1, 2):
            for dy in range(-1, 2):
                px = min(max(cx + dx, 0), tb_w - 1)
                py = min(max(button_y + dy, 0), tb_h_px - 1)
                samples.append(titlebar_region.getpixel((px, py)))
        avg_r = sum(s[0] for s in samples) / len(samples)
        avg_g = sum(s[1] for s in samples) / len(samples)
        avg_b = sum(s[2] for s in samples) / len(samples)
        actual = (int(avg_r), int(avg_g), int(avg_b))
        dist = color_distance(actual, expected_rgb)
        button_results[name] = {"distance": round(dist, 1), "ok": dist < 40, "actual": actual}
    else:
        button_results[name] = {"distance": -1, "ok": False, "actual": None}

all_buttons_ok = all(v["ok"] for v in button_results.values())

# Check no app name in the titlebar via pixel variance proxy.
buttons_end_x = BUTTON_MARGIN_LEFT + 3 * (BUTTON_DIAMETER + BUTTON_GAP)
text_region = titlebar_region.crop((buttons_end_x, 0, tb_w, measured_tb_h))
tr_w, tr_h = text_region.size
variance = 0.0
if tr_w > 20 and tr_h > 5:
    text_pixels = list(text_region.getdata())
    n = len(text_pixels)
    avg = (
        sum(p[0] for p in text_pixels) / n,
        sum(p[1] for p in text_pixels) / n,
        sum(p[2] for p in text_pixels) / n,
    )
    variance = sum(color_distance(p, avg) ** 2 for p in text_pixels) / n
    no_app_name = variance < 200
else:
    no_app_name = True

evidence = {
    "measured_titlebar_h": measured_tb_h,
    "expected_titlebar_h": EXPECTED_TITLEBAR_H,
    "tb_height_ok": tb_height_ok,
    "button_results": button_results,
    "all_buttons_ok": all_buttons_ok,
    "no_app_name_variance": round(variance, 1),
    "no_app_name_ok": no_app_name,
    "window_geometry": str(wx) + "," + str(wy) + " " + str(ww) + "x" + str(wh),
    "screenshot": screenshot_path,
}

evidence_path = os.path.join(
    EVIDENCE_DIR,
    "wn1-titlebar-" + datetime.datetime.now().strftime("%Y%m%d-%H%M%S") + ".json",
)
with open(evidence_path, "w") as f:
    json.dump(evidence, f, indent=2)

if not tb_height_ok:
    print("FAIL " + ROW + " titlebar height " + str(measured_tb_h) + "px != expected " + str(EXPECTED_TITLEBAR_H) + "px")
    sys.exit(0)

if not all_buttons_ok:
    bad = [k for k, v in button_results.items() if not v["ok"]]
    print("FAIL " + ROW + " button colour mismatch: " + str(bad))
    sys.exit(0)

if not no_app_name:
    print("FAIL " + ROW + " app name text detected in titlebar (variance=" + str(round(variance, 1)) + ")")
    sys.exit(0)

print("PASS " + ROW + " " + evidence_path)