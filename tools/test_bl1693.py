#!/usr/bin/env python3
"""BL1693: the shipped wallpaper directory passes every gate; a fixture with two near-identical images fails distinctness."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from PIL import Image

REPO = Path(__file__).resolve().parents[1]
GATES = REPO / "tools/ci/check-wallpaper-gates.py"


def run(directory):
    return subprocess.run([sys.executable, str(GATES), str(directory)], text=True, capture_output=True)


def flat(path, colour, noise_at=None):
    im = Image.new("RGB", (640, 360), colour)
    if noise_at:
        im.putpixel(noise_at, (colour[0] ^ 1, colour[1], colour[2]))
    im.save(path)


class WallpaperGates(unittest.TestCase):
    def test_the_shipped_wallpapers_pass_every_gate(self):
        r = run(REPO / "design/wallpapers")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("PASS distinctness", r.stdout)

    def test_two_near_identical_images_fail_distinctness(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            flat(d / "pale-a.png", (236, 240, 244))
            flat(d / "pale-b.png", (236, 240, 244), noise_at=(3, 3))
            r = run(d)
            self.assertEqual(r.returncode, 1, r.stdout)
            self.assertIn("FAIL distinctness: pale-a and pale-b", r.stdout)

    def test_two_different_images_pass_distinctness(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            flat(d / "a.png", (236, 240, 244))
            flat(d / "b.png", (30, 36, 60))
            import importlib.util
            spec = importlib.util.spec_from_file_location("gates", GATES)
            m = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(m)
            self.assertEqual(m.too_close(str(d)), [])

    def test_a_picture_shipped_at_two_sizes_is_one_picture(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            flat(d / "x-1920.png", (90, 90, 90))
            flat(d / "x-3840.png", (90, 90, 90))
            import importlib.util
            spec = importlib.util.spec_from_file_location("gates", GATES)
            m = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(m)
            self.assertEqual(m.too_close(str(d)), [])


if __name__ == "__main__":
    unittest.main()
