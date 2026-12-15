"""BL5048 (ux/wm-shortcut-help): the screen tour captures the Super shortcut help
overlay (39-shortcut-overlay) and verifies it is actually up before grim.

The overlay is a compositor-drawn overlay, not a Wayland popup (like the
Alt+Tab switcher, BL4798): its state shows in the inspect report's
`shortcut_overlay` a11y record (compositor/src/inspect.rs), never as a popup
namespace. Super must be HELD past the 300 ms BL2641 threshold — a tap at the
tour's 80 ms opens the launcher instead — so the injector holds it down across
the grab and releases it after (its release is then not a Super tap).

Verified here against the shipped files:
  1. tour-state.py reports soverlay=1 for a report whose `shortcut_overlay`
     record is a non-empty object, and soverlay=0 without it;
  2. screen-tour.sh has the wait_soverlay helper and the soverlay case, polls
     the real state while Super is held, and names the overlay-not-open
     contamination explicitly;
  3. tour-manifest.json carries the 39-shortcut-overlay step with the
     soverlay action.
"""
import importlib.util
import json
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
TOUR_STATE = PC3 / "tour-state.py"
SCREEN_TOUR = PC3 / "screen-tour.sh"
MANIFEST = PC3 / "tour-manifest.json"


def line_for(rep):
    """Run the shipped tour-state.py's line() against a synthetic report."""
    spec = importlib.util.spec_from_file_location("tour_state_bl5048", TOUR_STATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.line(rep)


class SoverlayProbe(unittest.TestCase):
    def test_shortcut_overlay_record_reports_soverlay_1(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "switcher": None,
               "shortcut_overlay": {"role": "dialog", "name": "Keyboard shortcuts"}}
        self.assertIn("soverlay=1", line_for(rep))

    def test_null_or_empty_shortcut_overlay_reports_soverlay_0(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "switcher": None}
        self.assertIn("soverlay=0", line_for(rep))
        rep2 = {"capture": {"stage": "idle"}, "bands": [], "switcher": None,
                "shortcut_overlay": None}
        self.assertIn("soverlay=0", line_for(rep2))

    def test_line_still_reports_overview_tiles_switcher_popups(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "switcher": None}
        line = line_for(rep)
        self.assertIn("capture=idle", line)
        self.assertIn("tiles=0", line)
        self.assertIn("overview=0", line)
        self.assertIn("switcher=0", line)
        self.assertIn("popups=-", line)


class TourCapturesSoverlay(unittest.TestCase):
    def test_screen_tour_has_wait_soverlay_and_names_the_failure(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn("wait_soverlay", sh, "the overlay step must verify it before the grab")
        self.assertIn("the shortcut overlay did not open", sh)
        self.assertIn("the shortcut overlay closed before the capture landed", sh)

    def test_soverlay_step_holds_super_across_the_grab(self):
        sh = SCREEN_TOUR.read_text()
        # BL5149/BL5589: Super is held through the key daemon's HOLD verb (the daemon ignores --hold), kept down across the grab and released after it
        self.assertIn('keyd_cmd "HOLD super"', sh,
                      "Super is held past the 300 ms BL2641 threshold (a tap opens the launcher)")
        self.assertIn('keyd_cmd "RELEASE super"', sh, "Super is released after the capture")
        self.assertIn("case '$s' in *soverlay=1*)", sh.replace('"', chr(39)))

    def test_soverlay_step_waits_out_the_fade_in_before_the_grab(self):
        sh = SCREEN_TOUR.read_text()
        # BL9819 (defect 39-shortcut-overlay): soverlay=1 means shown_at is set,
        # but the overlay's fade-in runs 360 ms (BL3200 FADE_IN), so a grab right
        # after the poll captured opacity ~0 frames showing only the desktop.
        # The step must wait out the fade while Super stays held.
        self.assertIn("BL9819", sh, "the fade-in wait carries the BL9819 note")
        self.assertIn("sleep 0.6", sh, "the fade-in wait (360 ms plus margin) precedes the grab")
        self.assertLess(sh.index("sleep 0.6"), sh.index("grim \"$T/$id.png\"; record \"$id\"; reject_if_ui"),
                        "the fade-in wait must come before the shortcut overlay grab")
        self.assertIn("the shortcut overlay closed during the fade-in wait", sh,
                      "closing during the wait contaminates the step")

    def test_manifest_has_the_shortcut_overlay_step(self):
        steps = json.loads(MANIFEST.read_text())["steps"]
        step = [s for s in steps if s["id"] == "39-shortcut-overlay"]
        self.assertEqual(len(step), 1, "exactly one shortcut overlay capture")
        self.assertEqual(step[0]["action"], "soverlay")

    def test_switcher_guard_is_kept(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn("wait_switcher", sh, "BL4798's switcher guard is untouched")
        self.assertIn("switcher=%d", TOUR_STATE.read_text(), "the switcher field of the state line is kept")


if __name__ == "__main__":
    unittest.main()
