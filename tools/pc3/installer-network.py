"""Validate real installer replay outputs, not the mere presence of a screenshot."""
import json
import sys
from pathlib import Path

from PIL import Image, ImageChops


def validate(root):
    root = Path(root)
    report = json.loads((root / "network-evidence.json").read_text())
    expected = dict(mode="preview-only", before_connected=False, after_connected=True,
                    blocked_during_activation=True, profiles=1, installed_profiles=1,
                    next_step="DiskSelect", offline_step="DiskSelect", offline=True)
    assert report == expected, f"connection/navigation replay failed: {report}"
    images = []
    for name in ("network-before", "network-connected"):
        hitmap = json.loads((root / f"{name}.hits.json").read_text())
        assert hitmap["step"] == "Network"
        controls = {hit["hit"]: hit for hit in hitmap["hits"]}
        required = {"NetworkSelect(0)", "NetworkSelect(1)", "NetworkRefresh(false)",
                    "NetworkConnect", "NetworkOffline", "Focus(0)", "Next", "Back"}
        assert required <= controls.keys(), f"missing network controls: {required-controls.keys()}"
        image = Image.open(root / f"{name}.png").convert("RGB")
        for key in required:
            hit = controls[key]
            assert 0 <= hit["x"] < hit["x"] + hit["w"] <= image.width
            assert 0 <= hit["y"] < hit["y"] + hit["h"] <= image.height
        images.append(image)
    assert images[0].size == images[1].size
    # The real status and selected row repaint after connection confirmation.
    difference = ImageChops.difference(*images)
    changed = sum(any(pixel) for pixel in difference.getdata())
    assert changed >= 100, f"connection did not repaint: {changed} pixels"
    for image in images:
        assert len(image.getcolors(image.width * image.height) or []) > 100, "blank renderer output"
    return changed


if __name__ == "__main__":
    print(f"Network replay validated: {validate(sys.argv[1])} changed pixels")
