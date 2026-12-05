#!/usr/bin/env python3
"""BL1693: every shipped wallpaper passes the quality gates (review 2026-11-27-2025, screen 24-settings-wallpaper).

  1. tools/wallpaper-contrast.py: bar and popover text stays legible over it, under both themes;
  2. tools/wallpaper-calm.py: the top band behind the glass bar is calm (no ribbon, ring or scribble);
  3. distinctness: the gallery is not padded with near-duplicates. Each picture is shrunk to a 32 x 18 thumbnail and the
     mean colour distance (per pixel, Euclidean over RGB, 0..441) between any two different pictures must be above
     MIN_DISTANCE. A picture shipped at two sizes (`name-1920.png`, `name-3840.png`) is one picture.

Usage: python3 tools/ci/check-wallpaper-gates.py [dir]     (default design/wallpapers; needs Pillow)
Exit 1 when any gate fails, naming the picture(s).
"""
import glob
import itertools
import os
import re
import subprocess
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
# Documented threshold: the two palest shipped pictures that were kept (obsidian-light-01 / sk-prism-light) are about 17 apart and
# the near-duplicates removed under BL1693 were 3.6 to 7.0 apart. 8 separates them with a margin on both sides.
MIN_DISTANCE = 8.0
THUMB = (32, 18)
EXTENSIONS = (".png", ".jpg", ".jpeg")


def pictures(directory):
    return sorted(f for f in glob.glob(os.path.join(directory, "*")) if f.lower().endswith(EXTENSIONS))


def picture_name(path):
    """One name per picture: the size suffix of a picture shipped at two sizes is dropped."""
    return re.sub(r"-(1920|3840)$", "", os.path.splitext(os.path.basename(path))[0])


def thumbnail(path):
    im = Image.open(path).convert("RGB").resize(THUMB, Image.BILINEAR)
    return list(im.get_flattened_data() if hasattr(im, "get_flattened_data") else im.getdata())


def distance(a, b):
    return sum(((p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2 + (p[2] - q[2]) ** 2) ** 0.5 for p, q in zip(a, b)) / len(a)


def too_close(directory, minimum=MIN_DISTANCE):
    """Pairs of different pictures closer than `minimum`: [(distance, name, name)]."""
    thumbs = {}
    for f in pictures(directory):
        thumbs.setdefault(picture_name(f), thumbnail(f))
    return sorted(
        (d, a, b)
        for a, b in itertools.combinations(sorted(thumbs), 2)
        if (d := distance(thumbs[a], thumbs[b])) < minimum
    )


def run_gate(script, directory):
    r = subprocess.run([sys.executable, os.path.join(REPO, "tools", script), directory], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def main(argv=None):
    args = (argv if argv is not None else sys.argv[1:])
    directory = args[0] if args else os.path.join(REPO, "design", "wallpapers")
    failed = False
    for script in ("wallpaper-contrast.py", "wallpaper-calm.py"):
        code, out = run_gate(script, directory)
        if code != 0:
            failed = True
            print(f"FAIL {script}:\n" + "\n".join(l for l in out.splitlines() if not l.startswith("ok")))
        else:
            print(f"PASS {script}")
    close = too_close(directory)
    if close:
        failed = True
        for d, a, b in close:
            print(f"FAIL distinctness: {a} and {b} are {d:.1f} apart (minimum {MIN_DISTANCE})")
    else:
        print(f"PASS distinctness (every pair at least {MIN_DISTANCE} apart)")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
