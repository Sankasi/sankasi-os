"""BL4798 (loop8/core-shell-switcher): the tour's switcher captures must verify the
switcher overlay is actually open before grim.

The Alt+Tab switcher is a compositor-drawn overlay, not a Wayland popup: its state
shows in the inspect report's `switcher` record (compositor/src/desk_state.rs), never
as a `sankasi-switcher` popup namespace. Loop 8 on PC3 captured 31-switcher.png and
32-switcher-two-files.png as the bare desktop: wait_for_popup on that namespace timed
out on every retry, the injector released Alt, and grim grabbed what was left.

Verified here against the shipped files:
  1. tour-state.py reports switcher=1 for a report whose `switcher` record is
     non-null with a non-empty order, and switcher=0 without it;
  2. screen-tour.sh has the wait_switcher helper, both switcher steps poll the
     real state while Alt is held, and each names the switcher-not-open
     contamination explicitly;
  3. neither step waits for the nonexistent popup namespace any more.
"""
import importlib.util
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
TOUR_STATE = PC3 / "tour-state.py"
SCREEN_TOUR = PC3 / "screen-tour.sh"


def line_for(rep):
    """Run the shipped tour-state.py's line() against a synthetic report."""
    spec = importlib.util.spec_from_file_location("tour_state_bl4798", TOUR_STATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.line(rep)


class SwitcherProbe(unittest.TestCase):
    def test_switcher_record_reports_switcher_1(self):
        rep = {"capture": {"stage": "idle"}, "bands": [],
               "switcher": {"order": ["org.sankasi.files", "org.sankasi.terminal"], "index": 1}}
        self.assertIn("switcher=1", line_for(rep))

    def test_null_or_empty_switcher_reports_switcher_0(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "switcher": None}
        self.assertIn("switcher=0", line_for(rep))
        rep2 = {"capture": {"stage": "idle"}, "bands": [], "switcher": {"order": [], "index": 0}}
        self.assertIn("switcher=0", line_for(rep2))

    def test_line_still_reports_overview_tiles_popups(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "switcher": None}
        line = line_for(rep)
        self.assertIn("capture=idle", line)
        self.assertIn("overview=0", line)
        self.assertIn("tiles=0", line)
        self.assertIn("popups=-", line)


class TourGuardsSwitcher(unittest.TestCase):
    def test_screen_tour_has_wait_switcher_and_names_the_failure(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn("wait_switcher", sh, "the switcher steps must verify the overlay before the grab")
        self.assertIn("the window switcher did not open", sh)
        self.assertIn("the switcher closed before the capture landed", sh)

    def test_switcher_steps_poll_the_real_state_not_a_popup_namespace(self):
        sh = SCREEN_TOUR.read_text()
        self.assertNotIn('wait_for_popup "sankasi-switcher"', sh,
                         "the switcher is not a popup: waiting for its namespace always timed out (BL4798)")
        self.assertIn("seq down:alt tap:tab ", sh, "the injector holds Alt across the grab (no up:alt before grim)")
        self.assertIn("seq up:alt", sh, "Alt is released after the capture")


class SwitcherStillGuardedElsewhere(unittest.TestCase):
    def test_bl4723_overview_check_still_passes_unchanged(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn("wait_overview", sh, "BL4723's overview guard is untouched")
        self.assertIn("overview=%d", TOUR_STATE.read_text(), "the overview field of the state line is kept")


if __name__ == "__main__":
    unittest.main()
