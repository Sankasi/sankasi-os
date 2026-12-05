#!/usr/bin/env python3
"""Validate an authorised full-output lock capture supplied by the coordinator.

Usage: check-bl686-lock-body-type.py CAPTURE.png --scale 1
This is an offline pixel check: it consumes the capture and does not send input,
request screencopy, change configuration or authenticate. Capture the settled
lock with an empty password field. Normal and 2x reference frames are recorded
in evidence/bl686-pc1-cx6. Unlock timing is covered by the separate motion tests.
"""
import argparse
import json
from pathlib import Path


def bounds(image, rect, predicate):
    left, top, right, bottom = rect
    points = [(x, y) for y in range(top, bottom) for x in range(left, right)
              if predicate(image.getpixel((x, y)))]
    if len(points) < 20:
        raise ValueError("required lock glyphs or avatar ring are absent")
    return (max(x for x, _ in points) - min(x for x, _ in points) + 1,
            max(y for _, y in points) - min(y for _, y in points) + 1)


def check(path, scale):
    from PIL import Image

    if not 0.5 <= scale <= 4:
        raise ValueError("scale must describe the captured output (0.5 to 4)")
    image = Image.open(path).convert("RGB")
    width, height = image.size
    cx, cy = width / 2, height / 2
    if width < 400 * scale or height < 600 * scale:
        raise ValueError("capture must contain the complete settled lock layout")
    metrics = {}
    # Native Inter 13/18 reference glyphs measure Password=58x8 and Unlock=41x8
    # at 1x. A small raster rounding tolerance also covers fractional output fits;
    # the former 16 px labels are substantially wider and fail these bounds.
    for label, top, bottom, color, expected_width in [
        ("Password", 84, 112, (160, 170, 180), 58),
        ("Unlock", 144, 172, (16, 24, 32), 41),
    ]:
        rect = (int(cx - 110 * scale), int(cy + top * scale),
                int(cx + 110 * scale), int(cy + bottom * scale))
        w, h = bounds(image, rect, lambda p: max(abs(a - b) for a, b in zip(p, color)) <= 18)
        logical = (w / scale, h / scale)
        if abs(logical[0] - expected_width) > 3 or not 6 <= logical[1] <= 11:
            raise ValueError(f"{label} glyph bounds {logical} do not match 13/18 body type")
        metrics[label] = logical
    rect = tuple(map(int, (cx - 36 * scale, cy - 36 * scale,
                           cx + 36 * scale, cy + 36 * scale)))
    w, h = bounds(image, rect, lambda p: p[2] > p[0] + 70 and p[1] > p[0] + 35)
    if not all(61 <= value / scale <= 66 for value in (w, h)):
        raise ValueError(f"avatar ring is not 64 logical px: {w / scale} x {h / scale}")
    metrics["avatar"] = (w / scale, h / scale)
    card = image.getpixel((int(cx - 150 * scale), int(cy + 40 * scale)))
    backdrop = image.getpixel((int(cx - 210 * scale), int(cy + 40 * scale)))
    if sum(abs(a - b) for a, b in zip(card, backdrop)) < 10:
        raise ValueError("the lock card does not visibly separate from its backdrop")
    return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("--scale", type=float, default=1.0)
    args = parser.parse_args()
    try:
        metrics = check(args.capture, args.scale)
    except (ImportError, OSError, ValueError) as error:
        print(f"FAIL bl686-lock-body-type {error}")
        return 1
    print(f"PASS bl686-lock-body-type {args.capture} {json.dumps(metrics, sort_keys=True)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
