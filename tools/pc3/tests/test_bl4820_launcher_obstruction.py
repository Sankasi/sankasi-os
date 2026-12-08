"""BL4820 (loop8/core-shell-capture-coverage): the tour must never accept the
launcher open over a surface that was not asked for it.

Loop 8 on PC4 (loop-20261207-0743-pc4/core) shipped every bar-popover, app,
switcher and window-menu capture with the launcher still on screen: the build
under review (1:0.1.0+202612070817, packaged 08:17) predated the Escape-closes-
the-launcher fixes (BL4478/BL4676, committed later that day), so Escape could
not dismiss it — and the tour's popup check only verified that SOME popover was
open, so a launcher covering the wanted popover passed the check and the
contaminated captures shipped to the review.

Verified here against the shipped files:
  1. the tour's problem() rejects a capture whose popups are exactly the
     launcher when a bar popover was wanted, and still rejects no popover;
  2. a non-launcher popover alone still passes (the normal bar-popover path);
  3. the launcher-want check still requires tiles (unchanged).
"""
import importlib.util
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
SCREEN_TOUR = PC3 / "screen-tour.sh"


def problem_for(want, state_line):
    """Run the shipped problem() logic by extracting it into a shell snippet."""
    sh = SCREEN_TOUR.read_text()
    start = sh.index("problem() {")
    end = sh.index("\ncheck() {")
    snippet = sh[start:end]
    # Provide the shim functions problem() needs and feed the state line.
    harness = """#!/bin/bash
tstate() { printf '%s\n' '__STATE__'; }
contam() { echo "CONTAM: $2"; }
__SNIPPET__
problem 'x' '__WANT__'
""".replace("__SNIPPET__", snippet).replace("__STATE__", state_line).replace("__WANT__", want)
    import subprocess, tempfile, os
    with tempfile.NamedTemporaryFile("w", suffix=".sh", delete=False) as f:
        f.write(harness)
        path = f.name
    try:
        os.chmod(path, 0o755)
        r = subprocess.run(["bash", path], capture_output=True, text=True, timeout=20)
        return r.stdout.strip()
    finally:
        os.unlink(path)


class LauncherOverPopoverRejected(unittest.TestCase):
    def test_launcher_open_over_wanted_popover_is_named(self):
        line = "capture=idle tiles=2 overview=0 switcher=0 popups=sankasi-launcher"
        out = problem_for("popup", line)
        self.assertIn("launcher", out, "the launcher open over a popover must be a named problem")

    def test_no_popover_at_all_still_rejected(self):
        line = "capture=idle tiles=0 overview=0 switcher=0 popups=-"
        out = problem_for("popup", line)
        self.assertIn("no popover is open", out)

    def test_real_popover_alone_passes(self):
        line = "capture=idle tiles=0 overview=0 switcher=0 popups=sankasi-wifi-menu"
        self.assertEqual("", problem_for("popup", line))

    def test_clean_is_still_clean_for_clean_steps(self):
        line = "capture=idle tiles=0 overview=0 switcher=0 popups=-"
        self.assertEqual("", problem_for("clean", line))

    def test_launcher_want_still_requires_tiles(self):
        open_line = "capture=idle tiles=2 overview=0 switcher=0 popups=sankasi-launcher"
        self.assertEqual("", problem_for("launcher", open_line))
        no_tiles = "capture=idle tiles=0 overview=0 switcher=0 popups=sankasi-launcher"
        out = problem_for("launcher", no_tiles)
        self.assertIn("no app tile", out)


if __name__ == "__main__":
    unittest.main()
