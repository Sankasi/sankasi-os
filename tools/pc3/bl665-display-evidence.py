#!/usr/bin/env python3
"""Verify a Display-pane capture against the compositor's current output report."""
import json
import re
import subprocess
import sys
from pathlib import Path


def verify_text(report, text):
    text = re.sub(r"\s+", " ", text.casefold())
    for label in ("monitor arrangement", "selected monitor", "resolution", "refresh rate", "scale"):
        if label not in text:
            raise ValueError(f"Display capture is missing readable {label!r}")
    selected = text.split("selected monitor", 1)[1]
    for output in report.get("outputs", []):
        if not output.get("active", True):
            continue
        width, height = output.get("physical_w", 0), output.get("physical_h", 0)
        hz = output.get("refresh_hz", 0)
        if width <= 0 or height <= 0 or hz <= 0:
            continue
        resolution = rf"(?<!\d){width}\s*[×x*]\s*{height}(?!\d)"
        refresh = rf"(?<!\d){hz}\s*hz\b"
        if re.search(resolution, selected) and re.search(refresh, selected):
            return output
    raise ValueError("selected monitor resolution/refresh does not match any current compositor output")


def changed_content(before, after):
    from PIL import ImageChops
    if before.size != after.size:
        raise ValueError("Settings window geometry changed between captures")
    width, height = after.size
    # Captures are already cropped to the inspected Settings window. Exclude
    # the sidebar, title and edges; these cannot establish pane rendering.
    bounds = (int(width * .30), min(48, height), width - 12, height - 12)
    if bounds[2] <= bounds[0] or bounds[3] <= bounds[1]:
        raise ValueError("Settings content crop is empty")
    diff = ImageChops.difference(before.convert("RGB"), after.convert("RGB")).crop(bounds)
    red, green, blue = diff.split()
    maximum = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    changed = sum(maximum.histogram()[13:])
    if changed < 100:
        raise ValueError(f"Display pane did not visibly change ({changed} changed pixels)")
    return changed


def main():
    from PIL import Image
    report_path, before_path, after_path, evidence_path = map(Path, sys.argv[1:])
    report = json.loads(report_path.read_text())
    with Image.open(before_path) as before, Image.open(after_path) as after:
        changed = changed_content(before, after)
    # OCR is required: image size, brightness and successful input commands
    # cannot prove that the current resolution and refresh were drawn.
    result = subprocess.run(["tesseract", str(after_path), "stdout", "--psm", "11"],
                            check=True, text=True, capture_output=True, timeout=20)
    text_path = evidence_path.with_suffix(".txt")
    text_path.write_text(result.stdout)
    output = verify_text(report, result.stdout)
    evidence_path.write_text(json.dumps({"output": output, "changed_content_pixels": changed,
        "before": str(before_path), "after": str(after_path), "ocr": str(text_path)}, indent=2) + "\n")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(f"Display evidence rejected: {error}", file=sys.stderr)
        sys.exit(1)
